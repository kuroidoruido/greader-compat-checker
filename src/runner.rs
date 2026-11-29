//! Runner: orchestrates a full check run — login, fixture server, black-box
//! seeding via quickadd + polling (never triggers a refresh itself), second
//! refresh in full mode, then executes the (filtered) rule table.

use crate::checks::{self, Ctx, Seed};
use crate::client::Client;
use crate::fixtures::{FixtureServer, ITEMS_PER_FEED};
use crate::report::{Meta, Report, RuleResult, Status};
use crate::rules::{RULES, rule_by_id};
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub struct Config {
    pub base_url: String,
    pub user: String,
    pub password: String,
    pub prefix: String,
    pub fixture_port: u16,
    pub fixture_host: Option<String>,
    pub refresh_timeout: u64,
    pub filter: Vec<String>,
    pub quick: bool,
    pub strict: bool,
    pub report_dir: PathBuf,
    pub formats: Vec<String>,
    pub label: String,
}

/// Returns (report, exit code). Exit codes: 0 ok, 1 failures, 2 unreachable, 3 setup impossible.
pub fn run(cfg: Config) -> Result<(Report, i32), String> {
    let mut client = Client::new(&cfg.base_url, &cfg.prefix, &cfg.user, &cfg.password);

    // --- login (transport error => exit 2) ---
    let login_resp = client.login_raw(&cfg.user.clone(), &cfg.password.clone(), false);
    let mut login_ok = false;
    match &login_resp {
        Err(_) => {
            // server unreachable: minimal report, all rules error
            let results: Vec<RuleResult> = RULES
                .iter()
                .map(|r| RuleResult {
                    rule_id: r.rule_id.into(),
                    category: r.category.into(),
                    status: Status::Error,
                    detail: "server GReader unreachable (transport error at ClientLogin)".into(),
                    divergence: None,
                })
                .collect();
            let report = Report::new(meta(&cfg, results.len()), results);
            return Ok((report, 2));
        }
        Ok(r) if r.status == 200 => {
            if let Some(info) = crate::client::parse_login_text(&r.body) {
                client.auth = Some(info.auth);
                login_ok = true;
            }
        }
        Ok(_) => {}
    }
    if login_ok {
        let _ = client.fetch_token();
    }

    // --- fixture server ---
    let fixtures = FixtureServer::start(cfg.fixture_port)?;
    println!(
        "[checker] fixture server listening on 0.0.0.0:{}",
        fixtures.port
    );
    let fixture_host = cfg
        .fixture_host
        .clone()
        .unwrap_or_else(|| "host.docker.internal".to_string());

    // --- black-box seeding: quickadd fixtures, then POLL via GReader until the
    //     target's own refresh brings the items in (never triggers a refresh) ---
    let seed = if login_ok {
        match seed(&client, &fixtures, &fixture_host, cfg.refresh_timeout) {
            Ok(s) => Some(s),
            Err(e) => {
                eprintln!("[checker] seeding failed: {e}");
                None
            }
        }
    } else {
        None
    };

    // --- second refresh (full mode): publish new items, poll again ---
    let second = if !cfg.quick && seed.is_some() {
        fixtures.publish_new_items();
        let expect = ITEMS_PER_FEED * 3 + 1; // at least one new item after second refresh is enough
        let seed_streams = seed
            .as_ref()
            .map(|s| s.stream_ids.clone())
            .unwrap_or_default();
        match poll_item_count(&client, expect, cfg.refresh_timeout) {
            Ok(ids) => Some(Seed {
                stream_ids: seed_streams,
                item_ids: ids,
                new_item_ids: Vec::new(),
            }),
            Err(e) => {
                eprintln!("[checker] second refresh poll failed: {e}");
                None
            }
        }
    } else {
        None
    };
    // compute new item ids = second.item_ids - seed.item_ids
    let mut second = second;
    if let (Some(s), Some(s2)) = (seed.as_ref(), second.as_mut()) {
        s2.new_item_ids = s2
            .item_ids
            .iter()
            .filter(|id| !s.item_ids.contains(id))
            .cloned()
            .collect();
    }

    // --- execute rules ---
    let mut ctx = Ctx {
        client,
        fixtures,
        fixture_host,
        seed,
        second,
        quick: cfg.quick,
        refresh_timeout: cfg.refresh_timeout,
        strict: cfg.strict,
    };
    let mut selected = select_rules(&cfg.filter);
    // Mutating rules run LAST so read-only rules always see the freshly seeded state.
    selected.sort_by_key(|r| is_mutating(r.rule_id) as u8); // stable: keeps table order within groups

    let mut results = Vec::new();
    for rule in selected {
        if cfg.quick && rule.requires_second_refresh {
            results.push(RuleResult {
                rule_id: rule.rule_id.into(),
                category: rule.category.into(),
                status: Status::Skip,
                detail: "skip (requires full mode: needs a second feed refresh)".into(),
                divergence: None,
            });
            continue;
        }
        let r = checks::run_rule(&mut ctx, rule);
        println!("  {} [{}] {}", r.rule_id, r.status, short(&r.detail, 100));
        results.push(r);
    }

    let report = Report::new(meta(&cfg, results.len()), results);
    let exit = if login_resp.is_err() {
        2
    } else if !login_ok || ctx.seed.is_none() {
        // login failed or seeding failed
        if report.has_failures() { 1 } else { 3 }
    } else if report.has_failures() {
        1
    } else {
        0
    };
    Ok((report, exit))
}

/// Select rules from `--filter` entries: an exact rule id ("AUTH-04") or a prefix
/// ("AUTH" -> all AUTH-* rules). Empty filter selects everything. Unknown entries
/// are reported on stderr and ignored.
pub fn select_rules(filter: &[String]) -> Vec<&'static crate::rules::Rule> {
    if filter.is_empty() {
        return RULES.iter().collect();
    }
    let mut out: Vec<&'static crate::rules::Rule> = Vec::new();
    for f in filter {
        let f = f.trim();
        if f.is_empty() {
            continue;
        }
        if let Some(r) = rule_by_id(f) {
            out.push(r); // exact rule id
        } else {
            // prefix match: --filter AUTH runs all AUTH-* rules
            let m: Vec<&'static crate::rules::Rule> =
                RULES.iter().filter(|r| r.rule_id.starts_with(f)).collect();
            if m.is_empty() {
                eprintln!("[checker] unknown rule id in --filter: {f}");
            }
            out.extend(m);
        }
    }
    out
}

/// Mutating rules (subscription edit, tag delete, edit-tag, mark-all-as-read).
pub fn is_mutating(rule_id: &str) -> bool {
    matches!(
        rule_id,
        "SUBS-05"
            | "SUBS-06"
            | "SUBS-07"
            | "SUBS-08"
            | "SUBS-13"
            | "SUBS-14"
            | "SUBS-16"
            | "EDIT-01"
            | "EDIT-02"
            | "EDIT-03"
            | "EDIT-04"
            | "EDIT-05"
            | "EDIT-06"
            | "EDIT-08"
            | "EDIT-09"
            | "EDIT-10"
    )
}

fn meta(cfg: &Config, _n: usize) -> Meta {
    Meta {
        label: cfg.label.clone(),
        base_url: cfg.base_url.clone(),
        mode: if cfg.quick {
            "quick".into()
        } else {
            "full".into()
        },
        date: now_iso(),
        fixture_port: 0, // filled by caller if needed
        filter: cfg.filter.clone(),
    }
}

pub fn now_iso() -> String {
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = ts.div_euclid(86400);
    let secs = ts.rem_euclid(86400);
    let (h, m, s) = (secs / 3600, (secs % 3600) / 60, secs % 60);
    // civil from days (Howard Hinnant's algorithm)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if mo <= 2 { y + 1 } else { y };
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{m:02}:{s:02}Z")
}

/// quickadd the fixture feeds, then poll stream/items/ids until all items arrived.
fn seed(
    client: &Client,
    fixtures: &FixtureServer,
    host: &str,
    refresh_timeout: u64,
) -> Result<Seed, String> {
    for path in fixtures.all_feed_paths() {
        let url = fixtures.feed_url(host, path);
        let r = client.post(
            "/reader/api/0/subscription/quickadd",
            &[],
            &[("quickadd", url.as_str())],
        )?;
        if r.status != 200 {
            return Err(format!("quickadd {url} -> HTTP {}", r.status));
        }
    }
    // stream ids from subscription/list
    let r = client.get("/reader/api/0/subscription/list", &[("output", "json")])?;
    let stream_ids: Vec<String> = if r.status == 200 {
        r.json()
            .ok()
            .and_then(|v| v.get("subscriptions").cloned())
            .and_then(|s| serde_json::from_value::<Vec<serde_json::Value>>(s).ok())
            .map(|subs| {
                subs.iter()
                    .filter_map(|s| s.get("id").and_then(|i| i.as_str()).map(String::from))
                    .collect()
            })
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let expect = ITEMS_PER_FEED * 3;
    let item_ids = poll_item_count(client, expect, refresh_timeout)?;
    Ok(Seed {
        stream_ids,
        item_ids,
        new_item_ids: Vec::new(),
    })
}

/// Poll reading-list item ids until at least `expect` items are visible.
fn poll_item_count(
    client: &Client,
    expect: usize,
    refresh_timeout: u64,
) -> Result<Vec<String>, String> {
    let start = Instant::now();
    let timeout = Duration::from_secs(refresh_timeout);
    loop {
        let r = client.get(
            "/reader/api/0/stream/items/ids",
            &[
                ("s", "user/-/state/com.google/reading-list"),
                ("n", "1000"),
                ("output", "json"),
            ],
        )?;
        if r.status == 200
            && let Ok(v) = r.json()
        {
            let ids: Vec<String> = v
                .get("itemRefs")
                .and_then(|x| x.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.get("id").and_then(|i| i.as_str()).map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            if ids.len() >= expect {
                return Ok(ids);
            }
            eprintln!("[checker] waiting for items: {}/{expect}", ids.len());
        }
        if start.elapsed() >= timeout {
            return Err(format!(
                "refresh timeout ({refresh_timeout}s) waiting for {expect} items"
            ));
        }
        std::thread::sleep(Duration::from_secs(5));
    }
}

fn short(s: &str, n: usize) -> String {
    if s.len() > n {
        format!("{}…", &s[..n])
    } else {
        s.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_empty_selects_all_rules() {
        assert_eq!(select_rules(&[]).len(), RULES.len());
    }

    #[test]
    fn filter_exact_rule_id() {
        let s = select_rules(&["AUTH-04".to_string()]);
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].rule_id, "AUTH-04");
    }

    #[test]
    fn filter_prefix_selects_whole_category() {
        let s = select_rules(&["STREAM".to_string()]);
        assert!(s.len() >= 15);
        assert!(s.iter().all(|r| r.rule_id.starts_with("STREAM")));
    }

    #[test]
    fn filter_unknown_yields_nothing() {
        assert!(select_rules(&["NOPE".to_string()]).is_empty());
        // lowercase does not prefix-match (ids are uppercase)
        assert!(select_rules(&["auth".to_string()]).is_empty());
    }

    #[test]
    fn filter_trims_and_skips_empty_entries() {
        // comma-splitting happens in the CLI parser; select_rules trims each entry
        let s = select_rules(&[
            "  AUTH-01 ".to_string(),
            String::new(),
            "SUBS-11".to_string(),
        ]);
        let ids: Vec<_> = s.iter().map(|r| r.rule_id).collect();
        assert_eq!(ids, vec!["AUTH-01", "SUBS-11"]);
    }

    #[test]
    fn mutating_rules_sort_last_and_stable() {
        let mut sel = select_rules(&[
            "EDIT-01".to_string(),
            "AUTH-01".to_string(),
            "SUBS-05".to_string(),
            "AUTH-02".to_string(),
        ]);
        sel.sort_by_key(|r| is_mutating(r.rule_id) as u8);
        let ids: Vec<_> = sel.iter().map(|r| r.rule_id).collect();
        // non-mutating first (original relative order), then mutating (original order)
        assert_eq!(ids, vec!["AUTH-01", "AUTH-02", "EDIT-01", "SUBS-05"]);
    }

    #[test]
    fn mutating_list_covers_all_edit_rules_and_subs_writes() {
        for r in RULES.iter().filter(|r| r.rule_id.starts_with("EDIT-")) {
            // EDIT-07 only checks that unknown tags are ignored: no state change
            if r.rule_id == "EDIT-07" {
                assert!(!is_mutating(r.rule_id));
            } else {
                assert!(is_mutating(r.rule_id), "{} should be mutating", r.rule_id);
            }
        }
        for id in [
            "SUBS-05", "SUBS-06", "SUBS-07", "SUBS-08", "SUBS-13", "SUBS-14", "SUBS-16",
        ] {
            assert!(is_mutating(id), "{id} should be mutating");
        }
        assert!(!is_mutating("AUTH-01"));
        assert!(!is_mutating("STREAM-01"));
        assert!(!is_mutating("SUBS-01"));
    }

    #[test]
    fn now_iso_is_utc_timestamp_shape() {
        let s = now_iso();
        assert_eq!(s.len(), 20);
        assert_eq!(&s[4..5], "-");
        assert_eq!(&s[7..8], "-");
        assert_eq!(&s[10..11], "T");
        assert_eq!(&s[13..14], ":");
        assert_eq!(&s[16..17], ":");
        assert_eq!(&s[19..20], "Z");
        assert!(s[..4].parse::<u32>().unwrap() >= 2024);
        let month = s[5..7].parse::<u32>().unwrap();
        assert!((1..=12).contains(&month));
    }
}

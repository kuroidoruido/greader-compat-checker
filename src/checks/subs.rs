//! subs category: subscription/list, quickadd, edit, tag/list, unread-count,
//! rename/disable-tag, export/import, ETag.

use super::{Ctx, err, fail, pass, warn};
use crate::rules::Rule;

fn absent_not_impl(rule: &Rule, what: &str) -> super::RuleResult {
    super::not_implemented(rule, &format!("{what} endpoint absent: 200 []"))
}

pub fn run(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    match rule.rule_id {
        "SUBS-01" => subs_01(ctx, rule),
        "SUBS-02" => subs_02(ctx, rule),
        "SUBS-03" => subs_03(ctx, rule),
        "SUBS-04" => subs_04(ctx, rule),
        "SUBS-05" => subs_05(ctx, rule),
        "SUBS-06" => subs_06(ctx, rule),
        "SUBS-07" => subs_07(ctx, rule),
        "SUBS-08" => subs_08(ctx, rule),
        "SUBS-09" => subs_09(ctx, rule),
        "SUBS-10" => subs_10(ctx, rule),
        "SUBS-11" => subs_11(ctx, rule),
        "SUBS-12" => subs_12(ctx, rule),
        "SUBS-13" => subs_13(ctx, rule),
        "SUBS-14" => subs_14(ctx, rule),
        "SUBS-15" => subs_15(ctx, rule),
        "SUBS-16" => subs_16(ctx, rule),
        "SUBS-17" => subs_17(ctx, rule),
        _ => err(rule, "unknown subs rule"),
    }
}

/// SUBS-01: output=json → 200 application/json {"subscriptions":[...]}.
fn subs_01(ctx: &Ctx, rule: &Rule) -> super::RuleResult {
    match ctx
        .client
        .get("/reader/api/0/subscription/list", &[("output", "json")])
    {
        Ok(r) if r.status == 200 => {
            let ct = r.content_type().unwrap_or("");
            if !ct.contains("application/json") {
                return fail(rule, format!("content-type {ct:?} not application/json"));
            }
            match r.json() {
                Ok(v) if v.get("subscriptions").and_then(|s| s.as_array()).is_some() => {
                    let n = v["subscriptions"].as_array().unwrap().len();
                    pass(
                        rule,
                        format!("200 application/json, subscriptions array ({n} feeds)"),
                    )
                }
                Ok(v) => fail(rule, format!("no subscriptions array: {v}")),
                Err(e) => fail(rule, e),
            }
        }
        Ok(r) => fail(rule, format!("status {}", r.status)),
        Err(e) => err(rule, e),
    }
}

/// SUBS-02: each subscription: id starts with feed/, string fields, categories array.
fn subs_02(ctx: &Ctx, rule: &Rule) -> super::RuleResult {
    let r = match ctx
        .client
        .get("/reader/api/0/subscription/list", &[("output", "json")])
    {
        Ok(r) if r.status == 200 => r,
        Ok(r) => return fail(rule, format!("status {}", r.status)),
        Err(e) => return err(rule, e),
    };
    let v = match r.json() {
        Ok(v) => v,
        Err(e) => return fail(rule, e),
    };
    let subs = v["subscriptions"].as_array().cloned().unwrap_or_default();
    if subs.is_empty() {
        return err(rule, "no subscriptions (seeding missing?)");
    }
    for s in &subs {
        let id = s.get("id").and_then(|x| x.as_str()).unwrap_or("");
        if !id.starts_with("feed/") {
            return fail(
                rule,
                format!("subscription id {id:?} does not start with feed/"),
            );
        }
        for f in ["title", "url", "htmlUrl", "iconUrl"] {
            if !s.get(f).map(|x| x.is_string()).unwrap_or(false) {
                return fail(rule, format!("field {f} missing or not a string in {id}"));
            }
        }
        match s.get("categories") {
            Some(c) if c.is_array() => {
                for cat in c.as_array().unwrap() {
                    let cid = cat.get("id").and_then(|x| x.as_str()).unwrap_or("");
                    if !cid.contains("user/") || !cid.contains("label/") {
                        return fail(rule, format!("category id {cid:?} not user/.../label/..."));
                    }
                    if !cat.get("label").map(|x| x.is_string()).unwrap_or(false) {
                        return fail(rule, format!("category {cid:?} has no label string"));
                    }
                }
            }
            _ => return fail(rule, format!("categories missing/not array in {id}")),
        }
    }
    pass(
        rule,
        format!(
            "{} subscriptions with feed/ ids, string fields, categories",
            subs.len()
        ),
    )
}

/// SUBS-03: without output param the response is still JSON (DIV-07 warning if 501/400).
fn subs_03(ctx: &Ctx, rule: &Rule) -> super::RuleResult {
    match ctx.client.get("/reader/api/0/subscription/list", &[]) {
        Ok(r) if r.status == 200 => match r.json() {
            Ok(v) if v.get("subscriptions").is_some() => {
                pass(rule, "no output param -> still JSON")
            }
            Ok(_) => fail(rule, "200 but no subscriptions key without output param"),
            Err(e) => fail(rule, format!("200 but not JSON: {e}")),
        },
        Ok(r) if r.status == 501 || r.status == 400 => warn(
            rule,
            "DIV-07",
            format!(
                "no output param -> HTTP {} (rule: JSON by default)",
                r.status
            ),
        ),
        Ok(r) => fail(rule, format!("no output param -> {}", r.status)),
        Err(e) => err(rule, e),
    }
}

/// SUBS-04: quickadd success = 200 JSON numResults>=1 + streamId feed/...;
/// failure = 200 numResults:0 (never an HTTP error).
fn subs_04(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    let seed = match super::need_seed(ctx, rule) {
        Ok(s) => s.clone(),
        Err(r) => return r,
    };
    // success case: re-quickadd an existing fixture feed
    let host = ctx.fixture_host.clone();
    let port = ctx.fixtures.port;
    let good = format!("http://{host}:{port}/fixtures/tech.xml");
    let r1 = ctx.client.post(
        "/reader/api/0/subscription/quickadd",
        &[],
        &[("quickadd", good.as_str())],
    );
    // failure case: unreachable URL
    let bad = "http://127.0.0.1:1/nothing.xml";
    let r2 = ctx.client.post(
        "/reader/api/0/subscription/quickadd",
        &[],
        &[("quickadd", bad)],
    );
    let _ = seed;
    match (r1, r2) {
        (Ok(a), Ok(b)) => {
            let mut problems = Vec::new();
            if a.status != 200 {
                problems.push(format!("quickadd(valid) -> {} (expected 200)", a.status));
            } else if let Ok(v) = a.json() {
                let nr = v.get("numResults").and_then(|x| x.as_i64()).unwrap_or(-1);
                let sid = v.get("streamId").and_then(|x| x.as_str()).unwrap_or("");
                if nr < 1 || !sid.starts_with("feed/") {
                    problems.push(format!("quickadd(valid) numResults={nr} streamId={sid:?}"));
                }
            } else {
                problems.push("quickadd(valid) body not JSON".into());
            }
            if b.status != 200 {
                problems.push(format!(
                    "quickadd(invalid) -> {} (expected 200 with numResults:0)",
                    b.status
                ));
            } else if let Ok(v) = b.json() {
                let nr = v.get("numResults").and_then(|x| x.as_i64()).unwrap_or(-1);
                if nr != 0 {
                    problems.push(format!("quickadd(invalid) numResults={nr} (expected 0)"));
                }
            }
            if problems.is_empty() {
                pass(
                    rule,
                    "quickadd: valid -> numResults>=1 + streamId feed/..., invalid -> 200 numResults:0",
                )
            } else {
                fail(rule, problems.join("; "))
            }
        }
        (Err(e), _) | (_, Err(e)) => err(rule, e),
    }
}

/// SUBS-05: ac=subscribe s=feed/<url> → 200 body OK; feed appears in subscription/list.
fn subs_05(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    let host = ctx.fixture_host.clone();
    let port = ctx.fixtures.port;
    let url = format!("http://{host}:{port}/fixtures/news.xml");
    let r = ctx.client.post(
        "/reader/api/0/subscription/edit",
        &[],
        &[("ac", "subscribe"), ("s", format!("feed/{url}").as_str())],
    );
    match r {
        Ok(r) if r.status == 200 && r.body.trim() == "OK" => {
            // check presence in list
            match ctx
                .client
                .get("/reader/api/0/subscription/list", &[("output", "json")])
            {
                Ok(l) if l.status == 200 => match l.json() {
                    Ok(v) => {
                        let found = v["subscriptions"]
                            .as_array()
                            .map(|a| {
                                a.iter().any(|s| {
                                    s.get("url")
                                        .and_then(|x| x.as_str())
                                        .map(|u| u.contains("news.xml"))
                                        .unwrap_or(false)
                                })
                            })
                            .unwrap_or(false);
                        if found {
                            pass(
                                rule,
                                "ac=subscribe -> OK, feed present in subscription/list",
                            )
                        } else {
                            fail(rule, "ac=subscribe -> OK but feed NOT in subscription/list")
                        }
                    }
                    Err(e) => err(rule, e),
                },
                Ok(l) => fail(rule, format!("list after subscribe -> {}", l.status)),
                Err(e) => err(rule, e),
            }
        }
        Ok(r) => fail(
            rule,
            format!(
                "ac=subscribe -> {} body {:?}",
                r.status,
                &r.body[..r.body.len().min(60)]
            ),
        ),
        Err(e) => err(rule, e),
    }
}

/// SUBS-06: ac=unsubscribe s=feed/<id> → OK; feed disappears from subscription/list.
fn subs_06(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    let seed = match super::need_seed(ctx, rule) {
        Ok(s) => s.clone(),
        Err(r) => return r,
    };
    // pick the last stream id (a fixture feed) to unsubscribe
    let sid = match seed.stream_ids.last() {
        Some(s) => s.clone(),
        None => return err(rule, "no stream id from seeding"),
    };
    let r = ctx.client.post(
        "/reader/api/0/subscription/edit",
        &[],
        &[("ac", "unsubscribe"), ("s", sid.as_str())],
    );
    match r {
        Ok(r) if r.status == 200 && r.body.trim() == "OK" => {
            match ctx
                .client
                .get("/reader/api/0/subscription/list", &[("output", "json")])
            {
                Ok(l) if l.status == 200 => match l.json() {
                    Ok(v) => {
                        let still = v["subscriptions"]
                            .as_array()
                            .map(|a| {
                                a.iter().any(|s| {
                                    s.get("id").and_then(|x| x.as_str()) == Some(sid.as_str())
                                })
                            })
                            .unwrap_or(false);
                        if still {
                            fail(
                                rule,
                                format!("ac=unsubscribe -> OK but {sid} still in list"),
                            )
                        } else {
                            pass(rule, format!("ac=unsubscribe {sid} -> OK, gone from list"))
                        }
                    }
                    Err(e) => err(rule, e),
                },
                Ok(l) => fail(rule, format!("list after unsubscribe -> {}", l.status)),
                Err(e) => err(rule, e),
            }
        }
        Ok(r) => fail(
            rule,
            format!(
                "ac=unsubscribe -> {} body {:?}",
                r.status,
                &r.body[..r.body.len().min(60)]
            ),
        ),
        Err(e) => err(rule, e),
    }
}

/// SUBS-07: ac=edit s=feed/<id> t=<title> → OK and renames.
fn subs_07(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    let seed = match super::need_seed(ctx, rule) {
        Ok(s) => s.clone(),
        Err(r) => return r,
    };
    let sid = match seed.stream_ids.first() {
        Some(s) => s.clone(),
        None => return err(rule, "no stream id"),
    };
    let new_title = "Renamed Fixture Feed";
    let r = ctx.client.post(
        "/reader/api/0/subscription/edit",
        &[],
        &[("ac", "edit"), ("s", sid.as_str()), ("t", new_title)],
    );
    match r {
        Ok(r) if r.status == 200 && r.body.trim() == "OK" => {
            match ctx
                .client
                .get("/reader/api/0/subscription/list", &[("output", "json")])
            {
                Ok(l) if l.status == 200 => match l.json() {
                    Ok(v) => {
                        let renamed = v["subscriptions"]
                            .as_array()
                            .map(|a| {
                                a.iter().any(|s| {
                                    s.get("id").and_then(|x| x.as_str()) == Some(sid.as_str())
                                        && s.get("title").and_then(|x| x.as_str())
                                            == Some(new_title)
                                })
                            })
                            .unwrap_or(false);
                        if renamed {
                            pass(rule, "ac=edit t=... -> OK, title renamed in list")
                        } else {
                            fail(rule, "ac=edit -> OK but title not renamed in list")
                        }
                    }
                    Err(e) => err(rule, e),
                },
                Ok(l) => fail(rule, format!("list -> {}", l.status)),
                Err(e) => err(rule, e),
            }
        }
        Ok(r) => fail(
            rule,
            format!(
                "ac=edit -> {} body {:?}",
                r.status,
                &r.body[..r.body.len().min(60)]
            ),
        ),
        Err(e) => err(rule, e),
    }
}

/// SUBS-08: a=user/-/label/<name> assigns the feed to a label, answers OK.
fn subs_08(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    let seed = match super::need_seed(ctx, rule) {
        Ok(s) => s.clone(),
        Err(r) => return r,
    };
    let sid = match seed.stream_ids.first() {
        Some(s) => s.clone(),
        None => return err(rule, "no stream id"),
    };
    let label = "user/-/label/compat-test";
    let r = ctx.client.post(
        "/reader/api/0/subscription/edit",
        &[],
        &[("ac", "edit"), ("s", sid.as_str()), ("a", label)],
    );
    match r {
        Ok(r) if r.status == 200 && r.body.trim() == "OK" => {
            match ctx
                .client
                .get("/reader/api/0/subscription/list", &[("output", "json")])
            {
                Ok(l) if l.status == 200 => match l.json() {
                    Ok(v) => {
                        let labeled = v["subscriptions"]
                            .as_array()
                            .map(|a| {
                                a.iter().any(|s| {
                                    s.get("id").and_then(|x| x.as_str()) == Some(sid.as_str())
                                        && s.get("categories")
                                            .and_then(|c| c.as_array())
                                            .map(|cats| {
                                                cats.iter().any(|c| {
                                                    c.get("id")
                                                        .and_then(|x| x.as_str())
                                                        .map(|i| i.contains("compat-test"))
                                                        .unwrap_or(false)
                                                })
                                            })
                                            .unwrap_or(false)
                                })
                            })
                            .unwrap_or(false);
                        if labeled {
                            pass(
                                rule,
                                "a=user/-/label/compat-test -> OK, feed has the label category",
                            )
                        } else {
                            fail(rule, "a=label -> OK but category not present on feed")
                        }
                    }
                    Err(e) => err(rule, e),
                },
                Ok(l) => fail(rule, format!("list -> {}", l.status)),
                Err(e) => err(rule, e),
            }
        }
        Ok(r) => fail(
            rule,
            format!(
                "a=label -> {} body {:?}",
                r.status,
                &r.body[..r.body.len().min(60)]
            ),
        ),
        Err(e) => err(rule, e),
    }
}

/// SUBS-09: tag/list output=json → {"tags":[...]} with starred present.
fn subs_09(ctx: &Ctx, rule: &Rule) -> super::RuleResult {
    match ctx
        .client
        .get("/reader/api/0/tag/list", &[("output", "json")])
    {
        Ok(r) if r.status == 200 && super::is_absent_body(&r.body) => {
            absent_not_impl(rule, "tag/list")
        }
        Ok(r) if r.status == 200 => match r.json() {
            Ok(v) => {
                let tags = v
                    .get("tags")
                    .and_then(|t| t.as_array())
                    .cloned()
                    .unwrap_or_default();
                let starred = tags.iter().any(|t| {
                    t.get("id")
                        .and_then(|x| x.as_str())
                        .map(|i| i.contains("com.google/starred"))
                        .unwrap_or(false)
                });
                if starred {
                    pass(
                        rule,
                        format!("tag/list JSON, {} tags, starred present", tags.len()),
                    )
                } else {
                    fail(rule, format!("starred tag missing in {tags:?}"))
                }
            }
            Err(e) => fail(rule, e),
        },
        Ok(r) => fail(rule, format!("tag/list -> {}", r.status)),
        Err(e) => err(rule, e),
    }
}

/// SUBS-10: the 4 system tags starred/read/reading-list/kept-unread present (DIV-08).
fn subs_10(ctx: &Ctx, rule: &Rule) -> super::RuleResult {
    match ctx
        .client
        .get("/reader/api/0/tag/list", &[("output", "json")])
    {
        Ok(r) if r.status == 200 && super::is_absent_body(&r.body) => {
            absent_not_impl(rule, "tag/list")
        }
        Ok(r) if r.status == 200 => match r.json() {
            Ok(v) => {
                let tags = v
                    .get("tags")
                    .and_then(|t| t.as_array())
                    .cloned()
                    .unwrap_or_default();
                let wanted = ["starred", "read", "reading-list", "kept-unread"];
                let missing: Vec<&str> = wanted
                    .iter()
                    .copied()
                    .filter(|w| {
                        !tags.iter().any(|t| {
                            t.get("id")
                                .and_then(|x| x.as_str())
                                .map(|i| i.contains(&format!("com.google/{w}")))
                                .unwrap_or(false)
                        })
                    })
                    .collect();
                if missing.is_empty() {
                    pass(rule, "all 4 system tags present")
                } else {
                    warn(
                        rule,
                        "DIV-08",
                        format!("missing system tags {missing:?} in tag/list"),
                    )
                }
            }
            Err(e) => fail(rule, e),
        },
        Ok(r) => fail(rule, format!("tag/list -> {}", r.status)),
        Err(e) => err(rule, e),
    }
}

/// SUBS-11: unread-count output=json shape.
fn subs_11(ctx: &Ctx, rule: &Rule) -> super::RuleResult {
    match ctx
        .client
        .get("/reader/api/0/unread-count", &[("output", "json")])
    {
        Ok(r) if r.status == 200 && super::is_absent_body(&r.body) => {
            absent_not_impl(rule, "unread-count")
        }
        Ok(r) if r.status == 200 => match r.json() {
            Ok(v) => {
                let max_ok = v.get("max").map(|m| m.is_number()).unwrap_or(false);
                let counts_ok = v
                    .get("unreadcounts")
                    .and_then(|u| u.as_array())
                    .map(|a| {
                        a.iter().all(|c| {
                            c.get("id").is_some()
                                && c.get("count").map(|x| x.is_number()).unwrap_or(false)
                                && c.get("newestItemTimestampUsec")
                                    .map(|x| x.is_string())
                                    .unwrap_or(false)
                        })
                    })
                    .unwrap_or(false);
                if max_ok && counts_ok {
                    pass(rule, "unread-count JSON shape ok (max + unreadcounts[])")
                } else {
                    fail(
                        rule,
                        format!(
                            "unread-count bad shape: max_ok={max_ok} counts_ok={counts_ok} {v}"
                        ),
                    )
                }
            }
            Err(e) => fail(rule, e),
        },
        Ok(r) => fail(rule, format!("unread-count -> {}", r.status)),
        Err(e) => err(rule, e),
    }
}

/// SUBS-12: all=1 includes zero-count feeds.
fn subs_12(ctx: &Ctx, rule: &Rule) -> super::RuleResult {
    let r_all = ctx.client.get(
        "/reader/api/0/unread-count",
        &[("output", "json"), ("all", "1")],
    );
    let r_def = ctx
        .client
        .get("/reader/api/0/unread-count", &[("output", "json")]);
    if let Ok(a) = &r_all
        && a.status == 200
        && super::is_absent_body(&a.body)
    {
        return absent_not_impl(rule, "unread-count");
    }
    match (r_all, r_def) {
        (Ok(a), Ok(d)) if a.status == 200 && d.status == 200 => {
            let na = a
                .json()
                .ok()
                .and_then(|v| {
                    v.get("unreadcounts")
                        .and_then(|u| u.as_array())
                        .map(|x| x.len())
                })
                .unwrap_or(0);
            let nd = d
                .json()
                .ok()
                .and_then(|v| {
                    v.get("unreadcounts")
                        .and_then(|u| u.as_array())
                        .map(|x| x.len())
                })
                .unwrap_or(0);
            if na >= nd {
                pass(rule, format!("all=1 -> {na} counts (default {nd})"))
            } else {
                fail(rule, format!("all=1 -> {na} counts < default {nd}"))
            }
        }
        (Ok(a), _) => fail(rule, format!("all=1 -> {}", a.status)),
        (Err(e), _) => err(rule, e),
    }
}

/// SUBS-13: rename-tag s=<label> dest=<label2> → 200 OK.
fn subs_13(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    // create label via SUBS-08 effect: use compat-test label if present, else create via subscription edit
    let r = ctx.client.post(
        "/reader/api/0/rename-tag",
        &[],
        &[
            ("s", "user/-/label/compat-test"),
            ("dest", "user/-/label/compat-renamed"),
        ],
    );
    match r {
        Ok(r) if r.status == 200 && r.body.trim() == "OK" => pass(rule, "rename-tag -> 200 OK"),
        Ok(r) => fail(
            rule,
            format!(
                "rename-tag -> {} body {:?}",
                r.status,
                &r.body[..r.body.len().min(60)]
            ),
        ),
        Err(e) => err(rule, e),
    }
}

/// SUBS-14: disable-tag s=<label> (repeated) → 200 OK.
fn subs_14(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    let r1 = ctx.client.post(
        "/reader/api/0/disable-tag",
        &[],
        &[("s", "user/-/label/compat-renamed")],
    );
    let r2 = ctx.client.post(
        "/reader/api/0/disable-tag",
        &[],
        &[("s", "user/-/label/compat-renamed")],
    );
    match (r1, r2) {
        (Ok(a), Ok(b))
            if a.status == 200
                && b.status == 200
                && a.body.trim() == "OK"
                && b.body.trim() == "OK" =>
        {
            pass(rule, "disable-tag repeated -> 200 OK both times")
        }
        (Ok(a), Ok(b)) => fail(
            rule,
            format!(
                "disable-tag -> {}/{} bodies {:?}/{:?}",
                a.status,
                b.status,
                a.body.trim(),
                b.body.trim()
            ),
        ),
        (Err(e), _) | (_, Err(e)) => err(rule, e),
    }
}

/// SUBS-15: subscription/export → OPML document.
fn subs_15(ctx: &Ctx, rule: &Rule) -> super::RuleResult {
    match ctx.client.get("/reader/api/0/subscription/export", &[]) {
        Ok(r) if r.status == 200 && super::is_absent_body(&r.body) => {
            absent_not_impl(rule, "subscription/export")
        }
        Ok(r) if r.status == 200 => {
            let ct = r.content_type().unwrap_or("");
            let cd = r.header("content-disposition").unwrap_or("");
            let is_opml = ct.contains("opml") || r.body.contains("<opml");
            let attachment = cd.contains("attachment");
            if is_opml && attachment {
                pass(rule, format!("export -> 200 opml ({ct}) attachment ({cd})"))
            } else if is_opml {
                pass(
                    rule,
                    format!("export -> 200 opml ({ct}), content-disposition={cd:?}"),
                )
            } else {
                fail(
                    rule,
                    format!("export -> 200 but not opml: ct={ct:?} body={:.80}", r.body),
                )
            }
        }
        Ok(r) => fail(rule, format!("export -> {}", r.status)),
        Err(e) => err(rule, e),
    }
}

/// SUBS-16: subscription/import with raw OPML body → 200 OK.
fn subs_16(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    let seed = match super::need_seed(ctx, rule) {
        Ok(s) => s.clone(),
        Err(r) => return r,
    };
    let url = seed
        .stream_ids
        .first()
        .map(|_| {
            format!(
                "http://{}:{}/fixtures/tech.xml",
                ctx.fixture_host, ctx.fixtures.port
            )
        })
        .unwrap_or_default();
    let opml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><opml version=\"2.0\"><head><title>compat import</title></head><body><outline type=\"rss\" text=\"Tech Fixture\" xmlUrl=\"{url}\"/></body></opml>"
    );
    let r = ctx
        .client
        .post_body("/reader/api/0/subscription/import", "text/x-opml", &opml);
    match r {
        Ok(r) if r.status == 200 && r.body.trim() == "OK" => pass(rule, "import OPML -> 200 OK"),
        Ok(r) => fail(
            rule,
            format!(
                "import -> {} body {:?}",
                r.status,
                &r.body[..r.body.len().min(60)]
            ),
        ),
        Err(e) => err(rule, e),
    }
}

/// SUBS-17: subscription/list and tag/list carry an ETag; If-None-Match → 304 empty.
fn subs_17(ctx: &Ctx, rule: &Rule) -> super::RuleResult {
    let mut problems = Vec::new();
    for path in ["/reader/api/0/subscription/list", "/reader/api/0/tag/list"] {
        let r = ctx.client.get(path, &[("output", "json")]);
        match r {
            Ok(r) if r.status == 200 => {
                let etag = r.header("etag").map(|s| s.to_string());
                match etag {
                    Some(e) => {
                        // If-None-Match via raw request with header
                        let url = ctx.client.url(&format!("{path}?output=json"));
                        let auth = format!(
                            "GoogleLogin auth={}",
                            ctx.client.auth.clone().unwrap_or_default()
                        );
                        let r2 = ctx.client.agent_get_with(&url, &auth); // no INM yet
                        let _ = r2;
                        let req = ctx.client.agent_get_inm(&url, &auth, &e);
                        match req {
                            Ok(r2) if r2.status == 304 && r2.body.is_empty() => {}
                            Ok(r2) => problems.push(format!(
                                "{path}: If-None-Match -> {} (expected 304 empty)",
                                r2.status
                            )),
                            Err(e) => problems.push(format!("{path}: If-None-Match error {e}")),
                        }
                    }
                    None => problems.push(format!("{path}: no ETag header")),
                }
            }
            Ok(r) => problems.push(format!("{path} -> {}", r.status)),
            Err(e) => problems.push(format!("{path}: {e}")),
        }
    }
    if problems.is_empty() {
        pass(
            rule,
            "subscription/list + tag/list have ETag; If-None-Match -> 304 empty",
        )
    } else {
        warn(rule, "DIV-31", problems.join("; "))
    }
}

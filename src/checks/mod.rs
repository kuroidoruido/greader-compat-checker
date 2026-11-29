//! Rule checks, one module per category. Each `run` dispatches on rule_id.

pub mod auth;
pub mod cors;
pub mod edit;
pub mod formats;
pub mod items;
pub mod limits;
pub mod streams;
pub mod subs;

use crate::client::Client;
use crate::fixtures::FixtureServer;
use crate::report::{RuleResult, Status};
use crate::rules::Rule;

/// Shared context for all rule checks.
pub struct Ctx {
    pub client: Client,
    pub fixtures: FixtureServer,
    pub fixture_host: String,
    /// Result of the first seeding (quickadd + first refresh poll). None = setup failed.
    pub seed: Option<Seed>,
    /// Result of the second refresh (full mode only).
    pub second: Option<Seed>,
    pub quick: bool,
    pub refresh_timeout: u64,
    pub strict: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Seed {
    /// feed/... stream ids from subscription/list, in fixture order.
    pub stream_ids: Vec<String>,
    /// decimal item ids seen in reading-list after the refresh.
    pub item_ids: Vec<String>,
    /// decimal ids of items published after the first refresh (full mode).
    pub new_item_ids: Vec<String>,
}

pub fn run_rule(ctx: &mut Ctx, rule: &Rule) -> RuleResult {
    // dispatch on the rule-id prefix (the CSV category is not always the module,
    // e.g. STREAM-02 is categorized "limits")
    let prefix = rule.rule_id.split('-').next().unwrap_or("");
    let mut res = match prefix {
        "AUTH" => auth::run(ctx, rule),
        "SUBS" => subs::run(ctx, rule),
        "STREAM" => streams::run(ctx, rule),
        "ITEMS" => items::run(ctx, rule),
        "EDIT" => edit::run(ctx, rule),
        "LIMITS" => limits::run(ctx, rule),
        "CORS" => cors::run(ctx, rule),
        "FMT" => formats::run(ctx, rule),
        other => err(rule, format!("unknown rule prefix {other}")),
    };
    // An absent endpoint (404) means the feature is not implemented -> fail "not implemented".
    if matches!(res.status, Status::Fail | Status::Error) && res.detail.contains("404") {
        res = RuleResult {
            rule_id: res.rule_id,
            category: res.category,
            status: Status::Fail,
            detail: format!(
                "not implemented (endpoint absent: 404) — was: {}",
                res.detail
            ),
            divergence: None,
        };
    }
    // A transport failure that survives the client's one retry is the server's
    // behavior (it drops connections) -> fail, not a checker-side error.
    if res.status == Status::Error && res.detail.contains("HTTP transport error") {
        res = RuleResult {
            rule_id: res.rule_id,
            category: res.category,
            status: Status::Fail,
            detail: format!("connection failed even after 1 retry — {}", res.detail),
            divergence: None,
        };
    }
    if res.status == Status::Warning && ctx.strict {
        res.status = Status::Fail;
    }
    res
}

pub fn pass(rule: &Rule, detail: impl Into<String>) -> RuleResult {
    RuleResult {
        rule_id: rule.rule_id.into(),
        category: rule.category.into(),
        status: Status::Pass,
        detail: detail.into(),
        divergence: None,
    }
}

pub fn warn(rule: &Rule, div: &str, detail: impl Into<String>) -> RuleResult {
    RuleResult {
        rule_id: rule.rule_id.into(),
        category: rule.category.into(),
        status: Status::Warning,
        detail: detail.into(),
        divergence: Some(div.into()),
    }
}

pub fn fail(rule: &Rule, detail: impl Into<String>) -> RuleResult {
    RuleResult {
        rule_id: rule.rule_id.into(),
        category: rule.category.into(),
        status: Status::Fail,
        detail: detail.into(),
        divergence: None,
    }
}

pub fn err(rule: &Rule, detail: impl Into<String>) -> RuleResult {
    RuleResult {
        rule_id: rule.rule_id.into(),
        category: rule.category.into(),
        status: Status::Error,
        detail: detail.into(),
        divergence: None,
    }
}

/// Endpoint absent (404, or generic 200 [] fallback): the feature is not implemented.
/// Reported as fail with a "not implemented" comment, per project policy.
pub fn not_implemented(rule: &Rule, reason: &str) -> RuleResult {
    RuleResult {
        rule_id: rule.rule_id.into(),
        category: rule.category.into(),
        status: Status::Fail,
        detail: format!("not implemented ({reason})"),
        divergence: None,
    }
}

/// Helper: a rule needs the seeding; returns Some(seed) or an error result.
pub fn need_seed<'a>(ctx: &'a Ctx, rule: &Rule) -> Result<&'a Seed, RuleResult> {
    ctx.seed.as_ref().ok_or_else(|| {
        err(
            rule,
            "setup impossible via GReader (subscription to fixtures failed or refresh timeout)",
        )
    })
}

/// A GReader endpoint that does not exist often answers 200 with body `[]`
/// (generic fallback) — that means "endpoint absent" => not implemented (fail).
pub fn is_absent_body(body: &str) -> bool {
    body.trim() == "[]"
}

/// decimal item id -> long form tag:google.com,2005:reader/item/<16 hex zero-padded>
pub fn decimal_to_long(dec: &str) -> Option<String> {
    dec.parse::<u128>()
        .ok()
        .map(|v| format!("tag:google.com,2005:reader/item/{v:016x}"))
}

/// long form (or bare 16-hex) -> decimal string
pub fn long_to_decimal(id: &str) -> Option<String> {
    let h = id
        .strip_prefix("tag:google.com,2005:reader/item/")
        .unwrap_or(id);
    u128::from_str_radix(h.trim(), 16)
        .ok()
        .map(|v| v.to_string())
}

/// GET stream/items/ids for a stream; returns (ids, continuation).
pub fn stream_ids(
    ctx: &Ctx,
    stream: &str,
    extra: &[(&str, &str)],
) -> Result<(Vec<String>, Option<String>), String> {
    let mut q: Vec<(&str, &str)> = vec![("s", stream), ("output", "json")];
    q.extend_from_slice(extra);
    let r = ctx.client.get("/reader/api/0/stream/items/ids", &q)?;
    if r.status != 200 {
        return Err(format!("items/ids {stream} -> {}", r.status));
    }
    let v = r.json()?;
    let ids = v
        .get("itemRefs")
        .and_then(|x| x.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.get("id").and_then(|i| i.as_str()).map(String::from))
                .collect()
        })
        .unwrap_or_default();
    let cont = v
        .get("continuation")
        .and_then(|c| c.as_str())
        .map(String::from);
    Ok((ids, cont))
}

/// GET stream/contents/<stream>; returns parsed JSON.
pub fn stream_contents(
    ctx: &Ctx,
    stream: &str,
    extra: &[(&str, &str)],
) -> Result<serde_json::Value, String> {
    let mut q: Vec<(&str, &str)> = vec![("output", "json")];
    q.extend_from_slice(extra);
    let path = format!("/reader/api/0/stream/contents/{stream}");
    let r = ctx.client.get(&path, &q)?;
    if r.status != 200 {
        return Err(format!("contents {stream} -> {}", r.status));
    }
    r.json()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimal_long_roundtrip() {
        let long = decimal_to_long("123456789").unwrap();
        assert_eq!(long, "tag:google.com,2005:reader/item/00000000075bcd15");
        assert_eq!(long_to_decimal(&long).unwrap(), "123456789");
        assert_eq!(long_to_decimal("00000000075bcd15").unwrap(), "123456789");
        assert!(decimal_to_long("not-a-number").is_none());
    }

    #[test]
    fn absent_body_detection() {
        assert!(is_absent_body("[]"));
        assert!(is_absent_body("  []\n"));
        assert!(!is_absent_body("{\"a\":1}"));
    }

    #[test]
    fn not_implemented_is_a_fail_with_comment() {
        let rule = crate::rules::rule_by_id("AUTH-01").unwrap();
        let r = not_implemented(rule, "endpoint absent: 404");
        assert_eq!(r.status, crate::report::Status::Fail);
        assert_eq!(r.rule_id, "AUTH-01");
        assert_eq!(r.detail, "not implemented (endpoint absent: 404)");
        assert!(r.divergence.is_none());
    }
}

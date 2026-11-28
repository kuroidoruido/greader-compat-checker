//! formats category: JSON content types, escaping, POST on read endpoints,
//! unknown endpoints.

use super::{Ctx, err, fail, pass, warn};
use crate::rules::Rule;

pub fn run(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    match rule.rule_id {
        "FMT-01" => f01(ctx, rule),
        "FMT-02" => f02(ctx, rule),
        "FMT-03" => f03(ctx, rule),
        "FMT-04" => f04(ctx, rule),
        _ => err(rule, "unknown formats rule"),
    }
}

/// FMT-01: output=json → Content-Type application/json + JSON body.
fn f01(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    if super::need_seed(ctx, rule).is_err() {
        return err(rule, "no seed");
    }
    match ctx
        .client
        .get("/reader/api/0/subscription/list", &[("output", "json")])
    {
        Ok(r) if r.status == 200 => {
            let ct = r.content_type().unwrap_or("");
            if ct.contains("application/json") && r.json().is_ok() {
                pass(rule, format!("output=json -> {ct} + JSON body"))
            } else {
                fail(
                    rule,
                    format!("output=json -> ct={ct:?} json_ok={}", r.json().is_ok()),
                )
            }
        }
        Ok(r) => fail(rule, format!("-> {}", r.status)),
        Err(e) => err(rule, e),
    }
}

/// FMT-02: JSON strings not HTML-escaped, slashes not escaped.
fn f02(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    if super::need_seed(ctx, rule).is_err() {
        return err(rule, "no seed");
    }
    match ctx
        .client
        .get("/reader/api/0/subscription/list", &[("output", "json")])
    {
        Ok(r) if r.status == 200 => {
            let mut problems = Vec::new();
            if r.body.contains("\\u003c")
                || r.body.contains("\\u003e")
                || r.body.contains("\\u0026")
            {
                problems.push("HTML-escaped unicode (\\u003c etc.) present");
            }
            if r.body.contains("\\/") {
                problems.push("escaped slashes (\\/) present");
            }
            if problems.is_empty() {
                pass(rule, "JSON body: no HTML escaping, no escaped slashes")
            } else {
                fail(rule, problems.join("; "))
            }
        }
        Ok(r) => fail(rule, format!("-> {}", r.status)),
        Err(e) => err(rule, e),
    }
}

/// FMT-03: read endpoints also answer POST (params in body and/or query).
fn f03(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    if super::need_seed(ctx, rule).is_err() {
        return err(rule, "no seed");
    }
    let r = ctx.client.post(
        "/reader/api/0/subscription/list",
        &[("output", "json")],
        &[],
    );
    match r {
        Ok(r) if r.status == 200 && super::is_absent_body(&r.body) => {
            super::not_implemented(rule, "POST on read endpoint not routed: 200 []")
        }
        Ok(r)
            if r.status == 200
                && r.json()
                    .map(|v| v.get("subscriptions").is_some())
                    .unwrap_or(false) =>
        {
            pass(rule, "subscription/list answers POST with JSON")
        }
        Ok(r) => fail(
            rule,
            format!(
                "POST subscription/list -> {} (read endpoints should answer POST)",
                r.status
            ),
        ),
        Err(e) => err(rule, e),
    }
}

/// FMT-04: unknown /reader/api/0/* endpoints do not 5xx (DIV-21: 200 [] or empty; 400 = warning).
fn f04(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    if super::need_seed(ctx, rule).is_err() {
        return err(rule, "no seed");
    }
    match ctx.client.get(
        "/reader/api/0/definitely-unknown-endpoint-xyz",
        &[("output", "json")],
    ) {
        Ok(r) if r.status >= 500 => fail(rule, format!("unknown endpoint -> {} (5xx)", r.status)),
        Ok(r) if r.status == 200 => pass(rule, "unknown endpoint -> 200 (no 5xx)"),
        Ok(r) if r.status == 400 => warn(
            rule,
            "DIV-21",
            "unknown endpoint -> 400 (rule: 200 with [] or empty)".to_string(),
        ),
        Ok(r) => warn(
            rule,
            "DIV-21",
            format!("unknown endpoint -> {} (rule: 200, no 5xx)", r.status),
        ),
        Err(e) => err(rule, e),
    }
}

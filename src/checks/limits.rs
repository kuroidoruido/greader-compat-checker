//! limits category: GET on write endpoints, oversized bodies.

use super::{Ctx, err, fail, pass, warn};
use crate::rules::Rule;

pub fn run(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    match rule.rule_id {
        "LIMITS-01" => l01(ctx, rule),
        "LIMITS-02" => l02(ctx, rule),
        "STREAM-02" => stream_02(ctx, rule), // categorized "limits" in rules.csv
        _ => err(rule, "unknown limits rule"),
    }
}

/// LIMITS-01: GET on a write endpoint = 405 with Allow: POST (DIV-17: 400 = warning).
fn l01(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    if super::need_seed(ctx, rule).is_err() {
        return err(rule, "no seed");
    }
    match ctx.client.get("/reader/api/0/edit-tag", &[]) {
        Ok(r) if r.status == 405 => {
            let allow = r.header("allow").unwrap_or("");
            if allow.to_uppercase().contains("POST") {
                pass(rule, "GET on write endpoint -> 405 Allow: POST")
            } else {
                fail(rule, format!("405 but Allow header = {allow:?}"))
            }
        }
        Ok(r) if r.status == 400 => warn(
            rule,
            "DIV-17",
            "GET on write endpoint -> 400 (rule: 405 Allow: POST)",
        ),
        Ok(r) if r.status == 200 => warn(
            rule,
            "DIV-17",
            "GET on write endpoint -> 200 (rule: 405 Allow: POST)",
        ),
        Ok(r) => fail(
            rule,
            format!("GET on write endpoint -> {} (expected 405)", r.status),
        ),
        Err(e) => err(rule, e),
    }
}

/// LIMITS-02: oversized POST body rejected (413/400), never silently acted on (DIV-18).
fn l02(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    if super::need_seed(ctx, rule).is_err() {
        return err(rule, "no seed");
    }
    let big = "x".repeat(5 * 1024 * 1024); // 5 MiB
    let url = ctx.client.url("/reader/api/0/edit-tag");
    let auth = format!(
        "GoogleLogin auth={}",
        ctx.client.auth.clone().unwrap_or_default()
    );
    let t = ctx.client.t_token.clone().unwrap_or_default();
    let body = format!(
        "T={}&i=1&a=user%2F-%2Fstate%2Fcom.google%2Fread&pad={}",
        crate::client::urlencode(&t),
        big
    );
    let r = ctx
        .client
        .agent_post_body(&url, &auth, "application/x-www-form-urlencoded", &body);
    match r {
        Ok(r) if r.status == 413 || r.status == 400 => pass(
            rule,
            format!(
                "5 MiB POST body -> {} (rejected, not silently acted on)",
                r.status
            ),
        ),
        Ok(r) if r.status == 200 => warn(
            rule,
            "DIV-18",
            format!(
                "5 MiB POST body -> 200 (silently truncated/capped, body={:?})",
                &r.body[..r.body.len().min(40)]
            ),
        ),
        Ok(r) => fail(rule, format!("5 MiB POST body -> {}", r.status)),
        Err(e) => err(rule, e),
    }
}

/// STREAM-02 (categorized limits in rules.csv): n accepted up to 10000.
fn stream_02(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    if super::need_seed(ctx, rule).is_err() {
        return err(rule, "no seed");
    }
    match super::stream_ids(
        ctx,
        "user/-/state/com.google/reading-list",
        &[("n", "10000")],
    ) {
        Ok((ids, _)) => pass(rule, format!("n=10000 accepted, {} ids", ids.len())),
        Err(e) => fail(rule, format!("n=10000 rejected: {e}")),
    }
}

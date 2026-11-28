//! cors category: ACAO on API responses, OPTIONS preflight.

use super::{Ctx, err, fail, pass, warn};
use crate::rules::Rule;

pub fn run(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    match rule.rule_id {
        "CORS-01" => c01(ctx, rule),
        "CORS-02" => c02(ctx, rule),
        _ => err(rule, "unknown cors rule"),
    }
}

/// CORS-01: API responses carry Access-Control-Allow-Origin: * (DIV-19 if absent).
fn c01(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    if super::need_seed(ctx, rule).is_err() {
        return err(rule, "no seed");
    }
    let mut missing = Vec::new();
    // one GReader API GET
    match ctx
        .client
        .get("/reader/api/0/subscription/list", &[("output", "json")])
    {
        Ok(r) if r.status == 200 => {
            if r.header("access-control-allow-origin") != Some("*") {
                missing.push(format!(
                    "subscription/list ACAO={:?}",
                    r.header("access-control-allow-origin")
                ));
            }
        }
        Ok(r) => return fail(rule, format!("subscription/list -> {}", r.status)),
        Err(e) => return err(rule, e),
    }
    // and the ClientLogin response
    match ctx.client.login_raw(
        &ctx.client.user.clone(),
        &ctx.client.password.clone(),
        false,
    ) {
        Ok(r) if r.status == 200 => {
            if r.header("access-control-allow-origin") != Some("*") {
                missing.push(format!(
                    "ClientLogin ACAO={:?}",
                    r.header("access-control-allow-origin")
                ));
            }
        }
        Ok(_) => {}
        Err(e) => return err(rule, e),
    }
    if missing.is_empty() {
        pass(rule, "ACAO:* on API + ClientLogin responses")
    } else {
        warn(
            rule,
            "DIV-19",
            format!("missing ACAO:*: {}", missing.join("; ")),
        )
    }
}

/// CORS-02: OPTIONS preflight → 204 empty BEFORE auth, with ACAO:* + allow-methods/headers.
fn c02(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    let url = ctx.client.url("/reader/api/0/subscription/list");
    match ctx.client.options_raw(&url) {
        Ok(r) if r.status == 204 => {
            let acao = r.header("access-control-allow-origin") == Some("*");
            let methods = r.header("access-control-allow-methods").is_some();
            let headers = r.header("access-control-allow-headers").is_some();
            if acao && methods && headers && r.body.is_empty() {
                pass(
                    rule,
                    "OPTIONS pre-auth -> 204 empty + ACAO:* + allow-methods/headers",
                )
            } else {
                warn(
                    rule,
                    "DIV-20",
                    format!(
                        "OPTIONS -> 204 but ACAO={acao} methods={methods} headers={headers} body_empty={}",
                        r.body.is_empty()
                    ),
                )
            }
        }
        Ok(r) if r.status == 401 || r.status == 403 || r.status == 405 || r.status == 404 => warn(
            rule,
            "DIV-20",
            format!("OPTIONS pre-auth -> {} (rule: 204 before auth)", r.status),
        ),
        Ok(r) => fail(rule, format!("OPTIONS -> {} (expected 204)", r.status)),
        Err(e) => err(rule, e),
    }
}

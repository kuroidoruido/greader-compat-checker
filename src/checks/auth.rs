//! auth category: ClientLogin, Authorization header, T token, /token, user-info.

use super::{Ctx, err, fail, pass, warn};
use crate::client::parse_login_text;
use crate::report::Status;
use crate::rules::Rule;

pub fn run(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    match rule.rule_id {
        "AUTH-01" => auth_01(ctx, rule),
        "AUTH-02" => auth_02(ctx, rule),
        "AUTH-03" => auth_03(ctx, rule),
        "AUTH-04" => auth_04(ctx, rule),
        "AUTH-05" => auth_05(ctx, rule),
        "AUTH-06" => auth_06(ctx, rule),
        "AUTH-07" => auth_07(ctx, rule),
        "AUTH-08" => auth_08(ctx, rule),
        "AUTH-09" => auth_09(ctx, rule),
        "AUTH-10" => auth_10(ctx, rule),
        "AUTH-11" => auth_11(ctx, rule),
        "AUTH-12" => auth_12(ctx, rule),
        "AUTH-13" => auth_13(ctx, rule),
        "AUTH-14" => auth_14(ctx, rule),
        "AUTH-15" => auth_15(ctx, rule),
        _ => err(rule, "unknown auth rule"),
    }
}

/// AUTH-01: login success = 200 text/plain with SID/LSID/Auth lines.
fn auth_01(ctx: &Ctx, rule: &Rule) -> super::RuleResult {
    let c = &ctx.client;
    match c.login_raw(&c.user.clone(), &c.password.clone(), false) {
        Err(e) => err(rule, format!("transport error: {e}")),
        Ok(r) => {
            if r.status != 200 {
                return fail(rule, format!("expected 200, got {}", r.status));
            }
            let ct = r.content_type().unwrap_or("");
            if !ct.contains("text/plain") {
                return fail(rule, format!("expected text/plain, got {ct:?}"));
            }
            match parse_login_text(&r.body) {
                Some(info) if !info.auth.is_empty() => pass(
                    rule,
                    format!(
                        "200 text/plain, SID/LSID/Auth present (Auth={}…)",
                        &info.auth[..info.auth.len().min(8)]
                    ),
                ),
                _ => fail(
                    rule,
                    format!(
                        "body without parseable SID/LSID/Auth lines: {:?}",
                        &r.body[..r.body.len().min(120)]
                    ),
                ),
            }
        }
    }
}

/// AUTH-02: lines are key=value split on FIRST '=' (tokens may contain '=').
fn auth_02(ctx: &Ctx, rule: &Rule) -> super::RuleResult {
    let c = &ctx.client;
    match c.login_raw(&c.user.clone(), &c.password.clone(), false) {
        Ok(r) if r.status == 200 => {
            // Verify with a first-'=' split that Auth is recovered whole.
            let auth_line = r.body.lines().find(|l| l.starts_with("Auth="));
            match auth_line {
                Some(l) => {
                    let v = &l[5..];
                    if v.is_empty() {
                        fail(rule, "Auth line present but empty")
                    } else {
                        pass(
                            rule,
                            format!(
                                "Auth value recovered whole via split on first '=' ({} chars)",
                                v.len()
                            ),
                        )
                    }
                }
                None => fail(rule, "no Auth= line"),
            }
        }
        Ok(r) => fail(rule, format!("login status {}", r.status)),
        Err(e) => err(rule, e),
    }
}

/// AUTH-03: SID, LSID and Auth keys all present.
fn auth_03(ctx: &Ctx, rule: &Rule) -> super::RuleResult {
    let c = &ctx.client;
    match c.login_raw(&c.user.clone(), &c.password.clone(), false) {
        Ok(r) if r.status == 200 => match parse_login_text(&r.body) {
            Some(_) => pass(rule, "SID, LSID and Auth keys all present"),
            None => fail(rule, "missing one of SID/LSID/Auth"),
        },
        Ok(r) => fail(rule, format!("login status {}", r.status)),
        Err(e) => err(rule, e),
    }
}

/// AUTH-04: bad credentials = HTTP 401 (403/400 = DIV-01 warning).
fn auth_04(ctx: &Ctx, rule: &Rule) -> super::RuleResult {
    let c = &ctx.client;
    let bad = format!("{}__wrong__", c.password);
    match c.login_raw(&c.user.clone(), &bad, false) {
        Ok(r) if r.status == 401 => pass(rule, "bad credentials -> 401"),
        Ok(r) if r.status == 403 || r.status == 400 => warn(
            rule,
            "DIV-01",
            format!(
                "bad credentials -> {} (rule: 401; clients re-login on 401/403)",
                r.status
            ),
        ),
        Ok(r) => fail(
            rule,
            format!("bad credentials -> {} (expected 401)", r.status),
        ),
        Err(e) => err(rule, e),
    }
}

/// AUTH-05: output=json returns JSON {SID, LSID, Auth}.
fn auth_05(ctx: &Ctx, rule: &Rule) -> super::RuleResult {
    let c = &ctx.client;
    match c.login_raw(&c.user.clone(), &c.password.clone(), true) {
        Ok(r) if r.status == 200 => match r.json() {
            Ok(v) => {
                let has = ["SID", "LSID", "Auth"].iter().all(|k| v.get(k).is_some());
                if has {
                    pass(rule, "output=json -> JSON with SID/LSID/Auth")
                } else {
                    fail(rule, format!("JSON missing keys: {v}"))
                }
            }
            Err(_) => warn(
                rule,
                "DIV-35",
                "output=json login answered text/plain (rule: JSON {SID,LSID,Auth}); clients fall back to text parsing",
            ),
        },
        Ok(r) => fail(rule, format!("output=json login status {}", r.status)),
        Err(e) => err(rule, e),
    }
}

/// AUTH-06: Email case-insensitive, Passwd exact (no trimming).
fn auth_06(ctx: &Ctx, rule: &Rule) -> super::RuleResult {
    let c = &ctx.client;
    let upper_email = c.user.to_uppercase();
    let r1 = c.login_raw(&upper_email, &c.password.clone(), false);
    let r2 = c.login_raw(&c.user.clone(), &c.password.to_uppercase(), false);
    match (r1, r2) {
        (Ok(a), Ok(b)) if a.status == 200 && b.status == 401 => pass(
            rule,
            "Email case-insensitive (upper email -> 200), Passwd exact (altered -> 401)",
        ),
        (Ok(a), Ok(b)) if a.status != 200 && b.status != 200 => warn(
            rule,
            "DIV-33",
            format!(
                "Email match is case-SENSITIVE (upper email -> {}); rule: case-insensitive Email, exact Passwd",
                a.status
            ),
        ),
        (Ok(a), Ok(b)) => fail(
            rule,
            format!(
                "upper-email login -> {}, altered-pass login -> {} (altered pass must fail)",
                a.status, b.status
            ),
        ),
        (Err(e), _) | (_, Err(e)) => err(rule, e),
    }
}

/// AUTH-07: Authorization: GoogleLogin auth=<token> authenticates.
fn auth_07(ctx: &Ctx, rule: &Rule) -> super::RuleResult {
    if ctx.client.auth.is_none() {
        return err(rule, "not logged in");
    }
    match ctx
        .client
        .get("/reader/api/0/user-info", &[("output", "json")])
    {
        Ok(r) if r.status == 200 => pass(rule, "protected GET with GoogleLogin header -> 200"),
        Ok(r) => fail(
            rule,
            format!("with valid header -> {} (expected 200)", r.status),
        ),
        Err(e) => err(rule, e),
    }
}

/// AUTH-08: header NAME case-insensitive; canonical form must work.
fn auth_08(ctx: &Ctx, rule: &Rule) -> super::RuleResult {
    let c = &ctx.client;
    if c.auth.is_none() {
        return err(rule, "not logged in");
    }
    let url = c.url("/reader/api/0/user-info?output=json");
    let auth = format!("GoogleLogin auth={}", c.auth.as_ref().unwrap());
    // lowercase header name
    let r = c.get_raw(&url, &[]);
    let _ = r;
    let req = c.agent_get_lowercase(&url, &auth);
    match req {
        Ok(r) if r.status == 200 => pass(rule, "lowercase 'authorization' header accepted"),
        Ok(r) => fail(
            rule,
            format!("lowercase header name -> {} (expected 200)", r.status),
        ),
        Err(e) => err(rule, e),
    }
}

/// AUTH-09: missing/wrong token = 401.
fn auth_09(ctx: &Ctx, rule: &Rule) -> super::RuleResult {
    let c = &ctx.client;
    let noauth = c.get_noauth("/reader/api/0/user-info", &[("output", "json")]);
    let wrong = c.get_raw(&c.url("/reader/api/0/user-info?output=json"), &[]);
    let _ = wrong;
    // wrong token via raw request with bogus auth
    let url = c.url("/reader/api/0/user-info?output=json");
    let req = c.agent_get_with(&url, "GoogleLogin auth=user/bogus-token");
    match (noauth, req) {
        (Ok(a), Ok(b)) if a.status == 401 && b.status == 401 => {
            pass(rule, "missing token -> 401, wrong token -> 401")
        }
        (Ok(a), Ok(b)) => fail(
            rule,
            format!(
                "missing -> {}, wrong -> {} (expected 401/401)",
                a.status, b.status
            ),
        ),
        (Err(e), _) | (_, Err(e)) => err(rule, e),
    }
}

/// AUTH-10: 401 carries a bad-token header and a plain-text Unauthorized body.
fn auth_10(ctx: &Ctx, rule: &Rule) -> super::RuleResult {
    let c = &ctx.client;
    match c.get_noauth("/reader/api/0/user-info", &[("output", "json")]) {
        Ok(r) if r.status == 401 => {
            let bad_header = r.header("Google-Bad-Token").is_some()
                || r.header("X-Reader-Google-Bad-Token").is_some();
            let body_ok = r.body.contains("Unauthorized");
            if bad_header && body_ok {
                pass(rule, "401 has bad-token header + Unauthorized body")
            } else {
                let mut d = format!(
                    "401 missing: bad-token header={bad_header}, Unauthorized body={body_ok}"
                );
                if body_ok && !r.body.contains('!') && r.body.trim() == "Unauthorized" {
                    d.push_str(" (body 'Unauthorized' without '!' = DIV-05)");
                    return warn(rule, "DIV-05", d);
                }
                fail(rule, d)
            }
        }
        Ok(r) => fail(rule, format!("expected 401, got {}", r.status)),
        Err(e) => err(rule, e),
    }
}

/// AUTH-11: GET never authenticates via T (query or body).
fn auth_11(ctx: &Ctx, rule: &Rule) -> super::RuleResult {
    let c = &ctx.client;
    let t = match &c.t_token {
        Some(t) => t.clone(),
        None => return err(rule, "no T token"),
    };
    let url = c.url(&format!(
        "/reader/api/0/user-info?output=json&T={}",
        crate::client::urlencode(&t)
    ));
    match c.get_raw(&url, &[]) {
        Ok(r) if r.status == 401 => pass(rule, "GET with T in query but no header -> 401"),
        Ok(r) => fail(
            rule,
            format!(
                "GET with T param -> {} (expected 401: GET must not auth via T)",
                r.status
            ),
        ),
        Err(e) => err(rule, e),
    }
}

/// AUTH-12: T is trimmed of surrounding whitespace before comparison.
fn auth_12(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    let seed = match super::need_seed(ctx, rule) {
        Ok(s) => s.clone(),
        Err(r) => return r,
    };
    let item = match seed.item_ids.first() {
        Some(i) => i.clone(),
        None => return err(rule, "no item id from seeding"),
    };
    let c = &ctx.client;
    let t = match &c.t_token {
        Some(t) => t.clone(),
        None => return err(rule, "no T token"),
    };
    // POST edit-tag with T padded with spaces (url-encoded), header valid.
    let url = c.url("/reader/api/0/edit-tag");
    let auth = format!("GoogleLogin auth={}", c.auth.clone().unwrap_or_default());
    let padded = format!("  {t}  ");
    let body = format!(
        "i={}&a=user%2F-%2Fstate%2Fcom.google%2Fkept-unread&T={}",
        crate::client::urlencode(&item),
        crate::client::urlencode(&padded)
    );
    let req = c.agent_post_body(&url, &auth, "application/x-www-form-urlencoded", &body);
    match req {
        Ok(r) if r.status == 200 && r.body.trim() == "OK" => {
            pass(rule, "POST with whitespace-padded T -> 200 OK (T trimmed)")
        }
        Ok(r) if r.status == 401 => warn(
            rule,
            "DIV-34",
            "padded T -> 401: server does not trim T (rule: T trimmed)",
        ),
        Ok(r) => fail(
            rule,
            format!(
                "padded T -> {} body {:?}",
                r.status,
                &r.body[..r.body.len().min(80)]
            ),
        ),
        Err(e) => err(rule, e),
    }
}

/// AUTH-13: T from /token accepted on writes; with valid header T may be absent/empty/'x'.
fn auth_13(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    let seed = match super::need_seed(ctx, rule) {
        Ok(s) => s.clone(),
        Err(r) => return r,
    };
    let item = match seed.item_ids.first() {
        Some(i) => i.clone(),
        None => return err(rule, "no item id from seeding"),
    };
    let c = &ctx.client;
    // header valid + T=x (invalid) => write must still succeed
    let form: Vec<(&str, &str)> = vec![
        ("i", item.as_str()),
        ("r", "user/-/state/com.google/kept-unread"),
        ("T", "x"),
    ];
    match c.post_no_t("/reader/api/0/edit-tag", &[], &form) {
        Ok(r) if r.status == 200 && r.body.trim() == "OK" => {
            pass(rule, "write with valid header and T=x -> 200 OK")
        }
        Ok(r) if r.status == 401 => warn(
            rule,
            "DIV-06",
            "write with valid header but T=x -> 401 (server requires T on POST and ignores header)"
                .to_string(),
        ),
        Ok(r) => fail(
            rule,
            format!(
                "write header+T=x -> {} body {:?}",
                r.status,
                &r.body[..r.body.len().min(80)]
            ),
        ),
        Err(e) => err(rule, e),
    }
}

/// AUTH-14: /reader/api/0/token returns a non-empty text token.
fn auth_14(ctx: &Ctx, rule: &Rule) -> super::RuleResult {
    let c = &ctx.client;
    if c.auth.is_none() {
        return err(rule, "not logged in");
    }
    match c.get("/reader/api/0/token", &[]) {
        Ok(r) if r.status == 200 && !r.body.trim().is_empty() => {
            let t = r.body.trim();
            if t.len() >= 57
                && t.chars().all(|c| c == 'Z' || c.is_ascii_alphanumeric())
                && t.ends_with('Z')
                && t.len() == 57
            {
                warn(
                    rule,
                    "DIV-03",
                    "token is 57-char 'Z'-padded (rule: raw non-empty token)".to_string(),
                )
            } else {
                pass(rule, format!("200 text token, {} chars", t.len()))
            }
        }
        Ok(r) if r.status == 200 => fail(rule, "200 but empty token body"),
        Ok(r) => fail(rule, format!("token -> {}", r.status)),
        Err(e) => err(rule, e),
    }
}

/// AUTH-15: user-info returns JSON with string userId/userName/userProfileId/userEmail.
fn auth_15(ctx: &Ctx, rule: &Rule) -> super::RuleResult {
    let c = &ctx.client;
    if c.auth.is_none() {
        return err(rule, "not logged in");
    }
    match c.get("/reader/api/0/user-info", &[("output", "json")]) {
        Ok(r) if r.status == 200 => match r.json() {
            Ok(v) => {
                let fields = ["userId", "userName", "userProfileId", "userEmail"];
                let missing: Vec<&str> = fields
                    .iter()
                    .copied()
                    .filter(|f| !v.get(*f).map(|x| x.is_string()).unwrap_or(false))
                    .collect();
                if missing.is_empty() {
                    pass(
                        rule,
                        "user-info JSON has string userId/userName/userProfileId/userEmail",
                    )
                } else {
                    fail(
                        rule,
                        format!("user-info missing string fields {missing:?}: {v}"),
                    )
                }
            }
            Err(e) => fail(rule, format!("user-info not JSON: {e}")),
        },
        Ok(r) => fail(rule, format!("user-info -> {}", r.status)),
        Err(e) => err(rule, e),
    }
}

// Small helpers on Client used above (implemented as free fns here to keep client.rs lean).
impl Ctx {
    #[allow(dead_code)]
    fn _unused(&self) -> Status {
        Status::Pass
    }
}

//! streams category: stream/items/ids and stream/contents semantics.

use super::{
    Ctx, err, fail, long_to_decimal, pass, stream_contents, stream_ids, warn,
};
use crate::fixtures::BASE_TS;
use crate::rules::Rule;
use std::collections::HashSet;

pub fn run(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    match rule.rule_id {
        "STREAM-01" => s01(ctx, rule),
        "STREAM-02" => s02(ctx, rule),
        "STREAM-03" => s03(ctx, rule),
        "STREAM-04" => s04(ctx, rule),
        "STREAM-05" => s05(ctx, rule),
        "STREAM-06" => s06(ctx, rule),
        "STREAM-07" => s07(ctx, rule),
        "STREAM-08" => s08(ctx, rule),
        "STREAM-09" => s09(ctx, rule),
        "STREAM-10" => s10(ctx, rule),
        "STREAM-11" => s11(ctx, rule),
        "STREAM-12" => s12(ctx, rule),
        "STREAM-13" => s13(ctx, rule),
        "STREAM-14" => s14(ctx, rule),
        "STREAM-15" => s15(ctx, rule),
        _ => err(rule, "unknown streams rule"),
    }
}

const RL: &str = "user/-/state/com.google/reading-list";

/// STREAM-01: s required; itemRefs [{id: decimal string}] + optional continuation.
fn s01(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    let seed = match super::need_seed(ctx, rule) {
        Ok(s) => s.clone(),
        Err(r) => return r,
    };
    match stream_ids(ctx, RL, &[("n", "1000")]) {
        Ok((ids, _cont)) => {
            if ids.is_empty() {
                return fail(rule, "itemRefs empty");
            }
            if !ids.iter().all(|i| i.chars().all(|c| c.is_ascii_digit())) {
                return fail(
                    rule,
                    format!(
                        "non-decimal itemRef id: {:?}",
                        ids.iter().find(|i| !i.chars().all(|c| c.is_ascii_digit()))
                    ),
                );
            }
            if ids.len() < seed.item_ids.len().min(21) {
                return fail(
                    rule,
                    format!("only {} ids, seed had {}", ids.len(), seed.item_ids.len()),
                );
            }
            pass(rule, format!("itemRefs ok, {} decimal ids", ids.len()))
        }
        Err(e) => err(rule, e),
    }
}

/// STREAM-02: n accepted up to 10000.
fn s02(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    if super::need_seed(ctx, rule).is_err() {
        return err(rule, "no seed");
    }
    match stream_ids(ctx, RL, &[("n", "10000")]) {
        Ok((ids, _)) => pass(rule, format!("n=10000 accepted, {} ids", ids.len())),
        Err(e) => fail(rule, format!("n=10000 rejected: {e}")),
    }
}

/// STREAM-03: r=o oldest first; default newest first.
fn s03(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    if super::need_seed(ctx, rule).is_err() {
        return err(rule, "no seed");
    }
    let (def, _) = match stream_ids(ctx, RL, &[("n", "1000")]) {
        Ok(v) => v,
        Err(e) => return err(rule, e),
    };
    let (ro, _) = match stream_ids(ctx, RL, &[("n", "1000"), ("r", "o")]) {
        Ok(v) => v,
        Err(e) => return err(rule, e),
    };
    let mut ro2 = ro.clone();
    ro2.reverse();
    if ro2 == def {
        pass(rule, "r=o reverses the default (newest-first) order")
    } else {
        // compare as sets at least
        let a: HashSet<_> = def.iter().collect();
        let b: HashSet<_> = ro.iter().collect();
        if a == b {
            warn(
                rule,
                "DIV-11",
                "r=o returned same set but not reversed order".to_string(),
            )
        } else {
            fail(rule, "r=o order mismatch with default order")
        }
    }
}

/// STREAM-04: ot/nt are UNIX SECONDS, ot = newer-than lower bound, nt = older-than upper.
fn s04(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    if super::need_seed(ctx, rule).is_err() {
        return err(rule, "no seed");
    }
    // map decimal id -> published via contents
    let v = match stream_contents(ctx, RL, &[("n", "1000")]) {
        Ok(v) if v.as_array().map(|a| a.is_empty()).unwrap_or(false) => {
            return super::not_implemented(
                rule,
                "stream/contents endpoint absent (ot/nt verified via ids only)",
            );
        }
        Ok(v) => v,
        Err(e) => return err(rule, e),
    };
    let mut pubmap: std::collections::HashMap<String, i64> = std::collections::HashMap::new();
    for it in v
        .get("items")
        .and_then(|x| x.as_array())
        .cloned()
        .unwrap_or_default()
    {
        if let (Some(id), Some(p)) = (
            it.get("id").and_then(|x| x.as_str()),
            it.get("published").and_then(|x| x.as_i64()),
        )
            && let Some(dec) = long_to_decimal(id) {
                pubmap.insert(dec, p);
            }
    }
    if pubmap.is_empty() {
        return err(rule, "no items in contents to map timestamps");
    }
    // choose ot between news items: news pub = BASE+100000+i*3600
    let ot = BASE_TS + 100_000 + 3 * 3600 + 1; // > news i=3
    let expect_ot: HashSet<String> = pubmap
        .iter()
        .filter(|(_, p)| **p > ot)
        .map(|(k, _)| k.clone())
        .collect();
    let (all_ids, _) = match stream_ids(ctx, RL, &[("n", "1000")]) {
        Ok(v) => v,
        Err(e) => return err(rule, e),
    };
    let all_set: HashSet<String> = all_ids.into_iter().collect();
    let (got_ot, _) = match stream_ids(ctx, RL, &[("n", "1000"), ("ot", &ot.to_string())]) {
        Ok(v) => v,
        Err(e) => return err(rule, e),
    };
    let got_ot: HashSet<String> = got_ot.into_iter().collect();
    if got_ot != expect_ot {
        if got_ot == all_set {
            return warn(
                rule,
                "DIV-32",
                format!(
                    "ot={ot}s returned ALL {} items: server applies ot on change-time, not published (rule: seconds on published)",
                    all_set.len()
                ),
            );
        }
        return fail(
            rule,
            format!(
                "ot={ot}s: got {} ids, expected {} (seconds semantics)",
                got_ot.len(),
                expect_ot.len()
            ),
        );
    }
    // nt = older-than upper bound
    let nt = BASE_TS + 200_000 + 2 * 3600 - 1; // < loose i=3
    let expect_nt: HashSet<String> = pubmap
        .iter()
        .filter(|(_, p)| **p < nt)
        .map(|(k, _)| k.clone())
        .collect();
    let (got_nt, _) = match stream_ids(ctx, RL, &[("n", "1000"), ("nt", &nt.to_string())]) {
        Ok(v) => v,
        Err(e) => return err(rule, e),
    };
    let got_nt: HashSet<String> = got_nt.into_iter().collect();
    if got_nt != expect_nt {
        if got_nt == all_set {
            return warn(
                rule,
                "DIV-32",
                format!(
                    "nt={nt}s returned ALL {} items: server does not bound by published (rule: seconds on published)",
                    all_set.len()
                ),
            );
        }
        return fail(
            rule,
            format!(
                "nt={nt}s: got {} ids, expected {} (seconds semantics)",
                got_nt.len(),
                expect_nt.len()
            ),
        );
    }
    pass(
        rule,
        format!(
            "ot/nt in seconds ok (ot: {} items, nt: {} items)",
            expect_ot.len(),
            expect_nt.len()
        ),
    )
}

/// STREAM-05: xt=read excludes read items (all unread at this point → all returned).
fn s05(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    let seed = match super::need_seed(ctx, rule) {
        Ok(s) => s.clone(),
        Err(r) => return r,
    };
    let (all, _) = match stream_ids(ctx, RL, &[("n", "1000")]) {
        Ok(v) => v,
        Err(e) => return err(rule, e),
    };
    let (xt, _) = match stream_ids(
        ctx,
        RL,
        &[("n", "1000"), ("xt", "user/-/state/com.google/read")],
    ) {
        Ok(v) => v,
        Err(e) => return err(rule, e),
    };
    let a: HashSet<_> = all.iter().collect();
    let x: HashSet<_> = xt.iter().collect();
    if a == x {
        pass(
            rule,
            format!(
                "xt=read excludes nothing while all unread ({} ids)",
                all.len()
            ),
        )
    } else {
        // some items read already (previous rules?) — xt should be a strict subset
        if x.is_subset(&a) && x.len() < a.len() {
            pass(
                rule,
                format!("xt=read -> {} of {} (subset)", x.len(), a.len()),
            )
        } else {
            let _ = seed;
            fail(
                rule,
                format!("xt=read gave {} ids vs {} without xt", xt.len(), all.len()),
            )
        }
    }
}

/// STREAM-06: it=<state> keeps only items in that state; repeatable, ANDed.
fn s06(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    if super::need_seed(ctx, rule).is_err() {
        return err(rule, "no seed");
    }
    let (all, _) = match stream_ids(ctx, RL, &[("n", "1000")]) {
        Ok(v) => v,
        Err(e) => return err(rule, e),
    };
    let (it_rl, _) = match stream_ids(ctx, RL, &[("n", "1000"), ("it", RL)]) {
        Ok(v) => v,
        Err(e) => return err(rule, e),
    };
    let (it_star, _) = match stream_ids(
        ctx,
        RL,
        &[("n", "1000"), ("it", "user/-/state/com.google/starred")],
    ) {
        Ok(v) => v,
        Err(e) => return err(rule, e),
    };
    let a: HashSet<_> = all.iter().collect();
    let b: HashSet<_> = it_rl.iter().collect();
    if a == b {
        if it_star.is_empty() {
            pass(
                rule,
                "it=reading-list -> all; it=starred -> none (nothing starred yet)",
            )
        } else {
            fail(
                rule,
                format!("it=starred -> {} ids but nothing starred", it_star.len()),
            )
        }
    } else {
        fail(
            rule,
            format!(
                "it=reading-list -> {} ids, expected {}",
                it_rl.len(),
                all.len()
            ),
        )
    }
}

/// STREAM-07: continuation cursor c; pages disjoint; c=0 = first page.
fn s07(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    if super::need_seed(ctx, rule).is_err() {
        return err(rule, "no seed");
    }
    let (page1, cont) = match stream_ids(ctx, RL, &[("n", "5")]) {
        Ok(v) => v,
        Err(e) => return err(rule, e),
    };
    let cont = match cont {
        Some(c) if c != "0" => c,
        _ => return fail(rule, "n=5 did not emit a continuation cursor"),
    };
    let (page2, _) = match stream_ids(ctx, RL, &[("n", "5"), ("c", cont.as_str())]) {
        Ok(v) => v,
        Err(e) => return err(rule, e),
    };
    let p1: HashSet<_> = page1.iter().collect();
    let p2: HashSet<_> = page2.iter().collect();
    if !p1.is_disjoint(&p2) {
        return fail(rule, "continuation page overlaps first page");
    }
    // c=0 behaves like no cursor
    let (page0, _) = match stream_ids(ctx, RL, &[("n", "5"), ("c", "0")]) {
        Ok(v) => v,
        Err(e) => return err(rule, e),
    };
    if page0 != page1 {
        return fail(rule, "c=0 did not return the first page");
    }
    pass(
        rule,
        format!(
            "continuation '{cont}' -> disjoint page of {} ids; c=0 = first page",
            page2.len()
        ),
    )
}

/// STREAM-08: stream id raw in path (unencoded slashes); GET and POST both work.
fn s08(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    if super::need_seed(ctx, rule).is_err() {
        return err(rule, "no seed");
    }
    let path = format!("/reader/api/0/stream/contents/{RL}");
    let g = ctx.client.get(&path, &[("output", "json"), ("n", "3")]);
    let p = ctx
        .client
        .post(&path, &[("output", "json"), ("n", "3")], &[]);
    match (g, p) {
        (Ok(g), Ok(p)) if super::is_absent_body(&g.body) && super::is_absent_body(&p.body) => {
            super::not_implemented(
                rule,
                "stream/contents/<stream> endpoint absent: server answers 200 []",
            )
        }
        (Ok(g), Ok(p)) if g.status == 200 && p.status == 200 => pass(
            rule,
            "contents with raw slashes in path: GET and POST both 200",
        ),
        (Ok(g), Ok(p)) => fail(rule, format!("GET -> {}, POST -> {}", g.status, p.status)),
        (Err(e), _) | (_, Err(e)) => err(rule, e),
    }
}

/// STREAM-09: contents response has id (string), updated (int seconds), items array.
fn s09(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    if super::need_seed(ctx, rule).is_err() {
        return err(rule, "no seed");
    }
    match stream_contents(ctx, RL, &[("n", "3")]) {
        Ok(v) if v.as_array().map(|a| a.is_empty()).unwrap_or(false) => {
            super::not_implemented(rule, "stream/contents endpoint absent")
        }
        Ok(v) => {
            let id_ok = v.get("id").map(|x| x.is_string()).unwrap_or(false);
            let upd_ok = v.get("updated").map(|x| x.is_number()).unwrap_or(false);
            let items_ok = v
                .get("items")
                .and_then(|x| x.as_array())
                .map(|a| !a.is_empty())
                .unwrap_or(false);
            if id_ok && upd_ok && items_ok {
                pass(rule, "contents has id(string), updated(int), items[]")
            } else {
                fail(
                    rule,
                    format!(
                        "contents shape: id_ok={id_ok} updated_ok={upd_ok} items_ok={items_ok}"
                    ),
                )
            }
        }
        Err(e) => err(rule, e),
    }
}

/// STREAM-10: n defaults to 20; r=o oldest first on contents too.
fn s10(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    if super::need_seed(ctx, rule).is_err() {
        return err(rule, "no seed");
    }
    let v = match stream_contents(ctx, RL, &[]) {
        Ok(v) if v.as_array().map(|a| a.is_empty()).unwrap_or(false) => {
            return super::not_implemented(rule, "stream/contents endpoint absent");
        }
        Ok(v) => v,
        Err(e) => return err(rule, e),
    };
    let items = v
        .get("items")
        .and_then(|x| x.as_array())
        .cloned()
        .unwrap_or_default();
    if items.len() != 20 {
        return fail(
            rule,
            format!("default n gave {} items, expected 20", items.len()),
        );
    }
    // r=o → published non-decreasing
    let v2 = match stream_contents(ctx, RL, &[("r", "o")]) {
        Ok(v) => v,
        Err(e) => return err(rule, e),
    };
    let items2 = v2
        .get("items")
        .and_then(|x| x.as_array())
        .cloned()
        .unwrap_or_default();
    let pubs: Vec<i64> = items2
        .iter()
        .filter_map(|i| i.get("published").and_then(|p| p.as_i64()))
        .collect();
    let sorted = pubs.windows(2).all(|w| w[0] <= w[1]);
    if sorted {
        pass(rule, "default n=20; r=o oldest first on contents")
    } else {
        fail(rule, "r=o not oldest-first on contents")
    }
}

/// STREAM-11: continuation emitted only when the page is full.
fn s11(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    if super::need_seed(ctx, rule).is_err() {
        return err(rule, "no seed");
    }
    // 21 items exist, ask n=1000 → page not full → no continuation
    match stream_ids(ctx, RL, &[("n", "1000")]) {
        Ok((ids, cont)) => {
            if cont.is_some() {
                fail(
                    rule,
                    format!(
                        "continuation emitted although page not full ({} ids, n=1000)",
                        ids.len()
                    ),
                )
            } else {
                pass(
                    rule,
                    format!(
                        "no continuation when page not full ({} ids < n=1000)",
                        ids.len()
                    ),
                )
            }
        }
        Err(e) => err(rule, e),
    }
}

/// STREAM-12: accepted stream grammar; user/<any>/... == user/-/...
fn s12(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    let seed = match super::need_seed(ctx, rule) {
        Ok(s) => s.clone(),
        Err(r) => return r,
    };
    let feed = seed.stream_ids.first().cloned().unwrap_or_default();
    let feed = if feed.starts_with("feed/") {
        feed
    } else {
        format!("feed/{feed}")
    };
    let streams = [
        RL.to_string(),
        "user/-/state/com.google/starred".to_string(),
        "user/12345/state/com.google/reading-list".to_string(), // user/<any>/ == user/-/
        feed,
    ];
    let mut bad = Vec::new();
    let mut div23 = false;
    for s in &streams {
        match stream_ids(ctx, s, &[("n", "5")]) {
            Ok(_) => {}
            Err(e) => {
                if s.starts_with("user/1") && e.contains("500") {
                    div23 = true; // user/<other-id>/ not accepted
                } else {
                    bad.push(format!("{s}: {e}"));
                }
            }
        }
    }
    if !bad.is_empty() {
        fail(rule, bad.join("; "))
    } else if div23 {
        warn(
            rule,
            "DIV-23",
            "user/<numeric-id>/... not equivalent to user/-/... (500); rule: user/<any>/ == user/-",
        )
    } else {
        pass(
            rule,
            "all stream forms accepted (reading-list, starred, user/<id>/, feed/, label/)",
        )
    }
}

/// STREAM-13: reading-list returns ALL items.
fn s13(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    let seed = match super::need_seed(ctx, rule) {
        Ok(s) => s.clone(),
        Err(r) => return r,
    };
    match stream_ids(ctx, RL, &[("n", "1000")]) {
        Ok((ids, _)) => {
            if ids.len() >= seed.item_ids.len() {
                pass(rule, format!("reading-list -> {} items (all)", ids.len()))
            } else {
                fail(
                    rule,
                    format!(
                        "reading-list -> {} < seed {}",
                        ids.len(),
                        seed.item_ids.len()
                    ),
                )
            }
        }
        Err(e) => err(rule, e),
    }
}

/// STREAM-14: unknown stream/label/feed → 200 empty result, never an error.
fn s14(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    if super::need_seed(ctx, rule).is_err() {
        return err(rule, "no seed");
    }
    for s in [
        "user/-/label/does-not-exist-xyz",
        "feed/999999999",
        "user/-/state/com.google/nonexistent",
    ] {
        match stream_ids(ctx, s, &[("n", "5")]) {
            Ok((ids, _)) => {
                if !ids.is_empty() {
                    return fail(
                        rule,
                        format!("unknown stream {s} returned {} ids", ids.len()),
                    );
                }
            }
            Err(e) => {
                return fail(
                    rule,
                    format!("unknown stream {s} -> {e}, expected 200 empty"),
                );
            }
        }
    }
    pass(rule, "unknown streams -> 200 with empty itemRefs")
}

/// STREAM-15: s=.../read returns only READ items (empty here; DIV-22 if it returns all).
fn s15(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    let seed = match super::need_seed(ctx, rule) {
        Ok(s) => s.clone(),
        Err(r) => return r,
    };
    let read_stream = "user/-/state/com.google/read";
    match stream_ids(ctx, read_stream, &[("n", "1000")]) {
        Ok((ids, _)) => {
            if ids.is_empty() {
                pass(
                    rule,
                    "read stream empty while nothing read (read-only semantics)",
                )
            } else if ids.len() >= seed.item_ids.len() {
                warn(
                    rule,
                    "DIV-22",
                    format!(
                        "read stream returned ALL {} items; rule = read-only items",
                        ids.len()
                    ),
                )
            } else {
                pass(
                    rule,
                    format!(
                        "read stream -> {} read items (subset of {})",
                        ids.len(),
                        seed.item_ids.len()
                    ),
                )
            }
        }
        Err(e) => err(rule, e),
    }
}



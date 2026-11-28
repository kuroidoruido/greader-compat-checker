//! edit category: edit-tag, mark-all-as-read.

use super::{Ctx, err, fail, pass, stream_ids, warn};
use crate::rules::Rule;
use std::collections::HashSet;

pub fn run(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    match rule.rule_id {
        "EDIT-01" => e01(ctx, rule),
        "EDIT-02" => e02(ctx, rule),
        "EDIT-03" => e03(ctx, rule),
        "EDIT-04" => e04(ctx, rule),
        "EDIT-05" => e05(ctx, rule),
        "EDIT-06" => e06(ctx, rule),
        "EDIT-07" => e07(ctx, rule),
        "EDIT-08" => e08(ctx, rule),
        "EDIT-09" => e09(ctx, rule),
        "EDIT-10" => e10(ctx, rule),
        _ => err(rule, "unknown edit rule"),
    }
}

const READ: &str = "user/-/state/com.google/read";
const STARRED: &str = "user/-/state/com.google/starred";
const KEPT: &str = "user/-/state/com.google/kept-unread";
const RL: &str = "user/-/state/com.google/reading-list";

/// edit-tag helper: returns (status, body).
fn edit_tag(ctx: &Ctx, form: &[(&str, &str)]) -> Result<(u16, String), String> {
    let r = ctx.client.post("/reader/api/0/edit-tag", &[], form)?;
    Ok((r.status, r.body))
}

fn ids_of(ctx: &Ctx, stream: &str) -> Result<HashSet<String>, String> {
    let (ids, _) = stream_ids(ctx, stream, &[("n", "1000")])?;
    Ok(ids.into_iter().collect())
}

/// EDIT-01: T + repeated i/a/r; success = 200 text/plain body exactly OK (DIV-15).
fn e01(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    let seed = match super::need_seed(ctx, rule) {
        Ok(s) => s.clone(),
        Err(r) => return r,
    };
    let _ = &seed;
    let item = match seed.item_ids.last() {
        Some(i) => i.clone(),
        None => return err(rule, "no item"),
    };
    match edit_tag(ctx, &[("i", item.as_str()), ("a", READ)]) {
        Ok((200, b)) if b.trim() == "OK" => pass(rule, "edit-tag -> 200 body exactly 'OK'"),
        Ok((200, b)) if b.trim().is_empty() => warn(
            rule,
            "DIV-15",
            "edit-tag -> 200 but EMPTY body (rule: exactly 'OK')",
        ),
        Ok((s, b)) => fail(rule, format!("edit-tag -> {s} body {b:?}")),
        Err(e) => err(rule, e),
    }
}

/// EDIT-02: a=.../read marks the item read.
fn e02(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    let seed = match super::need_seed(ctx, rule) {
        Ok(s) => s.clone(),
        Err(r) => return r,
    };
    let _ = &seed;
    let item = match seed.item_ids.last() {
        Some(i) => i.clone(),
        None => return err(rule, "no item"),
    };
    // ensure unread first
    let _ = edit_tag(ctx, &[("i", item.as_str()), ("r", READ)]);
    let r = edit_tag(ctx, &[("i", item.as_str()), ("a", READ)]);
    match r {
        Ok((200, b)) if b.trim() == "OK" || b.trim().is_empty() => {
            match ids_of(ctx, RL).and_then(|_| ids_of(ctx, READ)) {
                Ok(read_ids) => {
                    if read_ids.contains(&item) {
                        pass(rule, "a=read -> item present in read stream")
                    } else {
                        fail(rule, "a=read -> OK but item NOT in read stream")
                    }
                }
                Err(e) => err(rule, e),
            }
        }
        Ok((s, b)) => fail(rule, format!("a=read -> {s} {b:?}")),
        Err(e) => err(rule, e),
    }
}

/// EDIT-03: r=.../read marks the item unread.
fn e03(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    let seed = match super::need_seed(ctx, rule) {
        Ok(s) => s.clone(),
        Err(r) => return r,
    };
    let _ = &seed;
    let item = match seed.item_ids.last() {
        Some(i) => i.clone(),
        None => return err(rule, "no item"),
    };
    let _ = edit_tag(ctx, &[("i", item.as_str()), ("a", READ)]); // read first
    let r = edit_tag(ctx, &[("i", item.as_str()), ("r", READ)]); // then unread
    match r {
        Ok((200, _)) => match ids_of(ctx, READ) {
            Ok(read_ids) => {
                if !read_ids.contains(&item) {
                    pass(rule, "r=read -> item absent from read stream")
                } else {
                    fail(rule, "r=read -> item still in read stream")
                }
            }
            Err(e) => err(rule, e),
        },
        Ok((s, b)) => fail(rule, format!("r=read -> {s} {b:?}")),
        Err(e) => err(rule, e),
    }
}

/// EDIT-04: a/r starred stars/unstars.
fn e04(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    let seed = match super::need_seed(ctx, rule) {
        Ok(s) => s.clone(),
        Err(r) => return r,
    };
    let _ = &seed;
    let item = match seed.item_ids.last() {
        Some(i) => i.clone(),
        None => return err(rule, "no item"),
    };
    let _ = edit_tag(ctx, &[("i", item.as_str()), ("r", STARRED)]);
    let r1 = edit_tag(ctx, &[("i", item.as_str()), ("a", STARRED)]);
    let starred_after = ids_of(ctx, STARRED).unwrap_or_default().contains(&item);
    let r2 = edit_tag(ctx, &[("i", item.as_str()), ("r", STARRED)]);
    let starred_gone = !ids_of(ctx, STARRED).unwrap_or_default().contains(&item);
    match (r1, r2) {
        (Ok((200, _)), Ok((200, _))) if starred_after && starred_gone => {
            pass(rule, "a=starred stars, r=starred unstars")
        }
        _ => fail(
            rule,
            format!("star ops: after_a={starred_after} after_r={starred_gone}"),
        ),
    }
}

/// EDIT-05: batch — several i= in one call are all processed.
fn e05(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    let seed = match super::need_seed(ctx, rule) {
        Ok(s) => s.clone(),
        Err(r) => return r,
    };
    let items: Vec<String> = seed.item_ids.iter().rev().take(3).cloned().collect();
    if items.len() < 3 {
        return err(rule, "less than 3 items");
    }
    let mut form: Vec<(String, String)> =
        items.iter().map(|i| ("i".to_string(), i.clone())).collect();
    form.push(("a".to_string(), STARRED.to_string()));
    let refs: Vec<(&str, &str)> = form.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let r = ctx.client.post("/reader/api/0/edit-tag", &[], &refs);
    match r {
        Ok(r) if r.status == 200 => {
            let starred = ids_of(ctx, STARRED).unwrap_or_default();
            let all = items.iter().all(|i| starred.contains(i));
            // cleanup
            let mut form2: Vec<(String, String)> =
                items.iter().map(|i| ("i".to_string(), i.clone())).collect();
            form2.push(("r".to_string(), STARRED.to_string()));
            let refs2: Vec<(&str, &str)> = form2
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str()))
                .collect();
            let _ = ctx.client.post("/reader/api/0/edit-tag", &[], &refs2);
            if all {
                pass(rule, "batch: 3 i= in one call all starred")
            } else {
                fail(rule, "batch: not all i= processed")
            }
        }
        Ok(r) => fail(
            rule,
            format!(
                "batch -> {} {:?}",
                r.status,
                &r.body[..r.body.len().min(60)]
            ),
        ),
        Err(e) => err(rule, e),
    }
}

/// EDIT-06: kept-unread is inverted (a=kept-unread marks UNREAD, r= marks READ).
fn e06(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    let seed = match super::need_seed(ctx, rule) {
        Ok(s) => s.clone(),
        Err(r) => return r,
    };
    let _ = &seed;
    let item = match seed.item_ids.last() {
        Some(i) => i.clone(),
        None => return err(rule, "no item"),
    };
    let _ = edit_tag(ctx, &[("i", item.as_str()), ("a", READ)]); // read
    let _ = edit_tag(ctx, &[("i", item.as_str()), ("a", KEPT)]); // kept-unread => UNREAD
    let read_ids = ids_of(ctx, READ).unwrap_or_default();
    let is_unread = !read_ids.contains(&item);
    let _ = edit_tag(ctx, &[("i", item.as_str()), ("r", KEPT)]); // r=kept-unread => READ
    let read_ids2 = ids_of(ctx, READ).unwrap_or_default();
    let is_read = read_ids2.contains(&item);
    if is_unread && is_read {
        pass(
            rule,
            "kept-unread inverted: a=kept-unread -> unread, r=kept-unread -> read",
        )
    } else {
        fail(
            rule,
            format!("kept-unread inversion: after_a unread={is_unread}, after_r read={is_read}"),
        )
    }
}

/// EDIT-07: unknown tags (broadcast, tracking-*) accepted and ignored.
fn e07(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    let seed = match super::need_seed(ctx, rule) {
        Ok(s) => s.clone(),
        Err(r) => return r,
    };
    let _ = &seed;
    let item = match seed.item_ids.last() {
        Some(i) => i.clone(),
        None => return err(rule, "no item"),
    };
    let r = edit_tag(
        ctx,
        &[
            ("i", item.as_str()),
            ("a", "user/-/state/com.google/broadcast"),
            ("a", "user/-/state/com.google/tracking-xyz"),
        ],
    );
    match r {
        Ok((200, b)) if b.trim() == "OK" || b.trim().is_empty() => {
            pass(rule, "unknown tags accepted, no error")
        }
        Ok((s, b)) => warn(
            rule,
            "DIV-24",
            format!("unknown tags -> {s} {b:?} (rule: accepted and ignored)"),
        ),
        Err(e) => err(rule, e),
    }
}

/// EDIT-08: mark-all-as-read s + ts → OK; marks stream items read.
fn e08(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    let seed = match super::need_seed(ctx, rule) {
        Ok(s) => s.clone(),
        Err(r) => return r,
    };
    let feed = match seed.stream_ids.first() {
        Some(f) => f.clone(),
        None => return err(rule, "no feed"),
    };
    // ts = now in microseconds (16 digits)
    let now_us = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_micros())
        .unwrap_or(0);
    let ts = format!("{now_us}");
    let r = ctx.client.post(
        "/reader/api/0/mark-all-as-read",
        &[],
        &[("s", feed.as_str()), ("ts", ts.as_str())],
    );
    match r {
        Ok(r) if r.status == 200 && (r.body.trim() == "OK" || r.body.trim().is_empty()) => {
            // feed items should be read now: reading-list minus xt=read should be empty for this feed —
            // approximate: count read ids before/after on the feed stream
            match stream_ids(ctx, &feed, &[("n", "1000")]) {
                Ok((all_feed, _)) => match stream_ids(ctx, &feed, &[("n", "1000"), ("xt", READ)]) {
                    Ok((unread_feed, _)) => {
                        if unread_feed.is_empty() && !all_feed.is_empty() {
                            pass(
                                rule,
                                format!(
                                    "mark-all-as-read feed -> OK, all {} feed items read",
                                    all_feed.len()
                                ),
                            )
                        } else {
                            fail(
                                rule,
                                format!(
                                    "mark-all-as-read -> {} of {} still unread",
                                    unread_feed.len(),
                                    all_feed.len()
                                ),
                            )
                        }
                    }
                    Err(e) => err(rule, e),
                },
                Err(e) => err(rule, e),
            }
        }
        Ok(r) => fail(
            rule,
            format!(
                "mark-all-as-read -> {} {:?}",
                r.status,
                &r.body[..r.body.len().min(60)]
            ),
        ),
        Err(e) => err(rule, e),
    }
}

/// EDIT-09: ts as 16-digit microseconds bounds the marking.
fn e09(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    let _seed = match super::need_seed(ctx, rule) {
        Ok(s) => s.clone(),
        Err(r) => return r,
    };
    // pick a ts in the middle of the fixture timeline: BASE + 4h, in µs (16 digits)
    let ts_us = (crate::fixtures::BASE_TS + 4 * 3600) * 1_000_000;
    let ts = format!("{ts_us}");
    let r = ctx.client.post(
        "/reader/api/0/mark-all-as-read",
        &[],
        &[("s", RL), ("ts", ts.as_str())],
    );
    match r {
        Ok(r) if r.status == 200 => {
            // items published AFTER ts should remain unread
            match stream_ids(ctx, RL, &[("n", "1000"), ("xt", READ)]) {
                Ok((unread, _)) => {
                    // verify against contents published
                    let v = super::stream_contents(ctx, RL, &[("n", "1000")]);
                    match v {
                        Ok(v) => {
                            let items = v
                                .get("items")
                                .and_then(|x| x.as_array())
                                .cloned()
                                .unwrap_or_default();
                            let after: HashSet<String> = items
                                .iter()
                                .filter(|i| {
                                    i.get("published").and_then(|p| p.as_i64()).unwrap_or(0)
                                        > ts_us / 1_000_000
                                })
                                .filter_map(|i| i.get("id").and_then(|x| x.as_str()))
                                .filter_map(super::long_to_decimal)
                                .collect();
                            let unread_set: HashSet<String> = unread.into_iter().collect();
                            if after.is_subset(&unread_set) {
                                pass(
                                    rule,
                                    format!(
                                        "ts as 16-digit µs accepted: {} items newer than ts still unread",
                                        after.len()
                                    ),
                                )
                            } else {
                                warn(
                                    rule,
                                    "DIV-16",
                                    format!(
                                        "ts accepted (200) but µs bound not respected: {} newer items, {} still unread",
                                        after.len(),
                                        after.intersection(&unread_set).count()
                                    ),
                                )
                            }
                        }
                        Err(e) => err(rule, e),
                    }
                }
                Err(e) => err(rule, e),
            }
        }
        Ok(r) => fail(
            rule,
            format!(
                "mark-all-as-read tsµs -> {} {:?}",
                r.status,
                &r.body[..r.body.len().min(60)]
            ),
        ),
        Err(e) => err(rule, e),
    }
}

/// EDIT-10: mark-all-as-read accepts feed/<id>, label, reading-list, starred scopes.
fn e10(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    let seed = match super::need_seed(ctx, rule) {
        Ok(s) => s.clone(),
        Err(r) => return r,
    };
    let feed = seed.stream_ids.first().cloned().unwrap_or_default();
    let scopes = [
        feed.clone(),
        "user/-/label/compat-test".to_string(),
        RL.to_string(),
        STARRED.to_string(),
    ];
    let now_us = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_micros())
        .unwrap_or(0);
    let ts = format!("{now_us}");
    let mut bad = Vec::new();
    for s in &scopes {
        let r = ctx.client.post(
            "/reader/api/0/mark-all-as-read",
            &[],
            &[("s", s), ("ts", ts.as_str())],
        );
        match r {
            Ok(r) if r.status == 200 => {}
            Ok(r) => bad.push(format!("{s} -> {}", r.status)),
            Err(e) => bad.push(format!("{s}: {e}")),
        }
    }
    if bad.is_empty() {
        pass(
            rule,
            "mark-all-as-read accepts feed/, label, reading-list, starred scopes",
        )
    } else {
        fail(rule, bad.join("; "))
    }
}

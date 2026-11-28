//! items/ids category: item id forms and item object shape.

use super::{Ctx, decimal_to_long, err, fail, long_to_decimal, pass, stream_contents};
use crate::rules::Rule;

pub fn run(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    match rule.rule_id {
        "ITEMS-01" => i01(ctx, rule),
        "ITEMS-02" => i02(ctx, rule),
        "ITEMS-03" => i03(ctx, rule),
        "ITEMS-04" => i04(ctx, rule),
        _ => err(rule, "unknown items rule"),
    }
}

const RL: &str = "user/-/state/com.google/reading-list";

/// POST stream/items/contents with repeated i= (raw repeated keys).
fn post_contents(ctx: &Ctx, ids: &[String]) -> Result<serde_json::Value, String> {
    let form: Vec<(String, String)> = ids.iter().map(|i| ("i".to_string(), i.clone())).collect();
    let refs: Vec<(&str, &str)> = form.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let r = ctx.client.post(
        "/reader/api/0/stream/items/contents",
        &[("output", "json")],
        &refs,
    )?;
    if r.status != 200 {
        return Err(format!("items/contents POST -> {}", r.status));
    }
    r.json()
}

/// ITEMS-01: i repeated per item (NOT an array param).
fn i01(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    let seed = match super::need_seed(ctx, rule) {
        Ok(s) => s.clone(),
        Err(r) => return r,
    };
    let ids: Vec<String> = seed.item_ids.iter().take(3).cloned().collect();
    if ids.len() < 3 {
        return err(rule, "less than 3 seeded items");
    }
    match post_contents(ctx, &ids) {
        Ok(v) => {
            let n = v
                .get("items")
                .and_then(|x| x.as_array())
                .map(|a| a.len())
                .unwrap_or(0);
            if n == 3 {
                pass(rule, "POST items/contents with 3 repeated i= -> 3 items")
            } else {
                fail(
                    rule,
                    format!("3 repeated i= -> {n} items (server did not parse raw repeated keys)"),
                )
            }
        }
        Err(e) => err(rule, e),
    }
}

/// ITEMS-02: i accepts decimal, bare 16-hex, and tag:.../item/<hex>.
fn i02(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    let seed = match super::need_seed(ctx, rule) {
        Ok(s) => s.clone(),
        Err(r) => return r,
    };
    let dec = match seed.item_ids.first() {
        Some(d) => d.clone(),
        None => return err(rule, "no seeded item"),
    };
    let long = match decimal_to_long(&dec) {
        Some(l) => l,
        None => return err(rule, "cannot convert decimal id"),
    };
    let hex = long
        .trim_start_matches("tag:google.com,2005:reader/item/")
        .to_string();
    let forms = vec![dec.clone(), hex, long.clone()];
    let mut got = Vec::new();
    for f in &forms {
        match post_contents(ctx, std::slice::from_ref(f)) {
            Ok(v) => {
                let items = v
                    .get("items")
                    .and_then(|x| x.as_array())
                    .cloned()
                    .unwrap_or_default();
                got.push(
                    items
                        .first()
                        .and_then(|i| i.get("id").and_then(|x| x.as_str()))
                        .unwrap_or("")
                        .to_string(),
                );
            }
            Err(e) => return err(rule, format!("i={f}: {e}")),
        }
    }
    if got.iter().all(|g| !g.is_empty()) && got[0] == got[1] && got[1] == got[2] {
        pass(
            rule,
            "i accepted in all 3 forms (decimal, bare hex, tag:.../item/<hex>), same item returned",
        )
    } else {
        fail(rule, format!("id forms returned different items: {got:?}"))
    }
}

/// ITEMS-03: item object shape in contents.
fn i03(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    if super::need_seed(ctx, rule).is_err() {
        return err(rule, "no seed");
    }
    let v = match stream_contents(ctx, RL, &[("n", "1")]) {
        Ok(v) if v.as_array().map(|a| a.is_empty()).unwrap_or(false) => {
            return super::not_implemented(rule, "stream/contents endpoint absent");
        }
        Ok(v) => v,
        Err(e) => return err(rule, e),
    };
    let item = match v
        .get("items")
        .and_then(|x| x.as_array())
        .and_then(|a| a.first())
    {
        Some(i) => i.clone(),
        None => return fail(rule, "no item in contents"),
    };
    let id = item.get("id").and_then(|x| x.as_str()).unwrap_or("");
    if !id.starts_with("tag:google.com,2005:reader/item/")
        || id.len() != "tag:google.com,2005:reader/item/".len() + 16
    {
        return fail(rule, format!("item id not padded long form: {id:?}"));
    }
    for f in ["published", "updated"] {
        if !item.get(f).map(|x| x.is_number()).unwrap_or(false) {
            return fail(rule, format!("item.{f} not an int seconds"));
        }
    }
    for f in ["crawlTimeMsec", "timestampUsec"] {
        if !item.get(f).map(|x| x.is_string()).unwrap_or(false) {
            return fail(rule, format!("item.{f} not a string"));
        }
    }
    if !item.get("title").map(|x| x.is_string()).unwrap_or(false) {
        return fail(rule, "item.title missing/not string");
    }
    match item.get("summary") {
        Some(s) if s.get("content").map(|x| x.is_string()).unwrap_or(false) => {}
        _ => return fail(rule, "item.summary.content missing/not string"),
    }
    for f in ["alternate", "canonical"] {
        match item.get(f) {
            Some(a)
                if a.is_array()
                    && a.as_array()
                        .unwrap()
                        .iter()
                        .all(|x| x.get("href").is_some()) => {}
            _ => return fail(rule, format!("item.{f} not [{{href:...}}]")),
        }
    }
    let cats = item
        .get("categories")
        .and_then(|c| c.as_array())
        .cloned()
        .unwrap_or_default();
    if !cats.iter().any(|c| {
        c.as_str()
            .map(|s| s.contains("reading-list"))
            .unwrap_or(false)
    }) {
        return fail(rule, format!("categories missing reading-list: {cats:?}"));
    }
    match item.get("origin") {
        Some(o) => {
            let sid = o.get("streamId").and_then(|x| x.as_str()).unwrap_or("");
            if !sid.starts_with("feed/") {
                return fail(rule, format!("origin.streamId {sid:?} not feed/..."));
            }
            if !o.get("title").map(|x| x.is_string()).unwrap_or(false)
                || !o.get("htmlUrl").map(|x| x.is_string()).unwrap_or(false)
            {
                return fail(rule, "origin.title/htmlUrl missing");
            }
        }
        None => return fail(rule, "item.origin missing"),
    }
    pass(
        rule,
        "item object shape ok (long id, int published/updated, string msec/usec, summary, alternate/canonical, categories, origin)",
    )
}

/// ITEMS-04: items/ids emit DECIMAL ids; contents emit long-form ids.
fn i04(ctx: &mut Ctx, rule: &Rule) -> super::RuleResult {
    if super::need_seed(ctx, rule).is_err() {
        return err(rule, "no seed");
    }
    let (ids, _) = match super::stream_ids(ctx, RL, &[("n", "1000")]) {
        Ok(v) => v,
        Err(e) => return err(rule, e),
    };
    if !ids.iter().all(|i| i.chars().all(|c| c.is_ascii_digit())) {
        return fail(rule, "items/ids did not emit decimal string ids");
    }
    let v = match stream_contents(ctx, RL, &[("n", "1000")]) {
        Ok(v) if v.as_array().map(|a| a.is_empty()).unwrap_or(false) => {
            return super::not_implemented(
                rule,
                "stream/contents endpoint absent (ids side verified by STREAM-01)",
            );
        }
        Ok(v) => v,
        Err(e) => return err(rule, e),
    };
    let items = v
        .get("items")
        .and_then(|x| x.as_array())
        .cloned()
        .unwrap_or_default();
    if items.iter().all(|i| {
        i.get("id")
            .and_then(|x| x.as_str())
            .map(|s| s.starts_with("tag:google.com,2005:reader/item/"))
            .unwrap_or(false)
    }) {
        // cross-check: same item set
        let contents_dec: std::collections::HashSet<String> = items
            .iter()
            .filter_map(|i| i.get("id").and_then(|x| x.as_str()))
            .filter_map(long_to_decimal)
            .collect();
        let ids_set: std::collections::HashSet<String> = ids.into_iter().collect();
        if contents_dec == ids_set {
            pass(
                rule,
                format!(
                    "ids=decimal in itemRefs, long form in contents, same {} items",
                    ids_set.len()
                ),
            )
        } else {
            fail(
                rule,
                format!(
                    "id sets differ: ids {} vs contents {}",
                    ids_set.len(),
                    contents_dec.len()
                ),
            )
        }
    } else {
        fail(rule, "contents items[] ids not in long form")
    }
}

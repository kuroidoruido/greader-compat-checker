//! Report model + console / JSON / HTML renderers.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Pass,
    Warning,
    Fail,
    Error,
    Skip,
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Status::Pass => "pass",
            Status::Warning => "warning",
            Status::Fail => "fail",
            Status::Error => "error",
            Status::Skip => "skip",
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleResult {
    pub rule_id: String,
    pub category: String,
    pub status: Status,
    /// Human-readable detail (observed behavior, expected, divergence citation).
    pub detail: String,
    /// Known divergence id if the result is a warning tied to a documented divergence.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub divergence: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Meta {
    pub label: String,
    pub base_url: String,
    pub mode: String,
    pub date: String,
    pub fixture_port: u16,
    pub filter: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CategoryScore {
    pub category: String,
    pub pass: usize,
    pub warning: usize,
    pub fail: usize,
    pub error: usize,
    pub skip: usize,
    pub score: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Report {
    pub meta: Meta,
    pub results: Vec<RuleResult>,
    pub categories: Vec<CategoryScore>,
    pub totals: CategoryScore,
}

impl Report {
    pub fn new(meta: Meta, results: Vec<RuleResult>) -> Report {
        let mut cats: Vec<CategoryScore> = Vec::new();
        for r in &results {
            if let Some(c) = cats.iter_mut().find(|c| c.category == r.category) {
                bump(c, r.status);
            } else {
                let mut c = CategoryScore {
                    category: r.category.clone(),
                    pass: 0,
                    warning: 0,
                    fail: 0,
                    error: 0,
                    skip: 0,
                    score: None,
                };
                bump(&mut c, r.status);
                cats.push(c);
            }
        }
        for c in cats.iter_mut() {
            c.score = score_of(c);
        }
        let mut totals = CategoryScore {
            category: "all".into(),
            pass: 0,
            warning: 0,
            fail: 0,
            error: 0,
            skip: 0,
            score: None,
        };
        for r in &results {
            bump(&mut totals, r.status);
        }
        totals.score = score_of(&totals);
        Report {
            meta,
            results,
            categories: cats,
            totals,
        }
    }

    pub fn has_failures(&self) -> bool {
        self.results
            .iter()
            .any(|r| matches!(r.status, Status::Fail | Status::Error))
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap()
    }

    pub fn write_json(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::write(dir.join("report.json"), self.to_json())
    }

    pub fn render_console(&self, report_dir: &Path) -> String {
        let mut s = String::new();
        let t = &self.totals;
        s.push_str(&format!(
            "\n=== {} | {} | {} | mode={} ===\n",
            self.meta.label, self.meta.base_url, self.meta.date, self.meta.mode
        ));
        s.push_str(&format!(
            "score global: {}%  (pass={} warning={} fail={} error={} skip={})\n",
            fmt_score(t.score),
            t.pass,
            t.warning,
            t.fail,
            t.error,
            t.skip
        ));
        for c in &self.categories {
            s.push_str(&format!(
                "  {:<10} {}%  (pass={} warning={} fail={} error={} skip={})\n",
                c.category,
                fmt_score(c.score),
                c.pass,
                c.warning,
                c.fail,
                c.error,
                c.skip
            ));
        }
        let warnings: Vec<&RuleResult> = self
            .results
            .iter()
            .filter(|r| r.status == Status::Warning)
            .collect();
        if !warnings.is_empty() {
            s.push_str(&format!(
                "\n{} known divergence(s): a client aiming for 100% compatibility with this server must handle them:\n",
                warnings.len()
            ));
            for w in warnings {
                s.push_str(&format!(
                    "  - {} [{}] {}\n",
                    w.rule_id,
                    w.divergence.as_deref().unwrap_or(""),
                    w.detail
                ));
            }
        }
        let failed: Vec<&RuleResult> = self
            .results
            .iter()
            .filter(|r| matches!(r.status, Status::Fail | Status::Error))
            .collect();
        if !failed.is_empty() {
            s.push_str(&format!("\n{} failure(s)/error(s):\n", failed.len()));
            for r in failed {
                s.push_str(&format!("  - {} ({}): {}\n", r.rule_id, r.status, r.detail));
            }
        }
        let skipped: Vec<&RuleResult> = self
            .results
            .iter()
            .filter(|r| r.status == Status::Skip)
            .collect();
        if !skipped.is_empty() {
            s.push_str(&format!(
                "\n{} rule(s) skipped (quick mode needs full mode):\n",
                skipped.len()
            ));
            for r in skipped {
                s.push_str(&format!("  - {}\n", r.rule_id));
            }
        }
        s.push_str(&format!("\nreports: {}\n", report_dir.display()));
        s
    }

    pub fn to_html(&self) -> String {
        let mut s = String::new();
        s.push_str("<!DOCTYPE html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>greader-compat-checker</title><style>");
        // 100% CSS light/dark theme via prefers-color-scheme
        s.push_str(":root{color-scheme:light dark;--bg:#fafafa;--fg:#222;--panel:#fff;--border:#ddd;--th:#f0f0f0;--muted:#555;--link:#0645ad;--code:#c7254e;--pass-bg:#d4edda;--pass-fg:#155724;--warn-bg:#ffe8c7;--warn-fg:#8a4b00;--fail-bg:#f8d7da;--fail-fg:#721c24;--skip-bg:#e2e3e5;--skip-fg:#383d41}");
        s.push_str("@media (prefers-color-scheme:dark){:root{--bg:#16181d;--fg:#e2e4e9;--panel:#22252b;--border:#3a3f47;--th:#2c3038;--muted:#9aa0aa;--link:#8ab4f8;--code:#ff9db1;--pass-bg:#123524;--pass-fg:#7ee2a8;--warn-bg:#4a3413;--warn-fg:#ffb85c;--fail-bg:#4a1c22;--fail-fg:#ff8f9a;--skip-bg:#33373e;--skip-fg:#b8bdc7}}");
        s.push_str("body{font-family:system-ui,sans-serif;margin:2em;background:var(--bg);color:var(--fg)}");
        s.push_str("h1{font-size:1.3em} h2{font-size:1.05em;margin-top:1.6em} table{border-collapse:collapse;width:100%;background:var(--panel);border:2px solid var(--border)}");
        s.push_str("th,td{border:1px solid var(--border);padding:6px 10px;text-align:left;font-size:.92em;vertical-align:top}");
        s.push_str("th{background:var(--th)} code{color:var(--code)} a{color:var(--link)}");
        s.push_str(".pass{background:var(--pass-bg);color:var(--pass-fg);font-weight:bold}");
        s.push_str(".warning{background:var(--warn-bg);color:var(--warn-fg);font-weight:bold}");
        s.push_str(".fail,.error{background:var(--fail-bg);color:var(--fail-fg);font-weight:bold}");
        s.push_str(".skip{background:var(--skip-bg);color:var(--skip-fg)}");
        s.push_str("details{margin:2px 0} summary{cursor:pointer} .meta{color:var(--muted);margin-bottom:1em} .badge{padding:1px 8px;border-radius:10px;font-size:.85em;white-space:nowrap}");
        s.push_str("</style></head><body>");
        s.push_str(&format!(
            "<h1>greader-compat-checker — {}</h1>",
            esc_html(&self.meta.label)
        ));
        s.push_str(&format!(
            "<p class=\"meta\">server: <code>{}</code> · date: {} · mode: {} · fixture port: {} · score: <b>{}%</b> (pass={} warning={} fail={} error={} skip={})</p>",
            esc_html(&self.meta.base_url), self.meta.date, self.meta.mode, self.meta.fixture_port,
            fmt_score(self.totals.score), self.totals.pass, self.totals.warning, self.totals.fail, self.totals.error, self.totals.skip
        ));
        for c in &self.categories {
            s.push_str(&format!(
                "<h2>{} — {}%</h2>",
                esc_html(&c.category),
                fmt_score(c.score)
            ));
            s.push_str("<table><tr><th>rule</th><th>status</th><th>detail</th></tr>");
            for r in self.results.iter().filter(|r| r.category == c.category) {
                let badge = format!("<span class=\"badge {}\">{}</span>", r.status, r.status);
                let detail_cell =
                    if matches!(r.status, Status::Fail | Status::Error | Status::Warning) {
                        format!(
                            "<details open><summary>details</summary>{}</details>",
                            esc_html(&r.detail)
                        )
                    } else {
                        esc_html(&r.detail)
                    };
                s.push_str(&format!(
                    "<tr><td><code>{}</code></td><td>{}</td><td>{}</td></tr>",
                    esc_html(&r.rule_id),
                    badge,
                    detail_cell
                ));
            }
            s.push_str("</table>");
        }
        s.push_str("</body></html>");
        s
    }

    pub fn write_html(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::write(dir.join("report.html"), self.to_html())
    }
}

fn bump(c: &mut CategoryScore, st: Status) {
    match st {
        Status::Pass => c.pass += 1,
        Status::Warning => c.warning += 1,
        Status::Fail => c.fail += 1,
        Status::Error => c.error += 1,
        Status::Skip => c.skip += 1,
    }
}

fn score_of(c: &CategoryScore) -> Option<f64> {
    let denom = c.pass + c.warning + c.fail + c.error;
    if denom == 0 {
        None
    } else {
        Some((100.0 * c.pass as f64) / denom as f64)
    }
}

fn fmt_score(s: Option<f64>) -> String {
    s.map(|v| format!("{v:.0}")).unwrap_or_else(|| "n/a".into())
}

fn esc_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta() -> Meta {
        Meta {
            label: "test".into(),
            base_url: "http://x".into(),
            mode: "full".into(),
            date: "2026-01-01T00:00:00Z".into(),
            fixture_port: 1234,
            filter: vec![],
        }
    }

    fn res(id: &str, cat: &str, st: Status) -> RuleResult {
        RuleResult {
            rule_id: id.into(),
            category: cat.into(),
            status: st,
            detail: format!("detail {id}"),
            divergence: None,
        }
    }

    fn cat(pass: usize, warning: usize, fail: usize, error: usize, skip: usize) -> CategoryScore {
        CategoryScore {
            category: "c".into(),
            pass,
            warning,
            fail,
            error,
            skip,
            score: None,
        }
    }

    #[test]
    fn score_denominator_excludes_skip() {
        assert_eq!(score_of(&cat(1, 0, 0, 0, 5)), Some(100.0));
        assert_eq!(score_of(&cat(1, 0, 1, 0, 9)), Some(50.0));
        assert_eq!(score_of(&cat(0, 0, 0, 0, 3)), None); // only skips -> n/a
        assert_eq!(score_of(&cat(2, 1, 1, 0, 0)), Some(50.0)); // warn counts in denom
    }

    #[test]
    fn fmt_score_formats() {
        assert_eq!(fmt_score(None), "n/a");
        assert_eq!(fmt_score(Some(96.4)), "96");
        assert_eq!(fmt_score(Some(100.0)), "100");
    }

    #[test]
    fn status_display_is_lowercase() {
        assert_eq!(Status::Pass.to_string(), "pass");
        assert_eq!(Status::Warning.to_string(), "warning");
        assert_eq!(Status::Fail.to_string(), "fail");
        assert_eq!(Status::Error.to_string(), "error");
        assert_eq!(Status::Skip.to_string(), "skip");
    }

    #[test]
    fn report_groups_by_category_and_totals() {
        let results = vec![
            res("AUTH-01", "auth", Status::Pass),
            res("AUTH-04", "auth", Status::Warning),
            res("STREAM-01", "streams", Status::Fail),
            res("EDIT-01", "edit", Status::Skip),
        ];
        let r = Report::new(meta(), results);
        assert_eq!(r.totals.pass, 1);
        assert_eq!(r.totals.warning, 1);
        assert_eq!(r.totals.fail, 1);
        assert_eq!(r.totals.skip, 1);
        assert!(r.has_failures());
        assert_eq!(r.categories.len(), 3);
        let auth = r.categories.iter().find(|c| c.category == "auth").unwrap();
        assert_eq!((auth.pass, auth.warning), (1, 1));
        assert_eq!(auth.score, Some(50.0));
        // global score = 1 / (1+1+1) = 33.33%
        assert!((r.totals.score.unwrap() - 100.0 / 3.0).abs() < 1e-9);
    }

    #[test]
    fn no_failures_when_only_pass_warning_skip() {
        let results = vec![
            res("A", "a", Status::Pass),
            res("B", "b", Status::Warning),
            res("C", "c", Status::Skip),
        ];
        assert!(!Report::new(meta(), results).has_failures());
    }

    #[test]
    fn html_has_theme_borders_badges_and_escapes_label() {
        let mut m = meta();
        m.label = "<script>alert(1)</script>".into();
        let results = vec![
            res("AUTH-01", "auth", Status::Pass),
            res("AUTH-04", "auth", Status::Fail),
        ];
        let h = Report::new(m, results).to_html();
        assert!(h.contains("prefers-color-scheme"));
        assert!(h.contains("border:2px solid var(--border)"));
        assert!(h.contains("border:1px solid var(--border)"));
        assert!(h.contains("class=\"badge pass\">pass"));
        assert!(h.contains("class=\"badge fail\">fail"));
        assert!(h.contains("&lt;script&gt;"));
        assert!(!h.contains("<script>alert"));
        assert!(h.contains("AUTH-01"));
        assert!(h.contains("<details open>")); // fail detail is expandable
    }

    #[test]
    fn json_roundtrip_and_divergence_field_optional() {
        let results = vec![
            RuleResult {
                rule_id: "A".into(),
                category: "auth".into(),
                status: Status::Warning,
                detail: "d".into(),
                divergence: Some("DIV-01".into()),
            },
            res("B", "auth", Status::Pass),
        ];
        let r = Report::new(meta(), results);
        let j = r.to_json();
        assert_eq!(j.matches("\"divergence\"").count(), 1); // skipped when None
        let v: serde_json::Value = serde_json::from_str(&j).unwrap();
        assert_eq!(v["meta"]["mode"], "full");
        assert_eq!(v["totals"]["warning"], 1);
        assert_eq!(v["results"][0]["divergence"], "DIV-01");
        assert!(v["results"][1].get("divergence").is_none());
    }

    #[test]
    fn console_lists_failures_warnings_skips() {
        let results = vec![
            res("AUTH-01", "auth", Status::Pass),
            res("X-01", "x", Status::Fail),
            res("W-01", "w", Status::Warning),
            res("S-01", "s", Status::Skip),
        ];
        let c = Report::new(meta(), results).render_console(Path::new("/tmp/rep"));
        assert!(c.contains("score global:"));
        assert!(c.contains("failure(s)/error(s):"));
        assert!(c.contains("X-01"));
        assert!(c.contains("known divergence(s)"));
        assert!(c.contains("W-01"));
        assert!(c.contains("skipped"));
        assert!(c.contains("S-01"));
    }
}

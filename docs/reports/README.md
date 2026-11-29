---
layout: default
title: Example reports
---

# Example reports

Latest validation run of all 4 reference targets (mode: full, date: 2026-11-28T19:14:15Z).
Consult directly — no need to run anything. Regenerate after a run with `targets/collect-reports.sh`.

| target | score | pass | warning | fail | error | skip |
|--------|-------|------|---------|------|-------|------|
| [freshrss](freshrss/report.html) | 70% | 48 | 11 | 10 | 0 | 0 |
| [miniflux](miniflux/report.html) | 54% | 37 | 12 | 20 | 0 | 0 |
| [kipple](kipple/report.html) | 96% | 66 | 3 | 0 | 0 | 0 |
| [chyroc-greader](chyroc-greader/report.html) | 25% | 17 | 10 | 42 | 0 | 0 |

See [index.html](index.html) for the full rules × targets matrix (one row per rule, one column per target).

Per target: `report.html` (human-readable, light/dark auto) and `report.json` (machine-readable).

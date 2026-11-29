---
layout: default
title: Home
---

**greader-compat-checker** is an autonomous, black-box conformance test suite for the
Google Reader (GReader) API, written in Rust. It tests **any GReader-compatible server**
without knowing anything about the target: all target-specific logic (docker,
initialization, credentials, refresh interval) lives in the **orchestrator scripts**
under [`targets/`](https://github.com/kuroidoruido/greader-compat-checker/tree/main/targets),
never in the checker itself.

- [Setup](setup.html) — prerequisites, build, first run.
- [Usage](usage.html) — full CLI reference, orchestrators, reports, exit codes.
- [Targets](targets.html) — the 4 reference targets and how to add your own.
- [Rules](rules.html) — the 69-rule conformance table, statuses, divergences.
- [Reports](reports.html) — report formats and the published example reports.
- [CI & publishing](ci.html) — GitHub Actions: validation, crates.io, this Pages site.

## How it works

The checker speaks **only the GReader protocol** (ClientLogin, `/reader/api/0/*`,
`Authorization: GoogleLogin auth=…` header, `T` token) plus the minimal HTTP needed to
serve its own deterministic fixture feeds:

1. **Login** via `/accounts/ClientLogin`, then fetches the write token from
   `/reader/api/0/token`.
2. **Black-box seeding** — it subscribes the target to its own fixture URLs using only
   `subscription/quickadd`, then **polls** `stream/items/ids` until the fixture items
   appear. It never triggers a refresh itself: the target must have a short refresh
   interval (the `targets/` orchestrators set it to the minimum allowed).
3. **Full mode** (no `--quick`): after the first refresh it publishes *new* fixture items
   and polls again, to exercise the rules tagged `requires_second_refresh`.
4. **Rule execution**: the 69 rules of [`tables/rules.csv`](tables/rules.csv) (mirrored
   in `src/rules.rs`). Mutating rules (subscription edit, tag delete, `edit-tag`,
   `mark-all-as-read`) run **last**, so read-only rules always see the freshly seeded
   state.

## Statuses and policies

| Status | Meaning |
| --- | --- |
| `pass` | rule satisfied |
| `warning` | known, documented divergence ([tables/divergences.md](tables/divergences.html)) — a 100%-compatibility client must handle it; warnings count in the score denominator |
| `fail` | rule violated |
| `error` | rule could not be verified (e.g. seeding failed) |
| `skip` | `--quick` mode only, for rules needing a second refresh |

Two deliberate policies:

- **Absent endpoint = fail "not implemented"**: an endpoint that does not exist (404, or
  a generic `200 []` fallback) is a `fail` whose detail starts with `not implemented`.
- **One HTTP retry**: the client retries once on transient transport errors
  (reset/EOF/timeout); a connection that still fails is a `fail` too — dropping
  connections is the server's behavior, not a checker error.

**Score** = `pass / (pass + warning + fail + error)` (skips excluded). A 100% score is
achievable: the rule set is self-consistent (no two rules contradict each other), and a
from-scratch implementation following the rule texts exactly avoids every warning.

## Repository layout

| Path | Content |
| --- | --- |
| `src/` | checker lib + CLI (tool-agnostic; GReader protocol only) |
| `targets/` | docker orchestrators (`up.sh` / `run.sh` / `down.sh` per target) + `run-all.sh` + `collect-reports.sh` |
| `docs/` | this documentation (GitHub Pages source), `PLAN.md`, `tables/` (rules.csv, divergences, conflicts), `reports/` (published example reports) |
| `.github/workflows/` | `ci.yml` (validate + crates.io publish on main), `pages.yml` (this site) |

The detailed original plan is in [`PLAN.md`](PLAN.md).

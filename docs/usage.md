---
layout: default
title: Usage
---

## CLI reference

```bash
greader-compat-checker --base-url <url> --user <u> --password <p> [options]
```

```
--prefix <path>           GReader path prefix (auto-detected by probing if omitted)
--fixture-port <p>        fixture server port (default 0 = random free port)
--fixture-host <host>     address the TARGET uses to reach the fixtures
                          (default host.docker.internal)
--refresh-timeout <s>     max wait for the target to fetch fixture items (default 900)
--filter <rule-id>...     one rule (AUTH-04), a category prefix (STREAM), or a
                          comma-separated list (AUTH-04,STREAM-02)
--quick                   skip rules needing a second feed refresh
--tolerant | --strict     strict turns warnings into failures (default: tolerant)
--report-dir <dir>        where report.json / report.html are written (default ./report)
--format json,html,console
--label "My Server"       name shown in the reports
-h, --help                show the full help and exit (code 0)
-v, --version             show "greader-compat-checker <version>" and exit (code 0)
```

`-h`/`--help` and `-v`/`--version` short-circuit: they work even without the otherwise
required `--base-url`/`--user`/`--password`, and win when mixed with other flags.

### Exit codes

| Code | Meaning |
| --- | --- |
| `0` | all base rules pass (warnings/skips don't count) |
| `1` | at least one fail/error |
| `2` | server unreachable (transport error at ClientLogin) |
| `3` | setup impossible via GReader (fixture subscription failed or refresh timeout) |

### Statuses

`pass` / `warning` (documented divergence) / `fail` / `error` (could not be verified) /
`skip` (`--quick` only). An absent endpoint (404 or `200 []`) is a `fail` with a
`not implemented` detail; transport errors are retried once, then reported as `fail`.
See [Rules](rules.html).

### Reports

`--report-dir` receives:

- `report.json` — machine-readable: `meta` (label, base_url, mode, date, fixture_port,
  filter), per-rule `results` (rule_id, category, status, detail, optional divergence),
  per-category `categories` and `totals` (counts + `score`).
- `report.html` — self-contained (inline CSS), one table per category with
  pass/warning/fail/error/skip badges, collapsible details for fail/error/warning,
  automatic light/dark theme via `prefers-color-scheme`, visible table borders.
- a console summary (score, per-category scores, divergence list, failures, skips).

## Orchestrators (`targets/`)

Each target directory has the same commands:

```
targets/<target>/up.sh       # start the target in docker (throwaway) + initialize it
targets/<target>/run.sh      # up.sh -> greader-compat-checker -> reports -> down.sh
targets/<target>/down.sh     # full cleanup (docker rm -f + network removal)
targets/<target>/README.md   # exact commands, init steps, chosen refresh interval
```

```bash
# one target, full mode:
targets/freshrss/run.sh

# one target, quick mode (~2-3 min):
targets/miniflux/run.sh --quick

# all targets in parallel (N at a time, subset):
targets/run-all.sh --jobs 4
targets/run-all.sh --quick --only freshrss,kipple

# manual start/stop without running the checker:
targets/kipple/up.sh                  # writes targets/kipple/.state-<SUFFIX>.env
targets/kipple/down.sh                # cleans up the most recent run
targets/kipple/down.sh --suffix S     # cleans up a specific run
```

`run-all.sh` prints a multi-target summary at the end: one line per target (exit code,
score, failures, warnings, skips, report path), then flags rules failing on **all**
targets ("likely suite bug"). Logs: `targets/logs/<timestamp>/<target>.log`. Reports:
`targets/<target>/reports/<timestamp>-<suffix>/`.

After a run, publish the reports into `docs/reports/` (what this Pages site serves under
`/reports/`):

```bash
targets/collect-reports.sh --mode full
```

It copies the latest `report.json`/`report.html` of each target and regenerates
`docs/reports/index.html` (per-target summary **and a rules × targets matrix**: one row
per rule, one column per target, colored badges, grouped by category) plus a `README.md`.
Fully scripted — no manual step.

## Iterating on a single rule

```bash
# direct CLI:
target/release/greader-compat-checker --base-url http://127.0.0.1:<port> \
  --prefix /api/greader.php --user admin --password <api-pass> --filter AUTH-04
# category prefix works too (--filter AUTH runs all AUTH-*):
target/release/greader-compat-checker ... --filter STREAM
# through an orchestrator:
CHECKER_EXTRA_ARGS="--filter SUBS-04" targets/kipple/run.sh --quick
```

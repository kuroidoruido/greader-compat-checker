# greader-compat-checker

An autonomous black-box conformance test suite for the Google Reader (GReader) API, written
in Rust. It tests any GReader-compatible server without any knowledge of the target: all
target-specific logic lives in the **orchestrator scripts** under [`targets/`](targets/),
never in the checker itself.

For the detailed plan: [`docs/PLAN.md`](docs/PLAN.md).

## The checker (`greader-compat-checker`)

A Rust lib + CLI that runs the 69-rule conformance table (`docs/tables/rules.csv`,
mirrored in `src/rules.rs`) against any already-running GReader-compatible server,
fully black-box: it only speaks the GReader protocol and serves its own deterministic
fixture feeds over HTTP. It never starts/stops/configures a server and contains no
tool names — all of that lives in `targets/`.

### Build

```bash
cargo build --release          # binary: target/release/greader-compat-checker
cargo test                     # unit tests (CLI parsing, rule filter, reports, fixtures, id forms, rule table)
cargo clippy --all-targets -- -D warnings   # CI treats warnings as errors
cargo fmt --all -- --check     # CI enforces formatting
```

### CI & publishing to crates.io

`.github/workflows/ci.yml` runs on every PR and every push to `main`:

- **PRs and pushes — `validate` job**: `cargo fmt --check`, `cargo clippy --all-targets
  --release -- -D warnings`, `cargo test --release`, `cargo build --release`, and a
  local `cargo package` check (builds the `.crate`, no upload, no token needed).
- **Push to `main` only — `publish` job** (skipped on PRs via `if:`): runs after
  `validate` succeeds and executes `cargo publish --locked` with the
  `CARGO_REGISTRY_TOKEN` repository secret.

One-time setup:

1. crates.io → Account Settings → API Tokens → new token with the **publish** scope.
2. GitHub → repo → Settings → Secrets and variables → Actions → new repository secret
   `CARGO_REGISTRY_TOKEN` containing that token.
3. Before each release push, bump `version` in `Cargo.toml` — crates.io rejects a
   version that is already published.

The published crate contains only `src/`, `Cargo.toml`, `Cargo.lock` and this README
(`docs/` and `targets/` are excluded via `exclude` in `Cargo.toml`). The crate name
`greader-compat-checker` was free on crates.io at the time of writing.

**Security policy of the workflow: every action is pinned to a full commit SHA**
(never a mutable tag). Actions used: first-party `actions/checkout` and
`actions/cache`, plus `dtolnay/rust-toolchain` (third-party — GitHub ships no
first-party `actions/setup-rust`) pinned to its `v1` commit SHA; the alternative
would be a plain `rustup` run step. `Swatinem/rust-cache` is deliberately not used:
the built-in `actions/cache` does the same job. Both jobs run with
`permissions: contents: read`, and `CARGO_REGISTRY_TOKEN` is exposed only to the
single `cargo publish` step's environment, which runs no third-party action — so
the secret is never visible to third-party code. If you change an action, re-pin
it to a commit SHA.

### Run the checker directly (server already up)

```bash
target/release/greader-compat-checker \
  --base-url http://127.0.0.1:8080 \
  --user admin --password <api-password> \
  [--prefix /api/greader.php] \      # omitted = generic probing of plausible paths
  [--fixture-host host.docker.internal] \  # address the TARGET uses to reach the fixtures
  [--fixture-port 0] \               # 0 = random free port (default, parallel-safe)
  [--refresh-timeout 900] \          # max wait for the target to fetch fixture items
  [--filter AUTH-04] \               # one rule, or a category prefix (--filter STREAM)
  [--quick] \                        # skip rules needing a second feed refresh
  [--strict] \                       # warnings become failures (default: tolerant)
  [--report-dir ./report] [--format json,html,console] [--label "My Server"]
```

Exit codes: `0` = all base rules pass (warnings/skips don't count), `1` = at least one
fail/error, `2` = server unreachable, `3` = setup impossible via GReader (fixture
subscription failed or refresh timeout).

The checker seeds the target **only through GReader**: `subscription/quickadd` on its own
fixture URLs, then polls `stream/items/ids` until the fixture items appear (it never
triggers a refresh itself — the target must have a short refresh interval, which the
`targets/` orchestrators configure). In full mode (no `--quick`) it publishes new fixture
items after the first refresh and polls again, to exercise the rules tagged
`requires_second_refresh`.

Rule statuses: `pass` / `warning` (known, documented divergence — see
`docs/tables/divergences.md`; a 100%-compatibility client must handle it) / `fail` /
`error` (rule could not be verified, e.g. seeding failed) / `skip` (`--quick` mode only,
for rules needing a second refresh). An endpoint that does not exist (404, or a generic
`200 []` fallback) is reported as `fail` with a `not implemented` comment in the detail.
The HTTP layer retries once on transient transport errors (reset/EOF/timeout); a
connection that still fails is a `fail` too, since dropping connections is the server's
behavior.

Reports: `report.json` (machine-readable, per-rule + per-category scores, mode in the
header), `report.html` (self-contained, badges, collapsible failure/warning details),
and a console summary.

### Run the full testsuite against the reference targets

```bash
targets/run-all.sh --quick --jobs 4                 # all 4 targets in parallel
targets/run-all.sh --only freshrss,kipple           # subset
targets/freshrss/run.sh --quick                     # one target
```

Each run: throwaway docker containers on a dedicated network, random host port, init with
the shortest allowed refresh interval, checker, reports, then full cleanup. Detailed logs
in `targets/logs/<timestamp>/`, reports in `targets/<target>/reports/<timestamp>-<suffix>/`.

### Example reports

Ready-to-read reports from the latest full validation run of all 4 targets are published
under [`docs/reports/`](docs/reports/): one `report.html` + `report.json` per target, an
`index.html` with the per-target summary **and a rules × targets matrix** (one row per
rule, one column per target, colored pass/warning/fail/skip badges, grouped by rule
category), plus a `README.md`. All HTML reports auto-switch light/dark via
`prefers-color-scheme` (100% CSS). No need to run anything to consult them.

After your own `run-all.sh` run, refresh them with:

```bash
targets/collect-reports.sh --mode full    # copies targets/*/reports/* into docs/reports/
```

## Target orchestrator scripts (`targets/`)

Each target has its own directory with the same commands:

```
targets/<target>/up.sh       # start the target in docker (throwaway) + initialize it
targets/<target>/run.sh      # up.sh -> greader-compat-checker -> reports -> down.sh
targets/<target>/down.sh     # full cleanup (docker rm -f + network removal)
targets/<target>/README.md   # exact commands, init steps, chosen refresh interval
```

Targets provided: `freshrss`, `miniflux`, `kipple`, `chyroc-greader`.

### Prerequisites

- `docker` (accessible daemon), `curl`, `python3`, `ip` (freshrss only)
- the checker is built with `cargo build --release`; `run.sh` uses
  `target/release/greader-compat-checker`, falling back to `cargo run --release`
  (override with `CHECKER_CMD`)

### Usage

```bash
# One target, full mode:
targets/freshrss/run.sh

# One target, quick mode (~2-3 min):
targets/miniflux/run.sh --quick

# All targets in parallel (N at a time, subset):
targets/run-all.sh --quick --jobs 2
targets/run-all.sh --only freshrss,kipple

# Manual start/stop of a target without running the checker:
targets/kipple/up.sh                 # writes targets/kipple/.state-<SUFFIX>.env
targets/kipple/down.sh               # cleans up the most recent run
targets/kipple/down.sh --suffix S    # cleans up a specific run
```

### What an orchestrator does (in order)

1. `docker run` of the tool (+ Postgres for Miniflux, MySQL for chyroc/greader) on a
   **dedicated network**, no volume, with a **random free host port** (conflict-free
   parallelism) and `--add-host=host.docker.internal:host-gateway` so the target can reach
   the checker's fixture server.
2. Wait for availability using the tool's own means.
3. Init: admin account, GReader API activation, API password, and **feed refresh interval
   set to the minimum allowed** (see each target's README for the chosen value and why).
4. Optional per-target `preconfigure.sh` (e.g. Kipple pre-creates the fixture feeds with
   `allow_private_net=true`, because Kipple blocks private-network fetches by default).
5. Run `greader-compat-checker` with `--base-url`, `--prefix`, credentials,
   `--fixture-host host.docker.internal`, a consistent `--refresh-timeout` (>= 3 x refresh
   interval + margin), `--label`, `--report-dir`, and `--quick` if requested.
6. Reports collected in `targets/<target>/reports/<timestamp>-<suffix>/`
   (`report.json`, `report.html`).
7. Cleanup: `docker rm -f`, network removal. Nothing is persisted.

### Running a single rule while iterating

```bash
# direct CLI:
target/release/greader-compat-checker --base-url http://127.0.0.1:<port> --prefix /api/greader.php \
  --user admin --password <api-pass> --filter AUTH-04
# category prefix works too (--filter AUTH runs all AUTH-*):
target/release/greader-compat-checker ... --filter STREAM
# through an orchestrator:
CHECKER_EXTRA_ARGS="--filter SUBS-04" targets/kipple/run.sh --quick
```

### Useful environment variables

| Variable | Role |
| --- | --- |
| `CHECKER_CMD` | Override the checker command (e.g. tests without the Rust binary) |
| `QUICK=1` | Equivalent of `--quick` for `run.sh` / `run-all.sh` |
| `SUFFIX` | Instance suffix (randomly generated by default; useful for manual parallelism) |
| `FIXTURE_HOST` | Address under which the target sees the fixtures (default `host.docker.internal`) |
| `GREADER_USER` / `GREADER_PASSWORD` | GReader credentials (randomly generated by default) |
| `REFRESH_TIMEOUT` | Override the `--refresh-timeout` passed to the checker |
| `LABEL` | Name shown in the report |
| `*_IMAGE` | Override the target's docker image (`FRESHRSS_IMAGE`, `MINIFLUX_IMAGE`, ...) |

### Targets table

| Target | Images | GReader prefix | Refresh interval chosen | `refresh-timeout` |
| --- | --- | --- | --- | --- |
| freshrss | `freshrss/freshrss` | `/api/greader.php` | ~2 min (`CRON_MIN='*/2'` + ttl 60 s) | 600 s |
| miniflux | `miniflux/miniflux` + `postgres:14` | root (empty prefix) | 1 min (`POLLING_FREQUENCY=1`, min) | 420 s |
| kipple | `ghcr.io/wptk/kipple` | `/api/greader.php` | 5 min (`refresh.interval_minutes=5`, min) | 1200 s |
| chyroc-greader | `ghcr.io/chyroc/greader` + `mysql:8.0` | `/api/greader` | 5 min (fixed internal loop) | 1200 s |

### `run-all.sh` in parallel

`targets/run-all.sh [--quick] [--jobs N] [--only a,b]` runs each orchestrator in parallel
(each with its own suffix, network, random ports). At the end, a multi-target summary is
printed: one line per target (exit code, score, failures, warnings, skips, report path),
followed by the detection of rules failing on **all** targets ("likely suite bug"). Detailed
logs: `targets/logs/<timestamp>/<target>.log`.

Checker exit codes (propagated by `run.sh`): `0` = conformant, `1` = at least one failure,
`2` = server unreachable, `3` = setup impossible via GReader.

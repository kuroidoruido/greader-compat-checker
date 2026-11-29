# greader-compat-checker

An autonomous **black-box conformance test suite** for the Google Reader (GReader) API,
written in Rust. It tests any GReader-compatible server without knowing anything about
the target: all target-specific logic (docker, init, credentials, refresh interval)
lives in the **orchestrator scripts** under [`targets/`](targets/), never in the checker
itself.

> **Full documentation is published on GitHub Pages:
> https://kuroidoruido.github.io/greader-compat-checker/** (built from [`docs/`](docs/)).
> This README only covers the essentials.

## Quick start

```bash
cargo build --release && cargo test --release   # build + unit tests
```

Run the checker against an already-running GReader server (API enabled, API password
set — see [Setup](https://kuroidoruido.github.io/greader-compat-checker/setup.html)):

```bash
target/release/greader-compat-checker \
  --base-url http://127.0.0.1:8080 \
  --user admin --password <api-password>
```

Run the whole testsuite against the 4 reference targets (docker), then publish the
reports:

```bash
targets/run-all.sh --jobs 4                 # full mode, 4 targets in parallel
targets/collect-reports.sh --mode full      # regenerate docs/reports/
```

Latest published validation reports (readable without running anything):
[`docs/reports/`](docs/reports/) — also served at
<https://kuroidoruido.github.io/greader-compat-checker/reports/>.

## Essentials

- **69 rules** from [`docs/tables/rules.csv`](docs/tables/rules.csv) (mirrored in
  `src/rules.rs`), checked fully black-box: the checker seeds the target through
  `subscription/quickadd` + polling only, never triggers a refresh itself.
- Statuses: `pass` / `warning` (documented divergence) / `fail` / `error` / `skip`
  (`--quick` only). Absent endpoint (404 or `200 []`) = `fail` « not implemented »;
  transport errors are retried once then reported as `fail`.
- Score = `pass / (pass + warning + fail + error)`. Exit codes: `0` ok, `1` failures,
  `2` unreachable, `3` setup impossible.
- Iterate on one rule with `--filter AUTH-04` (or a category prefix `--filter STREAM`).
- Reports: `report.json` + self-contained `report.html` (badges, light/dark via
  `prefers-color-scheme`) + console summary.

## Repository layout

| Path | Content |
| --- | --- |
| `src/` | checker lib + CLI (GReader protocol only, no tool names) |
| `targets/` | docker orchestrators per target + `run-all.sh` + `collect-reports.sh` |
| `docs/` | full documentation (GitHub Pages source) + `PLAN.md` + `tables/` + published `reports/` |
| `.github/workflows/` | `ci.yml` (validate on PR/push, publish to crates.io on main), `pages.yml` (this doc site) |

## CI & publishing

Every PR and every push to `main` runs `cargo fmt --check`, `cargo clippy -D warnings`,
`cargo test --release`, `cargo build --release` and a local `cargo package` check.
Pushes to `main` additionally **publish the crate to crates.io** (`cargo publish --locked`
with the `CARGO_REGISTRY_TOKEN` secret — bump `version` in `Cargo.toml` first) and
**deploy `docs/` to GitHub Pages**. All actions are pinned to commit SHAs.
Details: [CI & publishing](https://kuroidoruido.github.io/greader-compat-checker/ci.html).

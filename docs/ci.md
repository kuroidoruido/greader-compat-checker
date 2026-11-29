---
layout: default
title: CI & publishing
---

Two workflows in `.github/workflows/`:

## `ci.yml` — validation + crates.io publish

Runs on every PR and every push to `main`:

- **`validate` job** (PRs and pushes): `cargo fmt --all -- --check`,
  `cargo clippy --all-targets --release -- -D warnings`, `cargo test --release`,
  `cargo build --release`, and `cargo package --allow-dirty` (builds the `.crate`
  locally as a packaging check — no upload, no token).
- **`publish` job** — only on `push` to `main` (`if: github.event_name == 'push' &&
  github.ref == 'refs/heads/main'`), after `validate` succeeds: `cargo publish --locked`
  with the `CARGO_REGISTRY_TOKEN` repository secret. **PRs never publish.**

### One-time setup for crates.io publishing

1. crates.io → Account Settings → API Tokens → new token with the **publish** scope.
2. GitHub → repo → Settings → Secrets and variables → Actions → new repository secret
   `CARGO_REGISTRY_TOKEN` with that token.
3. Before each release push, **bump `version` in `Cargo.toml`** — crates.io rejects a
   version that is already published.

The published crate contains only `src/`, `Cargo.toml`, `Cargo.lock` and `README.md`
(`docs/`, `targets/`, `.github/` are excluded via `exclude` in `Cargo.toml`).

## `pages.yml` — this documentation site

On every push to `main` that touches `docs/**`, the workflow deploys `docs/` to GitHub
Pages. One-time setup: repo → Settings → Pages → Source = **GitHub Actions**. The site is
served at `https://kuroidoruido.github.io/greader-compat-checker/`.

Note: with the **GitHub Actions** source, Pages serves the uploaded artifact **as-is — it
does not run Jekyll server-side** (a raw `index.md` would be served and `/` would 404).
That is why the workflow builds the site itself: `actions/configure-pages` (sets the
baseurl) → `actions/jekyll-build-pages` (builds `docs/` → `_site/`, with the Pages gem
set that includes `jekyll-theme-cayman` from `docs/_config.yml`) →
`actions/upload-pages-artifact` (`_site/`) → `actions/deploy-pages`.

## Security policy

- **Every action is pinned to a full commit SHA**, never a mutable tag:
  - `actions/checkout@11d5960a326750d5838078e36cf38b85af677262` (v4)
  - `actions/cache@0057852bfaa89a56745cba8c7296529d2fc39830` (v4)
  - `dtolnay/rust-toolchain@683b588c487a69d01f6c6ddf40f036ff682cc2c8` (v1, third-party —
    GitHub ships no first-party `actions/setup-rust`; the alternative is a plain `rustup`
    run step)
  - `actions/configure-pages@45bfe0192ca1faeb007ade9deae92b16b8254a0d` (v6)
  - `actions/jekyll-build-pages@44a6e6beabd48582f863aeeb6cb2151cc1716697` (v1.0.13)
  - `actions/upload-pages-artifact@fc324d3547104276b827a68afc52ff2a11cc49c9` (v5)
  - `actions/deploy-pages@368f82528645a54fb793d4d04e342629a3f51346` (v5)
- `Swatinem/rust-cache` is deliberately not used: the built-in `actions/cache` does the
  same job (cargo registry + `target/`, keyed on `hashFiles('Cargo.lock')`).
- Jobs run with minimal `permissions` (`contents: read`; Pages jobs add `pages: write`
  + `id-token: write`).
- `CARGO_REGISTRY_TOKEN` is exposed **only to the single `cargo publish` step's
  environment**, which runs no third-party action — the secret is never visible to
  third-party code.
- If you change any action, re-pin it to a commit SHA.

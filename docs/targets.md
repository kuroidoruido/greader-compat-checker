---
layout: default
title: Targets
---

Four reference targets are provided, each as a self-contained orchestrator directory under
[`targets/`](https://github.com/kuroidoruido/greader-compat-checker/tree/main/targets):

| Target | Images | GReader prefix | Refresh interval chosen | `refresh-timeout` |
| --- | --- | --- | --- | --- |
| freshrss | `freshrss/freshrss` | `/api/greader.php` | ~2 min (`CRON_MIN='*/2'` + ttl 60 s) | 600 s |
| miniflux | `miniflux/miniflux` + `postgres:14` | root (empty prefix) | 1 min (`POLLING_FREQUENCY=1`, min) | 420 s |
| kipple | `ghcr.io/wptk/kipple` | `/api/greader.php` | 5 min (`refresh.interval_minutes=5`, min) | 1200 s |
| chyroc-greader | `ghcr.io/chyroc/greader` + `mysql:8.0` | `/api/greader` | 5 min (fixed internal loop) | 1200 s |

## What an orchestrator does (in order)

1. `docker run` of the tool (+ Postgres for Miniflux, MySQL for chyroc/greader) on a
   **dedicated network**, no volume, with a **random free host port** (conflict-free
   parallelism) and `--add-host=host.docker.internal:host-gateway` so the target can
   reach the checker's fixture server.
2. Wait for availability using the tool's own means.
3. Init: admin account, GReader API activation, API password, and **feed refresh
   interval set to the minimum allowed**.
4. Optional per-target `preconfigure.sh` (e.g. Kipple pre-creates the fixture feeds with
   `allow_private_net=true`, because Kipple blocks private-network fetches by default).
5. Run `greader-compat-checker` with `--base-url`, `--prefix`, credentials,
   `--fixture-host`, a consistent `--refresh-timeout` (>= 3 × refresh interval + margin),
   `--label`, `--report-dir`, and `--quick` if requested.
6. Reports in `targets/<target>/reports/<timestamp>-<suffix>/` (`report.json`,
   `report.html`).
7. Cleanup: `docker rm -f`, network removal. Nothing is persisted.

## SSRF / private-network notes (already handled)

The fixture server runs on the host; targets inside docker must be allowed to fetch
private addresses:

- **freshrss**: `INTERNAL_HOST_ALLOWLIST=172.16.0.0/12` in `up.sh`, and `run.sh` passes
  `--fixture-host` = the docker0 IP (`172.17.0.1`), because FreshRSS resolves the fixture
  host via DNS, not `/etc/hosts`.
- **miniflux**: `FETCHER_ALLOW_PRIVATE_NETWORKS=1` in `up.sh`.
- **kipple**: pre-created feeds with `allow_private_net=true` (see `preconfigure.sh`).
- **chyroc-greader**: applies its `mysql_backend/sql/all.sql` via `docker exec` after the
  DB is healthy.

## Adding a new target

1. Create `targets/<name>/` with `up.sh`, `run.sh`, `down.sh`, `README.md` (copy an
   existing target and adapt; all helpers live in `targets/common.sh`).
2. Add the name to `ALL_TARGETS` in `targets/run-all.sh` and to the `targets` list in
   `targets/collect-reports.sh`.
3. Set the shortest allowed refresh interval during init and a matching
   `--refresh-timeout` (>= 3 × interval + margin).
4. Run `targets/<name>/run.sh` to validate, then `targets/collect-reports.sh --mode full`
   to publish its reports.

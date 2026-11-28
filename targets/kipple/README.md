# Target: Kipple

Orchestrator for the [Kipple](https://github.com/WPTK/Kipple) target of
`greader-compat-checker`.

- Image: `ghcr.io/wptk/kipple:latest` (override: `KIPPLE_IMAGE=...`, see tags on the
  [releases page](https://github.com/WPTK/Kipple/releases))
- GReader API: prefix `/api/greader.php`
- Storage: SQLite inside the container (no mounted volume, everything is throwaway)

## Commands

```bash
targets/kipple/up.sh                 # start + initialize, writes .state-<SUFFIX>.env
targets/kipple/run.sh [--quick]      # up -> checker -> reports -> down
targets/kipple/down.sh [--suffix S]  # cleanup
```

Reports: `targets/kipple/reports/<timestamp>-<suffix>/`.

## Init performed by `up.sh`

1. `docker run` on a dedicated network, **random free host port** (`-p 127.0.0.1:<free>:1919`),
   with `--add-host=host.docker.internal:host-gateway` for the fixtures.
2. Account creation at startup via the image's own environment variables:
   `KIPPLE_USERNAME`, `KIPPLE_PASSWORD` (web password, 8-256 chars) and
   `KIPPLE_API_PASSWORD` (app password for GReader clients, 16-256 chars).
3. Wait for `/api/instance`.
4. Set the refresh interval via the internal web API (the tool's own means): login
   `POST /api/auth/login` (session cookie, headers `Origin` same-origin +
   `X-Kipple-Client: web`), then `PATCH /api/settings` with `{"refresh.interval_minutes": 5}`.
5. Check that `/api/greader.php/reader/api/0/token` responds.

GReader credentials passed to the checker: user `KIPPLE_USERNAME` (default `admin`),
password = **app password** `KIPPLE_API_PASSWORD` (env `GREADER_PASSWORD`).

## `preconfigure.sh` (run by `run.sh` before the checker)

Kipple blocks fetches to private networks (SSRF guard) unless the feed has
`allow_private_net=true`. Since the fixtures are served from the host
(`host.docker.internal` = 172.17.0.1, private), `preconfigure.sh` temporarily serves the
fixtures itself on the fixture port, pre-creates the 3 feeds via the web API
(`POST /api/feeds` with `allow_private_net=true`), then frees the port for the checker's
own fixture server. The checker's `quickAdd` then finds the existing feeds (idempotent,
`numResults=1`).

## Chosen feed refresh interval

- `refresh.interval_minutes=5`: **minimum allowed by Kipple** (validation `intIn(5, 1440)`,
  step 5), applied globally; feeds without their own interval inherit this value.
- `KIPPLE_SCHED_TICK=1s`: the scheduler looks for due feeds every second (min 1 s), so no
  latency is added on top of the 5-minute interval.
- Expected effective refresh: **~5 minutes**.
- `--refresh-timeout` passed to the checker: **1200 s** (PLAN rule: >= 3 x interval + margin).

## Cleanup

`down.sh`: `docker rm -f` on the container, removal of the dedicated network.

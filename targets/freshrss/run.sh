#!/usr/bin/env bash
# run.sh — orchestre un run complet contre cette cible :
#   up.sh (docker + init) -> greader-compat-checker -> rapports -> down.sh (cleanup)
# Usage: run.sh [--quick] [--suffix S]
# Env:   CHECKER_CMD (surcharge la commande du checker), QUICK=1
set -euo pipefail
DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
TARGET="$(basename "$DIR")"
# shellcheck source=../common.sh
. "$DIR/../common.sh"

QUICK="${QUICK:-0}"
while [ $# -gt 0 ]; do
  case "$1" in
    --quick)  QUICK=1; shift ;;
    --suffix) SUFFIX="${2:?--suffix requiert une valeur}"; shift 2 ;;
    *) die "arg inconnu: $1 (usage: run.sh [--quick] [--suffix S])" ;;
  esac
done
export SUFFIX="${SUFFIX:-$(rand_id)}"
export QUICK

log "[$TARGET] run (quick=$QUICK, suffix=$SUFFIX)"
"$DIR/up.sh"
# shellcheck disable=SC1090
. "$(state_file "$DIR" "$SUFFIX")"

cleanup() { SUFFIX="$SUFFIX" "$DIR/down.sh" || true; }
trap cleanup EXIT

# Port fixture fixé à l'avance pour pouvoir pré-configurer la cible (preconfigure.sh)
# avant de lancer le checker ; 0 => le checker choisit un port aléatoire.
# FreshRSS resolves feed hosts via DNS (not /etc/hosts), so host.docker.internal
# does not resolve inside its container: use the host gateway IP instead (allowed
# via INTERNAL_HOST_ALLOWLIST=172.16.0.0/12 set in up.sh).
GHOST="$(ip -4 addr show docker0 2>/dev/null | awk '/inet / {print $2}' | cut -d/ -f1 | head -1)"
export FIXTURE_HOST="${FIXTURE_HOST:-${GHOST:-172.17.0.1}}"   # IP docker0 = host-gateway

export FIXTURE_PORT="$(free_port)"
if [ -x "$DIR/preconfigure.sh" ]; then
  log "[$TARGET] preconfigure (fixture port $FIXTURE_PORT)"
  FIXTURE_HOST="${FIXTURE_HOST:-host.docker.internal}" "$DIR/preconfigure.sh" \
    || log "[$TARGET] WARNING: preconfigure.sh a échoué (le run continue)"
fi

REPORT_DIR="$DIR/reports/$(date '+%Y%m%d-%H%M%S')-$SUFFIX"
mkdir -p "$REPORT_DIR"
log "[$TARGET] rapports dans $REPORT_DIR"

set +e
run_checker "$BASE_URL" "$PREFIX" "$GREADER_USER" "$GREADER_PASSWORD" \
  "$REFRESH_TIMEOUT" "$LABEL" "$REPORT_DIR" "$QUICK"
rc=$?
set -e

log "[$TARGET] checker terminé, exit code=$rc (0=OK, 1=échecs, 2=injoignable, 3=setup impossible)"
exit "$rc"

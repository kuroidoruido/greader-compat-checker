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

#!/usr/bin/env bash
# down.sh — nettoie un run de cette cible : docker rm -f + suppression du réseau.
# Usage: down.sh [--suffix S]   (ou SUFFIX en env ; sinon fichier d'état le plus récent)
set -euo pipefail
DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
TARGET="$(basename "$DIR")"
# shellcheck source=../common.sh
. "$DIR/../common.sh"

require_cmd docker

if [ $# -gt 0 ]; then
  case "$1" in
    --suffix) SUFFIX="${2:?--suffix requiert une valeur}"; shift 2 ;;
    *) die "arg inconnu: $1" ;;
  esac
fi
if [ -z "${SUFFIX:-}" ]; then
  STATE_LATEST="$(ls -t "$DIR"/.state-*.env 2>/dev/null | head -1 || true)"
  [ -n "$STATE_LATEST" ] || die "aucun fichier d'état dans $DIR (rien à nettoyer)"
  # shellcheck disable=SC1090
  . "$STATE_LATEST"
else
  load_state "$DIR" "$SUFFIX"
fi

log "[$TARGET] nettoyage suffixe=$SUFFIX (conteneurs: ${CONTAINERS:-}, réseau: ${NET:-})"
for c in ${CONTAINERS:-}; do
  docker rm -f "$c" >/dev/null 2>&1 || err "[$TARGET] conteneur $c déjà absent"
done
if [ -n "${NET:-}" ]; then docker network rm "$NET" >/dev/null 2>&1 || true; fi
rm -f "$(state_file "$DIR" "$SUFFIX")"
log "[$TARGET] nettoyé"

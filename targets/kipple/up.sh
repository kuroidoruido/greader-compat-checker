#!/usr/bin/env bash
# up.sh — démarre Kipple en conteneur jetable et l'initialise pour le checker :
#   - compte créé via les env KIPPLE_USERNAME / KIPPLE_PASSWORD / KIPPLE_API_PASSWORD
#   - scheduler KIPPLE_SCHED_TICK=1s (min) + refresh.interval_minutes=5 (min autorisé)
#     réglé via l'API web interne (PATCH /api/settings, session cookie)
# Écrit le fichier d'état .state-<SUFFIX>.env lu par run.sh / down.sh.
set -euo pipefail
DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=../common.sh
. "$DIR/../common.sh"

require_cmd docker; require_cmd curl; require_cmd python3

TARGET=kipple
SUFFIX="${SUFFIX:-$(rand_id)}"
IMAGE="${KIPPLE_IMAGE:-ghcr.io/wptk/kipple:latest}"
NET="$(net_name "$TARGET" "$SUFFIX")"
MAIN="$(ctr_name "$TARGET" "$SUFFIX" app)"
PORT="$(free_port)"

WEB_USER="${GREADER_USER:-admin}"                       # compte web Kipple (aussi user GReader)
WEB_PASSWORD="${KIPPLE_WEB_PASSWORD:-$(rand_secret)}"   # 8-256 caractères
API_PASSWORD="${GREADER_PASSWORD:-$(rand_secret)}"      # app password GReader, 16-256 caractères
REFRESH_TIMEOUT="${REFRESH_TIMEOUT:-1200}"  # intervalle min 5 min => 3x300s + marge
LABEL="${LABEL:-Kipple (ghcr.io/wptk/kipple:latest)}"
PREFIX="/api/greader.php"

log "[$TARGET] image=$IMAGE port_hôte=127.0.0.1:$PORT suffixe=$SUFFIX"

clean_residue "$TARGET" "$SUFFIX" app

docker network create "$NET" >/dev/null

cleanup_on_error() {
  err "[$TARGET] échec du démarrage, nettoyage"
  docker rm -f "$MAIN" >/dev/null 2>&1 || true
  docker network rm "$NET" >/dev/null 2>&1 || true
}
trap cleanup_on_error ERR

log "[$TARGET] docker run $IMAGE (compte créé via env, SCHED_TICK=1s)"
docker run -d --name "$MAIN" --network "$NET" "${DOCKER_ADD_HOST[@]}" \
  -p "127.0.0.1:${PORT}:1919" \
  -e "KIPPLE_USERNAME=${WEB_USER}" \
  -e "KIPPLE_PASSWORD=${WEB_PASSWORD}" \
  -e "KIPPLE_API_PASSWORD=${API_PASSWORD}" \
  -e KIPPLE_SCHED_TICK=1s \
  -e TZ=UTC \
  "$IMAGE" >/dev/null

BASE="http://127.0.0.1:${PORT}"
log "[$TARGET] attente de la réponse HTTP de Kipple..."
wait_http "$BASE/api/instance" 180 || { docker logs "$MAIN" 2>&1 | tail -20 >&2; die "[$TARGET] Kipple ne répond pas sur le port $PORT"; }

JAR="$(mktemp)"
trap 'rm -f "$JAR"' EXIT
# L'API web exige un Origin same-origin et le header X-Kipple-Client.
HDRS=(-H "Origin: $BASE" -H "X-Kipple-Client: web" -H 'Content-Type: application/json')

log "[$TARGET] login API web (POST /api/auth/login)"
code="$(curl -s -c "$JAR" -o /dev/null -w '%{http_code}' "${HDRS[@]}" \
  -d "{\"username\":\"${WEB_USER}\",\"password\":\"${WEB_PASSWORD}\"}" \
  "$BASE/api/auth/login")"
[ "$code" = "200" ] || [ "$code" = "204" ] || die "[$TARGET] login API web a répondu HTTP $code"

log "[$TARGET] réglage de refresh.interval_minutes=5 (minimum autorisé) via PATCH /api/settings"
code="$(curl -s -b "$JAR" -c "$JAR" -o /dev/null -w '%{http_code}' -X PATCH "${HDRS[@]}" \
  -d '{"refresh.interval_minutes":5}' \
  "$BASE/api/settings")"
[ "$code" = "200" ] || die "[$TARGET] PATCH /api/settings a répondu HTTP $code"

log "[$TARGET] vérification de l'API GReader ($PREFIX)"
wait_http "http://127.0.0.1:${PORT}${PREFIX}/reader/api/0/token" 60 || { docker logs "$MAIN" 2>&1 | tail -20 >&2; die "[$TARGET] l'API GReader ne répond pas"; }

rm -f "$JAR"; trap - EXIT
trap cleanup_on_error ERR

HOST_PORT="$PORT"
BASE_URL="http://127.0.0.1:${PORT}"
CONTAINERS="$MAIN"

GREADER_USER="$WEB_USER"
GREADER_PASSWORD="$API_PASSWORD"

STATE="$(state_file "$DIR" "$SUFFIX")"
{
  printf 'TARGET=%q\n' "$TARGET"
  printf 'SUFFIX=%q\n' "$SUFFIX"
  printf 'NET=%q\n' "$NET"
  printf 'CONTAINERS=%q\n' "$CONTAINERS"
  printf 'HOST_PORT=%q\n' "$HOST_PORT"
  printf 'BASE_URL=%q\n' "$BASE_URL"
  printf 'PREFIX=%q\n' "$PREFIX"
  printf 'GREADER_USER=%q\n' "$GREADER_USER"
  printf 'GREADER_PASSWORD=%q\n' "$GREADER_PASSWORD"
  printf 'WEB_PASSWORD=%q\n' "$WEB_PASSWORD"
  printf 'REFRESH_TIMEOUT=%q\n' "$REFRESH_TIMEOUT"
  printf 'LABEL=%q\n' "$LABEL"
} > "$STATE"

trap - ERR
log "[$TARGET] prêt: base-url=http://127.0.0.1:${PORT} prefix=$PREFIX user=$WEB_USER refresh-timeout=${REFRESH_TIMEOUT}s"
log "[$TARGET] état écrit dans $STATE"

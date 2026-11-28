#!/usr/bin/env bash
# up.sh — démarre FreshRSS en conteneur jetable et l'initialise pour le checker :
#   - réseau docker dédié, port hôte aléatoire libre
#   - cron interne de refresh ramené à toutes les 2 minutes (CRON_MIN='*/2')
#   - compte admin + mot de passe API GReader + TTL de refresh par flux à 60 s
# Écrit le fichier d'état .state-<SUFFIX>.env lu par run.sh / down.sh.
set -euo pipefail
DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=../common.sh
. "$DIR/../common.sh"

require_cmd docker; require_cmd curl; require_cmd python3

TARGET=freshrss
SUFFIX="${SUFFIX:-$(rand_id)}"
IMAGE="${FRESHRSS_IMAGE:-freshrss/freshrss:latest}"
NET="$(net_name "$TARGET" "$SUFFIX")"
MAIN="$(ctr_name "$TARGET" "$SUFFIX" app)"
PORT="$(free_port)"

USER_NAME="${GREADER_USER:-admin}"          # compte FreshRSS (login web + GReader)
WEB_PASSWORD="${FRESHRSS_WEB_PASSWORD:-$(rand_secret)}"
API_PASSWORD="${GREADER_PASSWORD:-$(rand_secret)}"   # mot de passe API GReader
REFRESH_TIMEOUT="${REFRESH_TIMEOUT:-600}"   # cron 2 min + ttl 60 s => 3x120s + marge
LABEL="${LABEL:-FreshRSS (freshrss/freshrss:latest)}"
PREFIX="/api/greader.php"

log "[$TARGET] image=$IMAGE port_hôte=127.0.0.1:$PORT suffixe=$SUFFIX"

clean_residue "$TARGET" "$SUFFIX" app

docker network create "$NET" >/dev/null
log "[$TARGET] docker run $IMAGE (réseau $NET)"
docker run -d --name "$MAIN" --network "$NET" "${DOCKER_ADD_HOST[@]}" \
  -p "127.0.0.1:${PORT}:80" \
  -e TZ=UTC \
  -e CRON_MIN='*/2' \
  -e 'INTERNAL_HOST_ALLOWLIST=172.16.0.0/12' \
  "$IMAGE" >/dev/null

cleanup_on_error() {
  err "[$TARGET] échec du démarrage, nettoyage"
  docker rm -f "$MAIN" >/dev/null 2>&1 || true
  docker network rm "$NET" >/dev/null 2>&1 || true
}
trap cleanup_on_error ERR

log "[$TARGET] attente de la réponse HTTP de FreshRSS..."
wait_http "http://127.0.0.1:${PORT}/i/" 180 || { docker logs "$MAIN" 2>&1 | tail -20 >&2; die "[$TARGET] FreshRSS ne répond pas sur le port $PORT"; }

log "[$TARGET] installation initiale (SQLite, API activée)"
docker exec -u www-data "$MAIN" php cli/do-install.php \
  --default-user "$USER_NAME" \
  --auth-type form \
  --environment production \
  --base-url "http://127.0.0.1:${PORT}" \
  --language en \
  --title FreshRSS \
  --api-enabled \
  --db-type sqlite

log "[$TARGET] création du compte '$USER_NAME' (mot de passe API + ttl de flux 60 s)"
docker exec -u www-data "$MAIN" php cli/create-user.php \
  --user "$USER_NAME" \
  --password "$WEB_PASSWORD" \
  --api-password "$API_PASSWORD" \
  --no-default-feeds \
  --feed-ttl-default 60

log "[$TARGET] vérification de l'API GReader ($PREFIX)"
wait_http "http://127.0.0.1:${PORT}${PREFIX}" 60 || { docker logs "$MAIN" 2>&1 | tail -20 >&2; die "[$TARGET] l'API GReader ne répond pas"; }

trap - ERR

HOST_PORT="$PORT"
BASE_URL="http://127.0.0.1:${PORT}"
CONTAINERS="$MAIN"

GREADER_USER="$USER_NAME"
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
  printf 'REFRESH_TIMEOUT=%q\n' "$REFRESH_TIMEOUT"
  printf 'LABEL=%q\n' "$LABEL"
} > "$STATE"

log "[$TARGET] prêt: base-url=http://127.0.0.1:${PORT} prefix=$PREFIX user=$USER_NAME refresh-timeout=${REFRESH_TIMEOUT}s"
log "[$TARGET] état écrit dans $STATE"

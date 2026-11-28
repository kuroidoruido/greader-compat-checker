#!/usr/bin/env bash
# up.sh — démarre Miniflux + Postgres en conteneurs jetables et initialise :
#   - Miniflux avec migrations auto, compte admin, POLLING_FREQUENCY=1 (min)
#   - activation de l'API GReader (credentials dédiés) via l'UI web de Miniflux
# Écrit le fichier d'état .state-<SUFFIX>.env lu par run.sh / down.sh.
set -euo pipefail
DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=../common.sh
. "$DIR/../common.sh"

require_cmd docker; require_cmd curl; require_cmd python3

TARGET=miniflux
SUFFIX="${SUFFIX:-$(rand_id)}"
APP_IMAGE="${MINIFLUX_IMAGE:-miniflux/miniflux:latest}"
DB_IMAGE="${POSTGRES_IMAGE:-postgres:14}"
NET="$(net_name "$TARGET" "$SUFFIX")"
DB="$(ctr_name "$TARGET" "$SUFFIX" db)"
MAIN="$(ctr_name "$TARGET" "$SUFFIX" app)"
PORT="$(free_port)"

DB_USER="miniflux"
DB_PASS="$(rand_secret)"
DB_NAME="miniflux"
ADMIN_USER="${GREADER_USER:-admin}"                       # compte web Miniflux
WEB_PASSWORD="${MINIFLUX_WEB_PASSWORD:-$(rand_secret)}"
GREADER_USER_NAME="${MINIFLUX_GREADER_USER:-greader}"     # username GReader (intégrations)
GREADER_PASS="${GREADER_PASSWORD:-$(rand_secret)}"        # password GReader (intégrations)
REFRESH_TIMEOUT="${REFRESH_TIMEOUT:-420}"   # polling 1 min => 3x60s + marge
LABEL="${LABEL:-Miniflux (miniflux/miniflux:latest)}"
PREFIX=""   # API GReader à la racine de Miniflux (préfixe vide)

log "[$TARGET] images: $APP_IMAGE + $DB_IMAGE, port_hôte=127.0.0.1:$PORT suffixe=$SUFFIX"

clean_residue "$TARGET" "$SUFFIX" app db

docker network create "$NET" >/dev/null

cleanup_on_error() {
  err "[$TARGET] échec du démarrage, nettoyage"
  docker rm -f "$MAIN" "$DB" >/dev/null 2>&1 || true
  docker network rm "$NET" >/dev/null 2>&1 || true
}
trap cleanup_on_error ERR

log "[$TARGET] docker run Postgres ($DB_IMAGE)"
docker run -d --name "$DB" --network "$NET" \
  -e POSTGRES_USER="$DB_USER" \
  -e POSTGRES_PASSWORD="$DB_PASS" \
  -e POSTGRES_DB="$DB_NAME" \
  -e TZ=UTC \
  "$DB_IMAGE" >/dev/null
wait_exec "$DB" 300 pg_isready -h 127.0.0.1 -p 5432 -U "$DB_USER" -d "$DB_NAME"  # -h 127.0.0.1: force le test en TCP (le socket unix répond avant le port TCP) || { docker logs "$DB" 2>&1 | tail -20 >&2; die "[$TARGET] Postgres ne démarre pas"; }

log "[$TARGET] docker run Miniflux ($APP_IMAGE, POLLING_FREQUENCY=1)"
docker run -d --name "$MAIN" --network "$NET" "${DOCKER_ADD_HOST[@]}" \
  -p "127.0.0.1:${PORT}:8080" \
  -e "DATABASE_URL=postgres://${DB_USER}:${DB_PASS}@${DB}:5432/${DB_NAME}?sslmode=disable" \
  -e RUN_MIGRATIONS=1 \
  -e CREATE_ADMIN=1 \
  -e "ADMIN_USERNAME=${ADMIN_USER}" \
  -e "ADMIN_PASSWORD=${WEB_PASSWORD}" \
  -e POLLING_FREQUENCY=1 \
  -e FETCHER_ALLOW_PRIVATE_NETWORKS=1 \
  -e TZ=UTC \
  "$APP_IMAGE" >/dev/null

log "[$TARGET] attente du healthcheck Miniflux..."
wait_http "http://127.0.0.1:${PORT}/healthcheck" 300 || { docker logs "$MAIN" 2>&1 | tail -20 >&2; die "[$TARGET] Miniflux ne répond pas sur le port $PORT"; }

BASE="http://127.0.0.1:${PORT}"
JAR="$(mktemp)"
trap 'rm -f "$JAR"' EXIT

# Login sur l'UI web (session cookie) — moyen propre de l'outil pour régler les intégrations.
csrf="$(curl -s -c "$JAR" "$BASE/" | grep -o 'name="csrf" value="[^"]*"' | head -1 | sed 's/.*value="//;s/"$//')"
[ -n "$csrf" ] || die "[$TARGET] impossible de lire le token CSRF de la page de login (/)"
curl -s -b "$JAR" -c "$JAR" -o /dev/null \
  --data-urlencode "csrf=$csrf" \
  --data-urlencode "username=$ADMIN_USER" \
  --data-urlencode "password=$WEB_PASSWORD" \
  "$BASE/login"

# Activation de l'API Google Reader (Settings > Integrations) : POST /integration.
log "[$TARGET] activation de l'API GReader (googlereader_username=$GREADER_USER_NAME)"
csrf="$(curl -s -b "$JAR" -c "$JAR" "$BASE/integrations" | grep -o 'name="csrf" value="[^"]*"' | head -1 | sed 's/.*value="//;s/"$//')"
[ -n "$csrf" ] || die "[$TARGET] impossible de lire le token CSRF de la page /integrations"
code="$(curl -s -b "$JAR" -c "$JAR" -o /dev/null -w '%{http_code}' \
  --data-urlencode "csrf=$csrf" \
  --data-urlencode "googlereader_enabled=1" \
  --data-urlencode "googlereader_username=$GREADER_USER_NAME" \
  --data-urlencode "googlereader_password=$GREADER_PASS" \
  --data-urlencode "linktaco_visibility=PUBLIC" \
  "$BASE/integration")"
# 303 = redirect de succès vers /integrations
[ "$code" = "303" ] || [ "$code" = "302" ] || [ "$code" = "200" ] || die "[$TARGET] POST /integration a répondu HTTP $code"

log "[$TARGET] vérification de l'API GReader ($PREFIX)"
wait_http "http://127.0.0.1:${PORT}/reader/api/0/token" 60 || { docker logs "$MAIN" 2>&1 | tail -20 >&2; die "[$TARGET] l'API GReader ne répond pas"; }

rm -f "$JAR"; trap - EXIT
trap cleanup_on_error ERR

HOST_PORT="$PORT"
BASE_URL="http://127.0.0.1:${PORT}"
CONTAINERS="$MAIN $DB"

GREADER_USER="$GREADER_USER_NAME"
GREADER_PASSWORD="$GREADER_PASS"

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

trap - ERR
log "[$TARGET] prêt: base-url=http://127.0.0.1:${PORT} prefix=$PREFIX user=$GREADER_USER_NAME refresh-timeout=${REFRESH_TIMEOUT}s"
log "[$TARGET] état écrit dans $STATE"

#!/usr/bin/env bash
# up.sh — démarre chyroc/greader + MySQL en conteneurs jetables et initialise :
#   - le compte admin est auto-enregistré au boot via ADMIN_USERNAME / ADMIN_PASSWORD
#   - refresh des flux toutes les 5 minutes (boucle interne, non configurable)
# Écrit le fichier d'état .state-<SUFFIX>.env lu par run.sh / down.sh.
set -euo pipefail
DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=../common.sh
. "$DIR/../common.sh"

require_cmd docker; require_cmd curl; require_cmd python3

TARGET=chyroc-greader
SUFFIX="${SUFFIX:-$(rand_id)}"
APP_IMAGE="${CHYROC_GREADER_IMAGE:-ghcr.io/chyroc/greader:latest}"
DB_IMAGE="${MYSQL_IMAGE:-mysql:8.0}"
NET="$(net_name "$TARGET" "$SUFFIX")"
DB="$(ctr_name "$TARGET" "$SUFFIX" db)"
MAIN="$(ctr_name "$TARGET" "$SUFFIX" app)"
PORT="$(free_port)"

DB_USER="greader"
DB_PASS="$(rand_secret)"
DB_NAME="greader"
ROOT_PASS="$(rand_secret)"
USER_NAME="${GREADER_USER:-admin}"               # compte admin = compte GReader
GREADER_PASS="${GREADER_PASSWORD:-$(rand_secret)}"
REFRESH_TIMEOUT="${REFRESH_TIMEOUT:-1200}"  # refresh interne 5 min (fixe) => 3x300s + marge
LABEL="${LABEL:-chyroc/greader (ghcr.io/chyroc/greader:latest)}"
PREFIX="/api/greader"

log "[$TARGET] images: $APP_IMAGE + $DB_IMAGE, port_hôte=127.0.0.1:$PORT suffixe=$SUFFIX"

clean_residue "$TARGET" "$SUFFIX" app db

docker network create "$NET" >/dev/null

cleanup_on_error() {
  err "[$TARGET] échec du démarrage, nettoyage"
  docker rm -f "$MAIN" "$DB" >/dev/null 2>&1 || true
  docker network rm "$NET" >/dev/null 2>&1 || true
}
trap cleanup_on_error ERR

log "[$TARGET] docker run MySQL ($DB_IMAGE)"
docker run -d --name "$DB" --network "$NET" \
  -e MYSQL_ROOT_PASSWORD="$ROOT_PASS" \
  -e "MYSQL_USER=${DB_USER}" \
  -e "MYSQL_PASSWORD=${DB_PASS}" \
  -e "MYSQL_DATABASE=${DB_NAME}" \
  -e TZ=UTC \
  "$DB_IMAGE" >/dev/null
wait_exec "$DB" 420 mysqladmin ping -h 127.0.0.1 -u root "-p$ROOT_PASS" --silent || { docker logs "$DB" 2>&1 | tail -20 >&2; die "[$TARGET] MySQL ne démarre pas"; }

SCHEMA_URL="${CHYROC_SCHEMA_URL:-https://raw.githubusercontent.com/chyroc/greader/master/mysql_backend/sql/all.sql}"
log "[$TARGET] application du schéma MySQL ($SCHEMA_URL)"
SCHEMA_FILE="$(mktemp)"
curl -fsSL "$SCHEMA_URL" -o "$SCHEMA_FILE"
docker exec -i "$DB" mysql -u"$DB_USER" "-p$DB_PASS" < "$SCHEMA_FILE"
rm -f "$SCHEMA_FILE"

log "[$TARGET] docker run chyroc/greader ($APP_IMAGE, admin auto-enregistré au boot)"
docker run -d --name "$MAIN" --network "$NET" "${DOCKER_ADD_HOST[@]}" \
  -p "127.0.0.1:${PORT}:8081" \
  -e "MYSQL_HOST=${DB}:3306" \
  -e "MYSQL_USERNAME=${DB_USER}" \
  -e "MYSQL_PASSWORD=${DB_PASS}" \
  -e "MYSQL_DATABASE=${DB_NAME}" \
  -e "ADMIN_USERNAME=${USER_NAME}" \
  -e "ADMIN_PASSWORD=${GREADER_PASS}" \
  -e TZ=UTC \
  "$APP_IMAGE" >/dev/null

log "[$TARGET] attente de la réponse HTTP (port 8081)..."
wait_http "http://127.0.0.1:${PORT}/" 300 || { docker logs "$MAIN" 2>&1 | tail -30 >&2; die "[$TARGET] greader ne répond pas sur le port $PORT"; }

log "[$TARGET] vérification de l'API GReader ($PREFIX)"
wait_http "http://127.0.0.1:${PORT}${PREFIX}/accounts/ClientLogin" 60 || { docker logs "$MAIN" 2>&1 | tail -20 >&2; die "[$TARGET] l'API GReader ne répond pas"; }

trap - ERR

HOST_PORT="$PORT"
BASE_URL="http://127.0.0.1:${PORT}"
CONTAINERS="$MAIN $DB"

GREADER_USER="$USER_NAME"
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

log "[$TARGET] prêt: base-url=http://127.0.0.1:${PORT} prefix=$PREFIX user=$USER_NAME refresh-timeout=${REFRESH_TIMEOUT}s"
log "[$TARGET] état écrit dans $STATE"

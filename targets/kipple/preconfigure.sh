#!/usr/bin/env bash
# preconfigure.sh — pré-configure Kipple AVANT le run du checker (moyen propre de
# l'outil, autorisé au script orchestrateur, pas au checker).
#
# Kipple bloque les fetchs vers les réseaux privés (SSRF) sauf si le feed a
# allow_private_net=true. Les fixtures sont servies par l'hôte (host.docker.internal
# = 172.17.0.1, privée) : on pré-crée donc les 3 feeds de fixtures via l'API web avec
# allow_private_net=true. La création déclenche une discovery (fetch immédiat de
# l'URL) : on sert temporairement les fixtures depuis ce script sur FIXTURE_PORT,
# puis on libère le port — le checker y fera tourner son propre serveur de fixtures.
# Le quickAdd GReader du checker retrouvera ensuite les feeds existants
# (idempotent, numResults=1).
#
# Env requis : SUFFIX (state du run), FIXTURE_HOST, FIXTURE_PORT.
set -euo pipefail
DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=../common.sh
. "$DIR/../common.sh"

require_cmd curl; require_cmd python3

# Charge le state du run (BASE_URL, GREADER_USER, WEB_PASSWORD, ...) — SUFFIX est exporté par run.sh.
# shellcheck disable=SC1090
. "$(state_file "$DIR" "${SUFFIX:?SUFFIX requis}")"

: "${BASE_URL:?BASE_URL requis}"
: "${GREADER_USER:?GREADER_USER requis}"
: "${WEB_PASSWORD:?WEB_PASSWORD requis}"
FIXTURE_HOST="${FIXTURE_HOST:-host.docker.internal}"
: "${FIXTURE_PORT:?FIXTURE_PORT requis}"

# --- 1. serveur de fixtures temporaire (les vrais contenus, générés ici) ---
TMPD="$(mktemp -d)"
python3 - "$TMPD" <<'PY'
import sys, os, time
d = sys.argv[1]
os.makedirs(os.path.join(d, "fixtures"), exist_ok=True)
BASE = 1_700_000_000
def rfc822(ts):
    import email.utils
    return email.utils.formatdate(ts, usegmt=True)
def iso(ts):
    import datetime
    return datetime.datetime.fromtimestamp(ts, datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
feeds = [("tech.xml", "rss", "Tech Fixture", 0), ("news.xml", "rss", "News Fixture", 100000), ("loose.atom", "atom", "Loose Atom Fixture", 200000)]
for name, fmt, title, off in feeds:
    key = name.split(".")[0]
    items = ""
    for i in range(1, 8):
        ts = BASE + off + i * 3600
        guid = f"urn:greader-compat-checker:{key}:{i}"
        t = f"{key} item {i:02} — fixture content {key}-{i}"
        link = f"https://fixture.invalid/{key}/{i}"
        body = f"<p>Body of {key} item {i:02}. Marker {key}-{i}-CONTENT.</p>"
        if fmt == "rss":
            items += f"<item><guid isPermaLink=\"false\">{guid}</guid><title>{t}</title><link>{link}</link><pubDate>{rfc822(ts)}</pubDate><description><![CDATA[{body}]]></description></item>\n"
        else:
            items += f"<entry><id>{guid}</id><title>{t}</title><link href=\"{link}\"/><published>{iso(ts)}</published><updated>{iso(ts)}</updated><content type=\"html\">{body}</content></entry>\n"
    if fmt == "rss":
        doc = f"<?xml version=\"1.0\" encoding=\"UTF-8\"?><rss version=\"2.0\"><channel><title>{title}</title><link>https://fixture.invalid/{key}</link><description>fixture</description>{items}</channel></rss>"
    else:
        doc = f"<?xml version=\"1.0\" encoding=\"utf-8\"?><feed xmlns=\"http://www.w3.org/2005/Atom\"><title>{title}</title><link href=\"https://fixture.invalid/{key}\"/><id>https://fixture.invalid/{key}</id><updated>{iso(BASE+off+7*3600)}</updated>{items}</feed>"
    open(os.path.join(d, "fixtures", name), "w").write(doc)
PY
python3 -m http.server "$FIXTURE_PORT" --bind 0.0.0.0 --directory "$TMPD" >/dev/null 2>&1 &
SRV=$!
cleanup_tmp() { kill "$SRV" 2>/dev/null || true; rm -rf "$TMPD"; }
trap cleanup_tmp EXIT
sleep 1

# --- 2. login API web ---
JAR="$(mktemp)"
HDRS=(-H "Origin: $BASE_URL" -H "X-Kipple-Client: web" -H 'Content-Type: application/json')
log "[kipple] preconfigure: login API web"
code="$(curl -s -c "$JAR" -o /dev/null -w '%{http_code}' "${HDRS[@]}" \
  -d "{\"username\":\"${GREADER_USER}\",\"password\":\"${WEB_PASSWORD}\"}" \
  "$BASE_URL/api/auth/login")"
[ "$code" = "200" ] || [ "$code" = "204" ] || die "[kipple] login preconfigure: HTTP $code"

# --- 3. créer les feeds avec allow_private_net=true ---
for path in /fixtures/tech.xml /fixtures/news.xml /fixtures/loose.atom; do
  url="http://${FIXTURE_HOST}:${FIXTURE_PORT}${path}"
  log "[kipple] preconfigure: création du feed $url (allow_private_net=true)"
  code="$(curl -s -b "$JAR" -c "$JAR" -o /dev/null -w '%{http_code}' "${HDRS[@]}" \
    -d "{\"url\":\"${url}\",\"allow_private_net\":true}" \
    "$BASE_URL/api/feeds")"
  case "$code" in
    200|201|409) ;;
    *) err "[kipple] POST /api/feeds $url -> HTTP $code" ;;
  esac
done
rm -f "$JAR"

# --- 4. libère le port pour le fixture server du checker ---
cleanup_tmp
trap - EXIT
log "[kipple] preconfigure terminé (feeds créés, port $FIXTURE_PORT libéré)"

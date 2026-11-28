#!/usr/bin/env bash
# common.sh — fonctions partagées par tous les orchestrateurs de cibles.
# Ce fichier ne contient AUCUNE connaissance d'une cible précise :
# toute la logique spécifique à un serveur vit dans targets/<nom>/.
#
# Convention : chaque orchestrateur reçoit un SUFFIX (unique par run, pour le
# parallélisme) et écrit un fichier d'état .state-<SUFFIX>.env dans son dossier,
# relu par run.sh et down.sh.

TARGETS_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$TARGETS_DIR/.." && pwd)"

log() { printf '[%s] %s\n' "$(date '+%Y-%m-%d %H:%M:%S')" "$*"; }
err() { printf '[%s] ERROR: %s\n' "$(date '+%Y-%m-%d %H:%M:%S')" "$*" >&2; }
die() { err "$*"; exit 1; }

require_cmd() { command -v "$1" >/dev/null 2>&1 || die "commande requise introuvable: $1"; }

# Port TCP libre choisi par l'OS (permet le parallélisme sans conflit).
free_port() {
  python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1]); s.close()'
}

# 10 caractères hex : assez unique, et assez court pour que les noms de
# conteneurs/réseaux (greader-<cible>-<suffix>-<role>) restent sous les 64
# caractères du hostname docker (résolution DNS du réseau dédié).
rand_id()     { python3 -c 'import secrets; print(secrets.token_hex(5))'; }
rand_secret() { python3 -c 'import secrets; print(secrets.token_urlsafe(18))'; }

# Attend qu'une URL réponde en HTTP (code != 000) pendant <timeout> secondes.
wait_http() {
  local url="$1" timeout="${2:-60}" interval="${3:-2}" elapsed=0 code
  while :; do
    code="$(curl -s -o /dev/null -w '%{http_code}' --max-time 5 "$url" 2>/dev/null || true)"
    if [ -n "$code" ] && [ "$code" != "000" ]; then return 0; fi
    sleep "$interval"; elapsed=$((elapsed + interval))
    if [ "$elapsed" -ge "$timeout" ]; then return 1; fi
  done
}

# Attend qu'un conteneur soit running (ou healthy s'il a un healthcheck).
wait_container() {
  local c="$1" timeout="${2:-180}" elapsed=0 status
  while :; do
    status="$(docker inspect -f '{{.State.Status}}' "$c" 2>/dev/null || true)"
    if [ "$status" = "running" ] || [ "$status" = "healthy" ]; then return 0; fi
    sleep 2; elapsed=$((elapsed + 2))
    if [ "$elapsed" -ge "$timeout" ]; then return 1; fi
  done
}

# Attend qu'une commande docker exec réussisse dans le conteneur (readiness
# applicatif des bases de données, fiable quand l'image n'a pas de healthcheck).
wait_exec() {
  local c="$1" timeout="${2:-300}"; shift 2
  local elapsed=0
  while :; do
    if docker exec "$c" "$@" >/dev/null 2>&1; then return 0; fi
    sleep 3; elapsed=$((elapsed + 3))
    if [ "$elapsed" -ge "$timeout" ]; then return 1; fi
  done
}

# Attend qu'un conteneur avec healthcheck soit healthy (sinon running suffit).
wait_healthy() {
  local c="$1" timeout="${2:-300}" elapsed=0 h
  while :; do
    h="$(docker inspect -f '{{if .State.Health}}{{.State.Health.Status}}{{else}}running{{end}}' "$c" 2>/dev/null || true)"
    if [ "$h" = "healthy" ] || [ "$h" = "running" ]; then return 0; fi
    sleep 3; elapsed=$((elapsed + 3))
    if [ "$elapsed" -ge "$timeout" ]; then return 1; fi
  done
}

# Nomsmage : réseau et conteneurs dédiés à un run d'une cible.
net_name() { printf 'greader-%s-%s' "$1" "$2"; }
ctr_name() { printf 'greader-%s-%s-%s' "$1" "$2" "$3"; }

# Nettoie un éventuel résidu d'un run précédent interrompu (même suffixe) :
# conteneurs <role>... et réseau. Ne touche à rien si un fichier d'état existe
# (un run actif avec ce suffixe est en cours).
clean_residue() {
  local target="$1" suffix="$2"; shift 2
  local dir; dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
  if [ -f "$(state_file "$dir/$target" "$suffix")" ]; then return 0; fi
  local role
  for role in "$@"; do
    docker rm -f "$(ctr_name "$target" "$suffix" "$role")" >/dev/null 2>&1 || true
  done
  docker network rm "$(net_name "$target" "$suffix")" >/dev/null 2>&1 || true
}

state_file() { printf '%s/.state-%s.env' "$1" "$2"; }

# Charge le fichier d'état d'un run. Usage: load_state <target_dir> <suffix>
load_state() {
  local f; f="$(state_file "$1" "$2")"
  [ -f "$f" ] || die "fichier d'état introuvable: $f (up.sh d'abord ?)"
  # shellcheck disable=SC1090
  . "$f"
}

# Les conteneurs cibles doivent pouvoir joindre l'hôte (serveur de fixtures
# du checker) via host.docker.internal.
DOCKER_ADD_HOST=(--add-host=host.docker.internal:host-gateway)

# Commande du checker, par ordre de priorité :
#   1. variable d'env CHECKER_CMD (surcharge, ex: tests sans le binaire Rust)
#   2. binaire release compilé dans le repo
#   3. cargo run --release (build à la volée)
checker_cmd_parts() {
  if [ -n "${CHECKER_CMD:-}" ]; then
    # shellcheck disable=SC2206
    CHECKER_CMD_PARTS=($CHECKER_CMD)
  elif [ -x "$REPO_ROOT/target/release/greader-compat-checker" ]; then
    CHECKER_CMD_PARTS=("$REPO_ROOT/target/release/greader-compat-checker")
  else
    CHECKER_CMD_PARTS=(cargo run --release --quiet --manifest-path "$REPO_ROOT/Cargo.toml" --)
  fi
}

# Lance greader-compat-checker contre une cible déjà démarrée et initialisée.
# Usage: run_checker <base_url> <prefix> <user> <password> <refresh_timeout> <label> <report_dir> <quick 0|1>
run_checker() {
  local base_url="$1" prefix="$2" user="$3" password="$4" refresh_timeout="$5" \
        label="$6" report_dir="$7" quick="$8"
  local fixture_host="${FIXTURE_HOST:-host.docker.internal}"
  checker_cmd_parts
  # Forme --opt=valeur partout : les secrets générés peuvent commencer par '-'
  local args=(--base-url="$base_url" --user="$user" --password="$password"
    --prefix="$prefix" --fixture-host="$fixture_host"
    --refresh-timeout="$refresh_timeout" --label="$label"
    --report-dir="$report_dir" --format=json,html,console)
  # FIXTURE_PORT=0 (défaut) => port aléatoire choisi par le checker ; sinon port fixé
  # (choisi par run.sh pour pouvoir pré-configurer la cible avant le run).
  if [ "${FIXTURE_PORT:-0}" != "0" ]; then args+=(--fixture-port="$FIXTURE_PORT"); fi
  if [ "$quick" = "1" ]; then args+=(--quick); fi
  # args supplémentaires pour le checker (ex: CHECKER_EXTRA_ARGS="--filter AUTH")
  if [ -n "${CHECKER_EXTRA_ARGS:-}" ]; then
    read -r -a EXTRA_ARGS <<< "$CHECKER_EXTRA_ARGS"
    args+=("${EXTRA_ARGS[@]}")
  fi
  log "checker: ${CHECKER_CMD_PARTS[*]} ${args[*]}"
  "${CHECKER_CMD_PARTS[@]}" "${args[@]}"
}

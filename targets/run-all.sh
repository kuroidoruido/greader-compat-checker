#!/usr/bin/env bash
# run-all.sh — lance les orchestrateurs de toutes les cibles en PARALLÈLE.
# Chaque cible est indépendante (conteneur jetable, réseau dédié, port hôte et port de
# fixture aléatoires) : aucune contention, seules les ressources machine comptent.
#
# Usage: targets/run-all.sh [--quick] [--jobs N] [--only <cible>[,<cible>...]]
#   --quick        mode rapide du checker (pas les règles "second refresh")
#   --jobs N       nombre max de cibles simultanées (défaut: toutes)
#   --only a,b     sous-ensemble de cibles (freshrss, miniflux, kipple, chyroc-greader)
#
# À la fin : résumé multi-cibles (une ligne par cible : score, échecs, warnings) +
# détection des règles en échec sur TOUTES les cibles ("probable suite-bug").
# Rapports détaillés : targets/<cible>/reports/ ; logs : targets/logs/<horodatage>/.
set -euo pipefail
DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=common.sh
. "$DIR/common.sh"

require_cmd docker; require_cmd python3

ALL_TARGETS=(freshrss miniflux kipple chyroc-greader)
QUICK="${QUICK:-0}"
JOBS=0
ONLY=""
while [ $# -gt 0 ]; do
  case "$1" in
    --quick) QUICK=1; shift ;;
    --jobs)  JOBS="${2:?--jobs requiert un nombre}"; shift 2 ;;
    --only)  ONLY="${2:?--only requiert une liste}"; shift 2 ;;
    *) die "arg inconnu: $1 (usage: run-all.sh [--quick] [--jobs N] [--only a,b])" ;;
  esac
done

SELECTED=()
if [ -n "$ONLY" ]; then
  IFS=',' read -r -a ONLY_ARR <<< "$ONLY"
  for t in "${ONLY_ARR[@]}"; do
    found=0
    for a in "${ALL_TARGETS[@]}"; do [ "$a" = "$t" ] && found=1; done
    [ "$found" = "1" ] || die "cible inconnue: $t (disponibles: ${ALL_TARGETS[*]})"
    SELECTED+=("$t")
  done
else
  SELECTED=("${ALL_TARGETS[@]}")
fi
[ "${#SELECTED[@]}" -gt 0 ] || die "aucune cible sélectionnée"
[ "$JOBS" -eq 0 ] && JOBS=${#SELECTED[@]}

STAMP="$(date '+%Y%m%d-%H%M%S')"
LOGS="$DIR/logs/$STAMP"
mkdir -p "$LOGS"
log "run-all: cibles=${SELECTED[*]} quick=$QUICK jobs=$JOBS logs=$LOGS"

run_one() {
  local t="$1" rc=0 suffix
  suffix="runall-${t}-$(rand_id)"
  echo "$suffix" > "$LOGS/$t.suffix"
  log "[$t] lancement (voir $LOGS/$t.log)"
  QUICK="$QUICK" SUFFIX="$suffix" "$DIR/$t/run.sh" > "$LOGS/$t.log" 2>&1 || rc=$?
  echo "$rc" > "$LOGS/$t.rc"
  log "[$t] terminé, exit code=$rc"
}

# Lance les cibles en parallèle avec au plus $JOBS simultanées.
for t in "${SELECTED[@]}"; do
  while [ "$(jobs -rp | wc -l)" -ge "$JOBS" ]; do wait -n || true; done
  run_one "$t" &
done
wait

# ---- Agrégation du résumé multi-cibles ----
log "agrégation des rapports..."
python3 - "$LOGS" "$DIR" "$STAMP" "$QUICK" "${SELECTED[@]}" <<'PY'
import json, os, sys, glob

logs, targets_dir, stamp, quick, *targets = sys.argv[1:]

def latest_report(t, logs):
    suffix_file = os.path.join(logs, t + ".suffix")
    if os.path.exists(suffix_file):
        suffix = open(suffix_file).read().strip()
        p = os.path.join(targets_dir, t, "reports", "*-%s" % suffix, "report.json")
        paths = glob.glob(p)
        if paths:
            return paths[0]
    return None

def collect_rules(doc):
    """Extrait récursivement les objets {rule_id, status} du report.json."""
    out = {}
    def walk(o):
        if isinstance(o, dict):
            rid, st = o.get("rule_id"), o.get("status")
            if isinstance(rid, str) and isinstance(st, str):
                out[rid] = st
            for v in o.values():
                walk(v)
        elif isinstance(o, list):
            for v in o:
                walk(v)
    walk(doc)
    return out

rows, all_rules = [], {}
for t in targets:
    rc_file = os.path.join(logs, t + ".rc")
    rc = open(rc_file).read().strip() if os.path.exists(rc_file) else "?"
    rep = latest_report(t, logs)
    if rep:
        doc = json.load(open(rep))
        rules = collect_rules(doc)
        counts = {}
        for st in rules.values():
            counts[st] = counts.get(st, 0) + 1
        denom = counts.get("pass", 0) + counts.get("warning", 0) + counts.get("fail", 0) + counts.get("error", 0)
        passed = counts.get("pass", 0)
        score = f"{100.0 * passed / denom:.0f}%" if denom else "n/a"
        rows.append((t, rc, score, counts.get("fail", 0) + counts.get("error", 0),
                     counts.get("warning", 0), counts.get("skip", 0), rep))
        all_rules[t] = {r for r, s in rules.items() if s in ("fail", "error")}
    else:
        rows.append((t, rc, "n/a", "-", "-", "-", "pas de report.json"))

print()
print(f"=== Résumé multi-cibles (run {stamp}, mode {'quick' if quick == '1' else 'full'}) ===")
print(f"{'cible':<16} {'exit':<6} {'score':<7} {'fail+err':<9} {'warnings':<9} {'skip':<6} rapport")
for t, rc, score, fe, w, s, rep in rows:
    print(f"{t:<16} {rc:<6} {score:<7} {fe:<9} {w:<9} {s:<6} {rep}")

# Règle en échec sur TOUTES les cibles => probable bug de la testsuite.
if all_rules and all(t in all_rules for t in targets):
    common = set.intersection(*all_rules.values())
    if common:
        print()
        print(f"!!! {len(common)} règle(s) en échec sur TOUTES les cibles : probable suite-bug :")
        for r in sorted(common):
            print(f"  - {r}")
print()
PY

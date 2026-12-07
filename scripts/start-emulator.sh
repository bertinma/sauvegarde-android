#!/bin/bash
# Démarre l'émulateur Android de test (« sauvegarde-test »), attend la fin
# du démarrage, puis affiche son numéro de série (ex. emulator-5554).
#
# Le numéro de série est la seule chose écrite sur la sortie standard :
#   SERIAL=$(scripts/start-emulator.sh --sans-fenetre)
# Tous les autres messages vont sur la sortie d'erreur.
#
# Voir docs/dev/emulateur.md.
set -euo pipefail

AVD="sauvegarde-test"
HEADLESS=0
WIPE=0
STOP=0
TIMEOUT=300

usage() {
  cat >&2 <<'EOF'
Usage : scripts/start-emulator.sh [options]

  --sans-fenetre, --headless   démarre sans fenêtre (ni son)
  --reinitialiser, --wipe      efface les données de l'émulateur avant de
                               démarrer (retour à un téléphone neuf)
  --arreter, --stop            arrête l'émulateur s'il tourne, puis quitte
  --avd NOM                    autre appareil virtuel (défaut : sauvegarde-test)
  --timeout SECONDES           attente maximale du démarrage (défaut : 300)
  -h, --help                   cette aide

Variables : ANDROID_HOME (défaut : ~/Library/Android/sdk).
EOF
}

while [ $# -gt 0 ]; do
  case "$1" in
    --sans-fenetre|--headless) HEADLESS=1 ;;
    --reinitialiser|--wipe) WIPE=1 ;;
    --arreter|--stop) STOP=1 ;;
    --avd) AVD="${2:?--avd demande un nom}"; shift ;;
    --timeout) TIMEOUT="${2:?--timeout demande un nombre}"; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "Option inconnue : $1" >&2; usage; exit 2 ;;
  esac
  shift
done

log() { printf '%s\n' "$*" >&2; }
die() { log "Erreur : $*"; exit 1; }

SDK="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Library/Android/sdk}}"
EMULATOR="$SDK/emulator/emulator"
ADB="$SDK/platform-tools/adb"
[ -x "$EMULATOR" ] || die "émulateur introuvable : $EMULATOR (voir docs/dev/emulateur.md)"
[ -x "$ADB" ] || die "adb introuvable : $ADB (voir docs/dev/emulateur.md)"
"$EMULATOR" -list-avds 2>/dev/null | grep -qx "$AVD" \
  || die "appareil virtuel « $AVD » introuvable (voir docs/dev/emulateur.md)"

"$ADB" start-server >/dev/null 2>&1 || die "impossible de démarrer le serveur adb"

# Numéro de série d'un émulateur déjà lancé avec cet AVD, s'il y en a un.
running_serial() {
  local s name
  for s in $("$ADB" devices | awk 'NR > 1 && $1 ~ /^emulator-/ { print $1 }'); do
    name=$("$ADB" -s "$s" emu avd name 2>/dev/null | head -n 1 | tr -d '\r') || true
    if [ "$name" = "$AVD" ]; then
      printf '%s\n' "$s"
      return 0
    fi
  done
  return 1
}

# Processus de l'émulateur pour cet AVD. Il peut encore exister quelques
# secondes après avoir disparu de « adb devices », le temps de s'arrêter.
emulator_running() { pgrep -f -- "qemu-system.* -avd $AVD( |\$)" >/dev/null 2>&1; }

if [ "$STOP" = 1 ]; then
  if SERIAL=$(running_serial); then
    log "Arrêt de ${SERIAL}…"
    "$ADB" -s "$SERIAL" emu kill >/dev/null 2>&1 || true
  elif ! emulator_running; then
    log "Aucun émulateur « $AVD » en marche."
    exit 0
  fi
  for _ in $(seq 1 60); do
    if ! running_serial >/dev/null && ! emulator_running; then
      log "Émulateur arrêté."
      exit 0
    fi
    sleep 1
  done
  die "l'émulateur « $AVD » ne s'est pas arrêté"
fi

wait_boot() {
  local serial="$1" pid="${2:-}" waited=0 state boot
  while [ "$waited" -lt "$TIMEOUT" ]; do
    if [ -n "$pid" ] && ! kill -0 "$pid" 2>/dev/null; then
      log "L'émulateur s'est arrêté pendant le démarrage. Fin du journal ($LOG) :"
      tail -n 30 "$LOG" >&2 || true
      exit 1
    fi
    state=$("$ADB" -s "$serial" get-state 2>/dev/null || true)
    if [ "$state" = "device" ]; then
      boot=$("$ADB" -s "$serial" shell getprop sys.boot_completed 2>/dev/null | tr -d '\r' || true)
      [ "$boot" = "1" ] && return 0
    fi
    sleep 2
    waited=$((waited + 2))
  done
  die "le démarrage dépasse ${TIMEOUT} s (journal : $LOG)"
}

LOG="${TMPDIR:-/tmp}/emulator-$AVD.log"

# Un émulateur de cet AVD qui démarre ou s'arrête encore : attendre qu'il
# apparaisse dans adb ou qu'il ait fini de s'arrêter (il garde ses ports).
for _ in $(seq 1 30); do
  running_serial >/dev/null || ! emulator_running || { sleep 1; continue; }
  break
done

if SERIAL=$(running_serial); then
  [ "$WIPE" = 1 ] && die "$SERIAL tourne déjà : arrête-le d'abord (--arreter) pour le réinitialiser"
  log "L'émulateur « $AVD » tourne déjà ($SERIAL)."
  wait_boot "$SERIAL"
  printf '%s\n' "$SERIAL"
  exit 0
fi

# Premier port pair libre : le numéro de série sera emulator-<port>.
PORT=""
for p in $(seq 5554 2 5584); do
  if ! "$ADB" devices | awk '{ print $1 }' | grep -qx "emulator-$p" \
     && ! nc -z 127.0.0.1 "$p" >/dev/null 2>&1 \
     && ! nc -z 127.0.0.1 $((p + 1)) >/dev/null 2>&1; then
    PORT="$p"
    break
  fi
done
[ -n "$PORT" ] || die "aucun port libre entre 5554 et 5584"
SERIAL="emulator-$PORT"

# -no-snapshot : démarrage à froid à chaque fois, et aucun instantané de
# plusieurs Go écrit sur le disque à l'arrêt.
ARGS=(-avd "$AVD" -port "$PORT" -no-snapshot -no-boot-anim -no-metrics)
[ "$HEADLESS" = 1 ] && ARGS+=(-no-window -no-audio)
[ "$WIPE" = 1 ] && ARGS+=(-wipe-data)

log "Démarrage de « $AVD » sur $SERIAL$([ "$HEADLESS" = 1 ] && echo ' (sans fenêtre)')…"
log "Journal de l'émulateur : $LOG"
nohup "$EMULATOR" "${ARGS[@]}" >"$LOG" 2>&1 </dev/null &
EMU_PID=$!
disown "$EMU_PID" 2>/dev/null || true

START=$(date +%s)
wait_boot "$SERIAL" "$EMU_PID"
log "Prêt en $(( $(date +%s) - START )) s."
printf '%s\n' "$SERIAL"

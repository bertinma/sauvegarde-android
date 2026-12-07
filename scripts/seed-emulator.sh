#!/bin/bash
# Remplit l'émulateur Android de test avec de faux fichiers qui exercent les
# règles de « Sauvegarde Android » : catégories, exclusions (.thumbnails,
# .trashed-*, .pending-*, Android/data, Android/obb), fichier de plus de 4 Go,
# noms interdits sous Windows, dates des photos.
#
# - Ne vise QUE l'émulateur : refuse tout numéro de série qui ne commence pas
#   par « emulator- » (et vérifie ro.kernel.qemu / ro.boot.qemu).
# - Idempotent : relancer le script réécrit les mêmes fichiers, aux mêmes
#   chemins, avec les mêmes dates. Le nombre de fichiers ne change pas.
# - --nettoyer supprime exactement les fichiers créés par ce script.
#
# Voir docs/dev/emulateur.md.
set -euo pipefail

CLEAN=0
SERIAL="${ANDROID_SERIAL:-}"

usage() {
  cat >&2 <<'EOF'
Usage : scripts/seed-emulator.sh [options]

  -s SERIAL              émulateur à remplir (défaut : le seul émulateur connecté,
                         ou $ANDROID_SERIAL). Doit commencer par « emulator- ».
  --nettoyer, --clean    supprime les fichiers créés par ce script, puis quitte
  -h, --help             cette aide

Variables : ANDROID_HOME (défaut : ~/Library/Android/sdk).
EOF
}

while [ $# -gt 0 ]; do
  case "$1" in
    -s) SERIAL="${2:?-s demande un numéro de série}"; shift ;;
    --nettoyer|--clean) CLEAN=1 ;;
    -h|--help) usage; exit 0 ;;
    *) echo "Option inconnue : $1" >&2; usage; exit 2 ;;
  esac
  shift
done

log() { printf '%s\n' "$*" >&2; }
die() { log "Erreur : $*"; exit 1; }

SDK="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Library/Android/sdk}}"
ADB="$SDK/platform-tools/adb"
[ -x "$ADB" ] || die "adb introuvable : $ADB (voir docs/dev/emulateur.md)"
command -v python3 >/dev/null || die "python3 introuvable"
command -v sips >/dev/null || die "sips introuvable (ce script est prévu pour macOS)"

"$ADB" start-server >/dev/null 2>&1 || die "impossible de démarrer le serveur adb"

# --- Choix de l'appareil : uniquement un émulateur ---------------------------
if [ -z "$SERIAL" ]; then
  SERIALS=$("$ADB" devices | awk 'NR > 1 && $2 == "device" && $1 ~ /^emulator-/ { print $1 }')
  N=$(printf '%s' "$SERIALS" | grep -c . || true)
  [ "$N" -eq 0 ] && die "aucun émulateur prêt. Lance d'abord scripts/start-emulator.sh"
  [ "$N" -gt 1 ] && die "plusieurs émulateurs connectés ($(echo $SERIALS)) : précise -s emulator-XXXX"
  SERIAL="$SERIALS"
fi

case "$SERIAL" in
  emulator-*) ;;
  *) die "refus : « $SERIAL » n'est pas un émulateur. Ce script ne touche jamais un vrai téléphone." ;;
esac

dev() { "$ADB" -s "$SERIAL" "$@"; }
devsh() { dev shell "$@" | tr -d '\r'; }

[ "$(dev get-state 2>/dev/null || true)" = "device" ] || die "$SERIAL n'est pas prêt (état : $(dev get-state 2>&1 || true))"
QEMU="$(devsh getprop ro.kernel.qemu)$(devsh getprop ro.boot.qemu)"
case "$QEMU" in
  *1*) ;;
  *) die "refus : $SERIAL ne se présente pas comme un émulateur (ro.kernel.qemu / ro.boot.qemu ≠ 1)" ;;
esac
[ "$(devsh getprop sys.boot_completed)" = "1" ] || die "$SERIAL n'a pas fini de démarrer. Réessaie dans un instant."
DEVICE_TZ=$(devsh getprop persist.sys.timezone)
DEVICE_TZ="${DEVICE_TZ:-UTC}"

STAGE=$(mktemp -d "${TMPDIR:-/tmp}/sauvegarde-seed.XXXXXX")
trap 'rm -rf "$STAGE"' EXIT
REMOTE=/data/local/tmp/sauvegarde-seed

# --- Génération des fichiers sur le Mac --------------------------------------
# Python (bibliothèque standard seulement) écrit dans $STAGE/payload :
#   - les contenus des fichiers (f001, f002…), noms simples ;
#   - seed.sh et clean.sh, exécutés sur l'émulateur : ils copient chaque
#     contenu vers son vrai nom (avec « : », « ? », emoji…) et fixent la date.
# Les PNG sont convertis en JPEG avec sips.
python3 -I - "$STAGE" "$REMOTE" "$DEVICE_TZ" <<'PY'
import colorsys, datetime, hashlib, os, shlex, struct, subprocess, sys, zipfile, zlib

stage, remote, device_tz = sys.argv[1], sys.argv[2], sys.argv[3]
payload = os.path.join(stage, "payload")
work = os.path.join(stage, "work")
os.makedirs(payload)
os.makedirs(work)

SD = "/sdcard/"
entries = []  # (nom du contenu, chemin relatif à /sdcard, date "AAAA-MM-JJ hh:mm:ss")


def add(rel, data, when):
    name = "f%03d" % (len(entries) + 1)
    with open(os.path.join(payload, name), "wb") as f:
        f.write(data)
    entries.append((name, rel, when))


# ---- Contenus ----------------------------------------------------------------
def png(i, w=160, h=120):
    """Petite image valide : dégradé de ciel + soleil, différente pour chaque i."""
    hue = (i * 0.137) % 1.0
    top = colorsys.hsv_to_rgb(hue, 0.45, 1.0)
    bottom = colorsys.hsv_to_rgb((hue + 0.12) % 1.0, 0.9, 0.55)
    cx, cy, r = 20 + (i * 37) % (w - 40), 15 + (i * 23) % (h // 2), 10 + i % 12
    rows = []
    for y in range(h):
        t = y / (h - 1)
        sky = bytes(int(255 * (a * (1 - t) + b * t)) for a, b in zip(top, bottom))
        row = bytearray(b"\x00")
        for x in range(w):
            row += b"\xff\xe0\x70" if (x - cx) ** 2 + (y - cy) ** 2 <= r * r else sky
        rows.append(bytes(row))

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    return (b"\x89PNG\r\n\x1a\n"
            + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(b"".join(rows), 9))
            + chunk(b"IEND", b""))


def jpeg(i):
    src, dst = os.path.join(work, "%d.png" % i), os.path.join(work, "%d.jpg" % i)
    with open(src, "wb") as f:
        f.write(png(i))
    subprocess.run(["sips", "-s", "format", "jpeg", "-s", "formatOptions", "80", src, "--out", dst],
                   check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    with open(dst, "rb") as f:
        return f.read()


def blob(tag, size, header=b""):
    """Octets pseudo-aléatoires mais identiques d'une exécution à l'autre."""
    out, n = bytearray(header), 0
    while len(out) < size:
        out += hashlib.sha256(("%s-%d" % (tag, n)).encode()).digest()
        n += 1
    return bytes(out[:size])


def pdf(lines):
    def esc(s):
        return s.replace("\\", "\\\\").replace("(", "\\(").replace(")", "\\)")
    text = "BT /F1 14 Tf 18 TL 50 790 Td " + "".join("(%s) Tj T* " % esc(l) for l in lines) + "ET"
    stream = text.encode("cp1252")
    objs = [
        b"<< /Type /Catalog /Pages 2 0 R >>",
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] "
        b"/Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>",
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
        b"<< /Length %d >>\nstream\n" % len(stream) + stream + b"\nendstream",
    ]
    out, offsets = bytearray(b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n"), []
    for n, body in enumerate(objs, 1):
        offsets.append(len(out))
        out += b"%d 0 obj\n" % n + body + b"\nendobj\n"
    xref = len(out)
    out += b"xref\n0 %d\n0000000000 65535 f \n" % (len(objs) + 1)
    out += b"".join(b"%010d 00000 n \n" % o for o in offsets)
    out += b"trailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n" % (len(objs) + 1, xref)
    return bytes(out)


def text(s):
    return s.encode("utf-8")


def zipped(files):
    path = os.path.join(work, "a.zip")
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as z:
        for name, data in files:
            z.writestr(zipfile.ZipInfo(name, date_time=(2025, 5, 1, 12, 0, 0)), data)
    with open(path, "rb") as f:
        return f.read()


MP4 = b"\x00\x00\x00\x20ftypisom\x00\x00\x02\x00isomiso2avc1mp41"
M4A = b"\x00\x00\x00\x1cftypM4A \x00\x00\x00\x00M4A isommp42"
MP3 = b"ID3\x04\x00\x00\x00\x00\x00\x00"
OGG = b"OggS\x00\x02"

# ---- Photos de l'appareil photo : 30 fichiers, dates étalées sur 2018-2026 ---
now = datetime.datetime(2026, 12, 1)
for i in range(30):
    d = datetime.datetime(2018 + i * 9 // 30, 1 + (i * 5) % 12, 1 + (i * 7) % 28,
                          8 + (i * 3) % 12, (i * 13) % 60, (i * 17) % 60)
    assert d < now, d
    stamp = d.strftime("%Y%m%d_%H%M%S")
    if i % 8 == 3:  # quelques PNG
        add("DCIM/Camera/IMG_%s.png" % stamp, png(i), str(d))
    else:
        add("DCIM/Camera/IMG_%s.jpg" % stamp, jpeg(i), str(d))

# ---- Fichiers que l'app doit exclure ----------------------------------------
add("DCIM/Camera/.trashed-1700000000-photo.jpg", jpeg(100), "2023-10-15 09:00:00")
add("DCIM/Camera/.pending-1700000000-VID_20231114_090000.mp4", blob("pending", 50_000, MP4), "2023-11-07 09:00:00")
for n in range(1, 4):
    add("DCIM/.thumbnails/170000000000%d.jpg" % n, jpeg(200 + n), "2024-01-0%d 10:00:00" % n)
add("Android/data/com.example/files/cache.bin", blob("data", 20_000), "2025-01-10 10:00:00")
add("Android/obb/com.example/main.1.com.example.obb", blob("obb", 20_000), "2025-01-10 10:00:00")

# ---- Autres médias ------------------------------------------------------------
add("Pictures/Screenshots/Screenshot_20250612-143012.png", png(300), "2025-06-12 14:30:12")
add("Pictures/Screenshots/Screenshot_20251103-091544.png", png(301), "2025-11-03 09:15:44")
add("Pictures/Screenshots/Screenshot_20260214-220730.png", png(302), "2026-02-14 22:07:30")
add("Movies/VID_20240715_180000.mp4", blob("vid1", 300_000, MP4), "2024-07-15 18:00:00")
add("Documents/facture-2025.pdf", pdf(["Facture n° 2025-042", "Montant : 42,00 €", "(document de test)"]), "2025-03-18 11:20:00")
add("Documents/notes.txt", text("Liste des choses à faire :\n- arroser les plantes\n- rappeler Mamie\n"), "2024-09-02 08:45:00")
add("Download/contacts.vcf", text(
    "BEGIN:VCARD\r\nVERSION:3.0\r\nN:Exemple;Jeanne;;;\r\nFN:Jeanne Exemple\r\n"
    "TEL;TYPE=CELL:+33 6 00 00 00 01\r\nEMAIL:jeanne@example.com\r\nEND:VCARD\r\n"
    "BEGIN:VCARD\r\nVERSION:3.0\r\nN:Test;Paul;;;\r\nFN:Paul Test\r\n"
    "TEL;TYPE=HOME:+33 1 00 00 00 02\r\nEND:VCARD\r\n"), "2025-10-20 19:30:00")
add("Download/billet-train.pdf", pdf(["Billet de train (test)", "Paris -> Lyon", "Voiture 12, place 34"]), "2025-07-01 07:05:00")
add("Download/photos-anniversaire.zip", zipped([("lisez-moi.txt", b"Archive de test\n"), ("gateau.png", png(400))]), "2025-05-01 12:00:00")
add("Music/chanson-demo.mp3", blob("mp3", 120_000, MP3), "2022-04-10 16:00:00")
add("Recordings/Enregistrement 2025-03-02 10-15.m4a", blob("m4a", 80_000, M4A), "2025-03-02 10:15:00")

# ---- Noms gênants (interdits ou piégeux sous Windows / exFAT) ---------------
add("Documents/Réunion 14:30.txt", text("Deux-points dans le nom.\n"), "2025-06-15 14:30:00")
add("Documents/Pourquoi ?.txt", text("Point d'interrogation dans le nom.\n"), "2025-06-15 14:31:00")
add("Documents/Compte-rendu final.", text("Point final dans le nom.\n"), "2025-06-15 14:32:00")
add("Documents/Fin avec points...", text("Plusieurs points finaux.\n"), "2025-06-15 14:33:00")
add("Documents/Liste de courses.txt ", text("Espace final dans le nom.\n"), "2025-06-15 14:34:00")
add('Documents/a<b>c|d*e"f.txt', text("Caractères < > | * \" dans le nom.\n"), "2025-06-15 14:35:00")
add("Documents/anti\\slash.txt", text("Barre oblique inversée dans le nom.\n"), "2025-06-15 14:36:00")
add("Documents/CON.txt", text("Nom réservé sous Windows.\n"), "2025-06-15 14:37:00")
add("Documents/nul", text("Nom réservé sous Windows, sans extension.\n"), "2025-06-15 14:38:00")
add("Documents/Dossier : été 2024./plage à Biarritz.jpg", jpeg(500), "2024-08-10 17:00:00")
add("Documents/Dossier avec espace final /note.txt", text("Le dossier finit par une espace.\n"), "2025-06-15 14:39:00")
add("Pictures/Vacances 🏖️ à Noël 🎄.jpg", jpeg(501), "2024-12-25 10:00:00")
add("Download/Émilie & François – reçu n°3.pdf", pdf(["Reçu n° 3 (test)"]), "2025-02-03 15:00:00")
add("Music/Chanson d'été — démo.mp3", blob("mp3b", 60_000, MP3), "2023-07-14 21:00:00")

# ---- WhatsApp ------------------------------------------------------------------
WA = "Android/media/com.whatsapp/WhatsApp/"
add(WA + "Media/WhatsApp Images/IMG-20260101-WA0001.jpg", jpeg(600), "2026-01-01 00:05:00")
add(WA + "Media/WhatsApp Images/IMG-20251224-WA0003.jpg", jpeg(601), "2025-12-24 19:00:00")
add(WA + "Media/WhatsApp Images/Sent/IMG-20251225-WA0004.jpg", jpeg(602), "2025-12-25 12:00:00")
add(WA + "Media/WhatsApp Video/VID-20251231-WA0002.mp4", blob("wavid", 200_000, MP4), "2025-12-31 23:59:00")
add(WA + "Media/WhatsApp Documents/Menu de Noël.pdf", pdf(["Menu de Noël (test)", "Bûche au chocolat"]), "2025-12-20 18:00:00")
add(WA + "Media/WhatsApp Voice Notes/202601/PTT-20260101-WA0005.opus", blob("ptt", 15_000, OGG), "2026-01-01 10:00:00")
add(WA + "Databases/msgstore.db.crypt14", blob("crypt14", 64_000), "2026-01-02 02:00:00")

# ---- Telegram ------------------------------------------------------------------
TG = "Android/media/org.telegram.messenger/Telegram/"
add(TG + "Telegram Images/518923_121.jpg", jpeg(700), "2025-09-09 09:09:09")
add(TG + "Telegram Video/4_5893214.mp4", blob("tgvid", 150_000, MP4), "2025-09-10 20:00:00")
add(TG + "Telegram Documents/horaires-bus.pdf", pdf(["Horaires de bus (test)"]), "2025-09-11 08:00:00")

# ---- Dossier hors de toute catégorie -------------------------------------------
add("MonAppli/notes.txt", text("Fichier d'une appli qui écrit à la racine.\n"), "2024-02-29 12:00:00")
add("MonAppli/sauvegarde.json", text('{"version": 1, "score": 1234}\n'), "2024-03-01 12:00:00")


# ---- Scripts exécutés sur l'émulateur ---------------------------------------
# Les dates sont l'heure locale de l'émulateur. On passe à touch un instant
# absolu (« -d @secondes ») : avec « touch -t », Android applique le décalage
# horaire du jour (hiver) aux dates d'été, d'où une heure d'écart.
try:
    from zoneinfo import ZoneInfo
    TZ = ZoneInfo(device_tz)
except Exception:
    print("Fuseau « %s » inconnu : dates en UTC." % device_tz, file=sys.stderr)
    TZ = datetime.timezone.utc


def touch_time(when):  # "2025-06-15 14:30:00" -> "@1749990600"
    d = datetime.datetime.strptime(when, "%Y-%m-%d %H:%M:%S").replace(tzinfo=TZ)
    return "@%d" % d.timestamp()


q = shlex.quote
BIG = "Movies/grosse-video.mp4"
# Depuis Android 11, /sdcard passe par FUSE (MediaProvider), qui refuse de
# CRÉER un fichier dont le chemin contient l'un de ces caractères (créer le
# dossier « a:b » est accepté, mais pas un fichier dedans). De tels fichiers
# existent pourtant sur de vrais
# téléphones (fichiers d'avant Android 11, écrits par le système…) et restent
# lisibles par adb. On les écrit donc en root, directement dans le stockage
# sous-jacent /data/media/0, avec le propriétaire et le contexte SELinux de
# leur dossier.
FUSE_REFUSE = set(':?<>|*"\\')
LOWER = "/data/media/0/"
seed, root, made = ["set -e"], ["set -e"], set()
for name, rel, when in entries:
    dst, parent = SD + rel, os.path.dirname(SD + rel)
    if parent not in made:
        made.add(parent)
        seed.append("mkdir -p %s" % q(parent))
    if FUSE_REFUSE & set(rel):
        low, lowp = q(LOWER + rel), q(os.path.dirname(LOWER + rel))
        root += ["cp %s %s" % (q(remote + "/" + name), low),
                 'chown "$(stat -c %%u:%%g %s)" %s' % (lowp, low),
                 'chcon "$(stat -c %%C %s)" %s' % (lowp, low),
                 "chmod 660 %s" % low,
                 "touch -d %s %s" % (touch_time(when), low)]
    else:
        seed.append("cp %s %s" % (q(remote + "/" + name), q(dst)))
        seed.append("touch -d %s %s" % (touch_time(when), q(dst)))
# FUSE garde en cache les attributs des fichiers et ne voit pas ce qui a été
# changé directement dans /data/media/0 (une date modifiée resterait ancienne
# pour adb). On vide ces caches.
root += ["sync", "echo 3 > /proc/sys/vm/drop_caches"]
# Plus de 4 Go, créé sur place : fichier creux, presque aucune place sur le disque.
seed += ["mkdir -p /sdcard/Movies",
         "truncate -s 4500M %s" % q(SD + BIG),
         "touch -d %s %s" % (touch_time("2024-08-15 16:00:00"), q(SD + BIG))]

# Nettoyage : ces fichiers, puis les dossiers devenus vides, sauf les dossiers
# standard d'Android.
keep = {"DCIM", "Pictures", "Movies", "Documents", "Download", "Music", "Recordings",
        "Android", "Android/media", "Android/data", "Android/obb"}
rels = [rel for _, rel, _ in entries] + [BIG]
dirs = set()
for rel in rels:
    d = os.path.dirname(rel)
    while d:
        if d not in keep:
            dirs.add(d)
        d = os.path.dirname(d)
clean = ["rm -f %s" % q(SD + rel) for rel in rels]
clean += ["rmdir %s 2>/dev/null || true" % q(SD + d)
          for d in sorted(dirs, key=lambda d: (-d.count("/"), d))]

for fname, lines in (("seed.sh", seed), ("root.sh", root), ("clean.sh", clean)):
    with open(os.path.join(payload, fname), "w", encoding="utf-8") as f:
        f.write("\n".join(lines) + "\n")
PY

EXPECTED=$(( $(ls "$STAGE/payload" | grep -c '^f[0-9]') + 1 ))
NROOT=$(grep -c '^cp ' "$STAGE/payload/root.sh" || true)

# adb root / unroot redémarrent adbd : l'émulateur disparaît d'adb quelques
# secondes. On attend qu'il revienne avec le bon utilisateur.
ROOTED_BY_US=0
adbd_as() { # adbd_as root|unroot
  local want=0 out
  [ "$1" = unroot ] && want=2000
  out=$(dev "$1" 2>&1) || true
  for _ in $(seq 1 30); do
    dev wait-for-device >/dev/null 2>&1 || true
    [ "$(devsh id -u 2>/dev/null)" = "$want" ] && return 0
    sleep 1
  done
  log "adb $1 : $out"
  return 1
}
cleanup() {
  [ "$ROOTED_BY_US" = 1 ] && adbd_as unroot || true
  dev shell rm -rf "$REMOTE" >/dev/null 2>&1 || true
  rm -rf "$STAGE"
}
trap cleanup EXIT

dev shell rm -rf "$REMOTE"
OUT=$(dev push "$STAGE/payload" "$REMOTE" 2>&1) || die "envoi des fichiers impossible : $OUT"
if [ "$CLEAN" = 1 ]; then
  log "Suppression des fichiers de test sur ${SERIAL}…"
  dev shell sh "$REMOTE/clean.sh"
else
  log "Écriture de $EXPECTED fichiers de test sur ${SERIAL}…"
  dev shell sh "$REMOTE/seed.sh" || die "l'écriture des fichiers a échoué"
  if [ "$NROOT" -gt 0 ]; then
    log "$NROOT fichiers aux noms refusés par Android (: ? < > | * \" \\) : écriture en root…"
    if [ "$(devsh id -u)" != 0 ]; then
      adbd_as root || die "adb root impossible : il faut une image « Google APIs » (sans Play Store)"
      ROOTED_BY_US=1
    fi
    dev shell sh "$REMOTE/root.sh" || die "l'écriture en root a échoué"
    if [ "$ROOTED_BY_US" = 1 ]; then
      adbd_as unroot || die "adb unroot impossible"
      ROOTED_BY_US=0
    fi
  fi
fi
dev shell rm -rf "$REMOTE"

# --- Résumé -------------------------------------------------------------------
# Attention : /sdcard est un lien symbolique, d'où la barre finale « /sdcard/ ».
COUNT=$(devsh 'find /sdcard/ -type f | wc -l' | tr -d ' ')
BYTES=$(devsh 'find /sdcard/ -type f -exec stat -c %s {} +' | awk '{ s += $1 } END { printf "%d", s }')
DU=$(devsh 'du -sh /sdcard/' | awk '{ print $1 }')
human() { awk -v b="$1" 'BEGIN { split("o Ko Mo Go To", u, " "); i = 1; while (b >= 1024 && i < 5) { b /= 1024; i++ } printf (i == 1 ? "%d %s" : "%.2f %s"), b, u[i] }'; }

echo
echo "Émulateur : $SERIAL"
[ "$CLEAN" = 1 ] || echo "Fichiers écrits par ce script : $EXPECTED"
echo "Fichiers dans /sdcard (find /sdcard/ -type f | wc -l) : $COUNT"
echo "Taille totale des fichiers : $(human "$BYTES") ($BYTES octets)"
echo "Place réellement occupée (du -sh /sdcard/) : $DU"
if [ "$CLEAN" = 0 ]; then
  echo "Fichier de plus de 4 Go : $(devsh 'ls -l /sdcard/Movies/grosse-video.mp4')"
fi
echo
echo "Fichiers par dossier :"
devsh 'find /sdcard/ -type f' | awk -F/ '{
  d = $3; if (d == "Android" && NF > 6) d = $3 "/" $4 "/" $5; else if (d == "Android") d = $3 "/" $4
  if (NF == 3) d = "(racine)"
  n[d]++ } END { for (d in n) printf "  %4d  %s\n", n[d], d }' | sort -k2

#!/usr/bin/env bash
# Refait toutes les icônes de src-tauri/icons à partir de docs/logo/*.svg.
# Sur Mac seulement (iconutil), avec ImageMagick : brew install imagemagick
set -euo pipefail
cd "$(dirname "$0")/.."

icons=src-tauri/icons
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# rendu TAILLE CORPS : le logo sur CORPS pixels, centré dans une image de TAILLE pixels.
# À 16 px, les deux téléphones se confondent : on prend la version simplifiée.
rendu() {
  local svg=docs/logo/logo.svg
  if [ "$1" = 16 ]; then svg=docs/logo/logo-petit.svg; fi
  npx tauri icon "$svg" -o "$tmp" -p "$2" >/dev/null
  magick "$tmp/$2x$2.png" -background none -gravity center -extent "$1x$1" "PNG32:$tmp/$1-$2.png"
}

# Les PNG, sans ce que l'app n'utilise pas (icônes de téléphone, 64 px).
npx tauri icon docs/logo/logo.svg -o "$icons" >/dev/null
rm -rf "$icons/android" "$icons/ios" "$icons/64x64.png"

# Windows : 32 px en premier, c'est l'image que Tauri prend pour la fenêtre.
for n in 16 24 32 48 64 256; do rendu "$n" "$n"; done
magick "$tmp"/{32-32,16-16,24-24,48-48,64-64,256-256}.png "$icons/icon.ico"

# Mac : la marge de la grille d'Apple (824 px sur 1024) à partir de 64 px. En dessous, pas de
# marge : macOS 26 et suivants mettraient sinon l'icône dans un carré gris.
jeu=$tmp/icon.iconset
mkdir "$jeu"
rendu 64 52; rendu 128 104; rendu 256 206; rendu 512 412; rendu 1024 824
cp "$tmp/16-16.png" "$jeu/icon_16x16.png"
cp "$tmp/32-32.png" "$jeu/icon_16x16@2x.png"
cp "$tmp/32-32.png" "$jeu/icon_32x32.png"
cp "$tmp/64-52.png" "$jeu/icon_32x32@2x.png"
cp "$tmp/128-104.png" "$jeu/icon_128x128.png"
cp "$tmp/256-206.png" "$jeu/icon_128x128@2x.png"
cp "$tmp/256-206.png" "$jeu/icon_256x256.png"
cp "$tmp/512-412.png" "$jeu/icon_256x256@2x.png"
cp "$tmp/512-412.png" "$jeu/icon_512x512.png"
cp "$tmp/1024-824.png" "$jeu/icon_512x512@2x.png"
iconutil -c icns "$jeu" -o "$icons/icon.icns"

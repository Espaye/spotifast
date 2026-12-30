#!/usr/bin/env bash
# shoot-titles.sh BINARY OUTDIR: a playlist sorted by Title and a library sorted by Name
set -u
bin=$1 out=$2; mkdir -p "$out"
shot() { # NAME SIZE SHOW [LANGUAGE]
  local home; home=$(mktemp -d)
  XDG_CONFIG_HOME=$home/config XDG_DATA_HOME=$home/data XDG_STATE_HOME=$home/state XDG_CACHE_HOME=$home/cache \
    timeout 120 xvfb-run -a -s "-screen 0 1920x1200x24" "$bin" --demo --demo-page playlist:pl1 --demo-size $2 \
    --demo-language ${4:-en} --demo-show $3 --demo-shot "$out/$1-$2-${3##*,}.png" || echo "FAILED $1 $2 $3"
}
for theme in dark light; do
  shot title-compact 1280x800 title-rows,title-sort,$theme &
  shot title-spanish 1280x800 title-rows,title-sort,$theme es &
  wait
  shot title-roomy 1280x1000 title-sort,$theme &
  shot title-short 800x600 title-sort-short,$theme &
  wait
done
ls -la "$out"; test "$(ls "$out" | wc -l)" = 8

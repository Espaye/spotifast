#!/usr/bin/env bash
# shoot-titles.sh BINARY OUTDIR: a playlist sorted by Title and a library sorted by Name
set -u
bin=$1 out=$2; mkdir -p "$out"
# The pointer starts mid-screen: a large screen keeps it off the window.
shot() { # NAME SIZE SHOW [LANGUAGE]
  local home; home=$(mktemp -d)
  XDG_CONFIG_HOME=$home/config XDG_DATA_HOME=$home/data XDG_STATE_HOME=$home/state XDG_CACHE_HOME=$home/cache \
    timeout 120 xvfb-run -a -s "-screen 0 2800x2400x24" "$bin" --demo --demo-page playlist:pl1 --demo-size $2 \
    --demo-language ${4:-en} --demo-show $3 --demo-shot "$out/$1-$2-${3##*,}.png" || echo "FAILED $1 $2 $3"
}
for theme in dark light; do
  shot title-all 1280x1000 title-rows,title-sort,$theme &
  shot title-narrow 800x600 title-rows,title-sort-short,$theme &
  wait
done
shot title-spanish 1280x1000 title-rows,title-sort,dark es
ls -la "$out"; test "$(ls "$out" | wc -l)" = 5

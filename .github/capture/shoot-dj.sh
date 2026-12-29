#!/usr/bin/env bash
# shoot-dj.sh BINARY OUTDIR: DJ playing, talking and with the queue open
set -u
bin=$1 out=$2; mkdir -p "$out"; failed=0
for size in 800x600 1280x800; do for theme in dark light; do for show in dj dj-talking dj,queue; do
  home=$(mktemp -d); surfaces=$show; [ $theme = light ] && surfaces=$show,light
  XDG_CONFIG_HOME=$home/config XDG_DATA_HOME=$home/data XDG_STATE_HOME=$home/state XDG_CACHE_HOME=$home/cache \
    timeout 120 xvfb-run -a -s "-screen 0 1920x1200x24" "$bin" --demo --demo-page home --demo-size $size \
    --demo-show $surfaces --demo-shot "$out/${show/,/-}-$size-$theme.png" || { echo "FAILED $show $size $theme"; failed=1; }
done; done; done
ls -la "$out"; exit $failed

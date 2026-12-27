#!/usr/bin/env bash
# shoot-dec27.sh BINARY OUTDIR SCRIPTS_DIR WHAT...: cards, spinner, lyrics, picker
set -u
bin=$1 out=$2 here=$3; shift 3
mkdir -p "$out"
for what in "$@"; do
  case $what in
    cards) for size in 1280x800 860x640; do for theme in dark light; do
      python3 -I "$here/record-steps.py" "$bin" "$out" cards $size $theme; done; done ;;
    spinner) for theme in dark light; do for size in 1280x800 860x640; do
        CAPTURE_ANSWER_MS=250 python3 -I "$here/record-steps.py" "$bin" "$out" presses $size $theme; done
      CAPTURE_ANSWER_MS=2500 python3 -I "$here/record-steps.py" "$bin" "$out" slow 1280x800 $theme; done ;;
    lyrics) for size in 1280x800 860x640; do for theme in dark light; do for show in lyrics lyrics-fullscreen-view; do
      home=$(mktemp -d); surfaces=$show; [ $theme = light ] && surfaces=$show,light
      XDG_CONFIG_HOME=$home/config XDG_DATA_HOME=$home/data XDG_STATE_HOME=$home/state XDG_CACHE_HOME=$home/cache \
        timeout 120 xvfb-run -a -s "-screen 0 1920x1200x24" "$bin" --demo-page playlist:pl0 --demo-size $size \
        --demo-show $surfaces --demo-shot "$out/$show-$size-$theme.png"; done; done; done ;;
    picker) DRAW_MOUSE=0 bash "$here/shoot-live.sh" "$bin" "$out" "$here/live-picker.txt" ;;
  esac
done
ls -la "$out"

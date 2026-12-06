#!/usr/bin/env bash
# shoot-queue-toggle.sh BINARY OUTDIR
# Records the live demo in full screen lyrics under Xvfb :77 while Q opens
# and closes the queue column four times, 3 s apart, per size and theme.
# Each recording starts 1 s before the first press, so the presses fall at
# 1, 4, 7 and 10 s. The pointer stays still in a corner, so the player bar
# and header stay hidden.
set -u
bin=$1 out=$2
mkdir -p "$out"
failed=0
Xvfb :77 -screen 0 1920x1200x24 &
xvfb=$!
sleep 2
for size in 1280x800 800x600; do
  for theme in dark light; do
    home=$(mktemp -d)
    surfaces=lyrics-fullscreen-view
    [ "$theme" = light ] && surfaces="$surfaces,light"
    XDG_CONFIG_HOME=$home/config XDG_DATA_HOME=$home/data XDG_STATE_HOME=$home/state \
      XDG_CACHE_HOME=$home/cache DISPLAY=:77 timeout 60 "$bin" --demo --demo-page home \
      --demo-size "$size" --demo-show "$surfaces" </dev/null &
    app=$!
    sleep 2
    # Keys go to the window under the pointer when nothing holds the focus;
    # focus it as well where xdotool can.
    DISPLAY=:77 xdotool mousemove 5 5
    DISPLAY=:77 xdotool search --onlyvisible --name Spotifast windowfocus 2>/dev/null || true
    sleep 8
    ffmpeg -loglevel error -y -f x11grab -draw_mouse 0 -framerate 30 -video_size "$size" -i :77 \
      -t 13 -c:v libx264 -preset veryfast -crf 18 -pix_fmt yuv420p "$out/toggle-$size-$theme.mp4" &
    rec=$!
    sleep 1
    for _ in 1 2 3 4; do
      DISPLAY=:77 xdotool key q || { echo "FAILED key $size $theme"; failed=1; }
      sleep 3
    done
    wait $rec || { echo "FAILED record $size $theme"; failed=1; }
    kill $app 2>/dev/null
    wait $app 2>/dev/null
  done
done
kill $xvfb
ls -la "$out"
exit $failed

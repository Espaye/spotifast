#!/usr/bin/env bash
# shoot-queue-toggle.sh BINARY OUTDIR
# Records the live demo in full screen lyrics under Xvfb :77 while the
# player bar's queue button opens and closes the queue column four times,
# 3 s apart, per size and theme. Keys sent by xdotool never reach the window
# under Xvfb, so the button is clicked. Each recording starts 1 s before the
# first click, so the clicks fall at 1, 4, 7 and 10 s. Between clicks the
# pointer rests in a corner.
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
    # The queue button on the player bar's right-hand row.
    if [ "$size" = 1280x800 ]; then bx=1038 by=756; else bx=559 by=556; fi
    sleep 0.2
    for _ in 1 2 3 4; do
      DISPLAY=:77 xdotool mousemove $((bx + 3)) "$by" sleep 0.4 mousemove "$bx" "$by" sleep 0.4 click 1         || { echo "FAILED click $size $theme"; failed=1; }
      sleep 0.4
      DISPLAY=:77 xdotool mousemove 5 5
      sleep 1.8
    done
    wait $rec || { echo "FAILED record $size $theme"; failed=1; }
    kill $app 2>/dev/null
    wait $app 2>/dev/null
  done
done
kill $xvfb
ls -la "$out"
exit $failed

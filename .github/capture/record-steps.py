"""Record the live demo under Xvfb while the pointer plays a scene.

Usage: python3 record-steps.py BINARY OUTDIR SCENE WIDTHxHEIGHT THEME

Scenes: cards (a row of cards dragged), presses (play, pause, a song and
Next, answered after CAPTURE_ANSWER_MS), slow (one song, slow answer)."""
import os
import subprocess
import sys
import tempfile
import time

binary, out, scene, size, theme = sys.argv[1:6]
width, height = map(int, size.split("x"))
DISPLAY = ":%d" % (80 + os.getpid() % 900)
row = 465 if height >= 800 else 505
bar = height - 52
middle = (640, bar) if width == 1280 else (430, bar)
after = (683, bar) if width == 1280 else (473, bar)


def drag(points, seconds):
    """Pointer moves through `points`, 60 a second."""
    steps = []
    for (x0, y0), (x1, y1) in zip(points, points[1:]):
        count = max(1, int(seconds * 60 / (len(points) - 1)))
        for n in range(1, count + 1):
            steps += ["mousemove", str(round(x0 + (x1 - x0) * n / count)),
                      str(round(y0 + (y1 - y0) * n / count)), "sleep", "0.013"]
    return steps


def pull(start, end, seconds, hold=0.0):
    return (["mousemove", str(start), str(row), "sleep", "0.5", "mousedown", "1", "sleep", "0.05"]
            + drag([(start, row), (end, row)], seconds)
            + ["sleep", str(hold), "mouseup", "1", "sleep", "1.4"])


right, left = width - 90, 330
SCENES = {
    "cards": ("home", 13, pull(right, right - 420, 0.6) + pull(right, left, 0.45)
              + pull(right, left, 0.8, 0.4) + pull(left, right, 0.45) + pull(left, right, 0.8, 0.4)),
    "presses": ("playlist:pl1", 13, [
        "mousemove", str(middle[0]), str(middle[1]), "sleep", "1", "click", "1", "sleep", "1.4",
        "click", "1", "sleep", "1.4",
        "mousemove", "450", "522", "sleep", "0.4", "click", "--repeat", "2", "--delay", "90", "1",
        "sleep", "1.6", "mousemove", str(after[0]), str(after[1]), "sleep", "0.3", "click", "1",
        "sleep", "1.4", "click", "1", "sleep", "1.4"]),
    "slow": ("playlist:pl1", 7, [
        "mousemove", "450", "522", "sleep", "0.6", "click", "--repeat", "2", "--delay", "90", "1",
        "sleep", "4.5"]),
}
page, length, steps = SCENES[scene]
os.makedirs(out, exist_ok=True)
server = subprocess.Popen(["Xvfb", DISPLAY, "-screen", "0", "%sx24" % size])
time.sleep(2)
home = tempfile.mkdtemp()
env = dict(os.environ, DISPLAY=DISPLAY, **{
    "XDG_%s_HOME" % kind.upper(): os.path.join(home, kind) for kind in ("config", "data", "state", "cache")})
args = [binary, "--demo", "--demo-page", page, "--demo-size", size]
if theme == "light":
    args += ["--demo-show", "light"]
app = subprocess.Popen(args, env=env, stdin=subprocess.DEVNULL)
time.sleep(8)
subprocess.run(["xdotool", "mousemove", "5", "5"], env=env, check=True)
name = os.path.join(out, "%s-%s-%s.mp4" % (scene, size, theme))
grab = subprocess.Popen(["ffmpeg", "-loglevel", "error", "-y", "-f", "x11grab", "-draw_mouse", "1",
                         "-video_size", size, "-framerate", "30", "-i", DISPLAY, "-t", str(length),
                         "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "20", name],
                        stdin=subprocess.DEVNULL)
time.sleep(1)
subprocess.run(["xdotool"] + steps, env=env, check=True)
grab.wait()
app.terminate()
app.wait()
server.terminate()
print(name, os.path.getsize(name))

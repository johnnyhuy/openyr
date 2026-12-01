"""Capture the loading cursor after a match reads a different optional sheet."""
import ctypes as c
import ctypes.util
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import signal
import subprocess
import time

out = Path(".tmp/loading-cursor-live")
out.mkdir()
install = out / "private-install"
install.mkdir()
for path in Path("/workspace/game-data/RA2").iterdir():
    if path.is_file() and path.suffix.lower() in (".mix", ".mmx", ".map"):
        try:
            os.link(path, install / path.name)
        except OSError:
            shutil.copyfile(path, install / path.name)
assert (install / "ra2md.mix").is_file()
receipt = Path(".tmp/loading-cursor-build/receipt.json")
env = dict(os.environ, DISPLAY=":163", OPENYR_GAMEDIR=str(install.resolve()),
           XDG_CACHE_HOME=str(out / "cache"))
x = c.CDLL(ctypes.util.find_library("X11"))
xt = c.CDLL(ctypes.util.find_library("Xtst"))
x.XOpenDisplay.argtypes = [c.c_char_p]
x.XOpenDisplay.restype = c.c_void_p
x.XSetInputFocus.argtypes = [c.c_void_p, c.c_ulong, c.c_int, c.c_ulong]
x.XFlush.argtypes = [c.c_void_p]
x.XCloseDisplay.argtypes = [c.c_void_p]
x.XStringToKeysym.argtypes = [c.c_char_p]
x.XStringToKeysym.restype = c.c_ulong
x.XKeysymToKeycode.argtypes = [c.c_void_p, c.c_ulong]
x.XKeysymToKeycode.restype = c.c_ubyte
xt.XTestFakeMotionEvent.argtypes = [c.c_void_p, c.c_int, c.c_int, c.c_int, c.c_ulong]
xt.XTestFakeButtonEvent.argtypes = [c.c_void_p, c.c_uint, c.c_int, c.c_ulong]
xt.XTestFakeKeyEvent.argtypes = [c.c_void_p, c.c_uint, c.c_int, c.c_ulong]

def run(*args, **kwargs):
    return subprocess.run(args, env=env, check=True, timeout=10, **kwargs)

def move(px, py):
    assert xt.XTestFakeMotionEvent(display, 0, px, py, 0)
    x.XFlush(display)

def click(px, py):
    move(px, py)
    assert xt.XTestFakeButtonEvent(display, 1, True, 0)
    assert xt.XTestFakeButtonEvent(display, 1, False, 0)
    x.XFlush(display)

def key(name):
    code = x.XKeysymToKeycode(display, x.XStringToKeysym(name.encode()))
    assert code
    assert xt.XTestFakeKeyEvent(display, code, True, 0)
    assert xt.XTestFakeKeyEvent(display, code, False, 0)
    x.XFlush(display)

def snapshot(name):
    assert native.poll() is None, "OpenYR exited"
    path = out / f"{name}.png"
    run("import", "-window", hex(win), str(path))
    assert run("identify", "-format", "%wx%h", str(path), capture_output=True).stdout == b"1280x800"
    return path

server = native = display = None
try:
    server = subprocess.Popen(
        ["/usr/lib/xorg/Xorg", env["DISPLAY"], "-config", str(Path(".tmp/cursor-xorg.conf").resolve()),
         "-logfile", str(out.resolve() / "xorg-detail.log"), "-noreset", "-nolisten", "tcp", "-ac"],
        env=env, stdout=(out / "xorg.log").open("w"), stderr=subprocess.STDOUT,
    )
    for _ in range(70):
        assert server.poll() is None, "Xorg exited"
        display = x.XOpenDisplay(env["DISPLAY"].encode())
        if display:
            break
        time.sleep(0.1)
    assert display, "Xorg did not respond"
    native = subprocess.Popen(
        ["python3", "scripts/proof_build.py", "run", "--receipt", str(receipt)],
        env=env, stdout=(out / "native.log").open("w"), stderr=subprocess.STDOUT,
        start_new_session=True,
    )
    for _ in range(300):
        assert native.poll() is None, "OpenYR exited on startup"
        tree = run("xwininfo", "-root", "-tree", capture_output=True).stdout.decode()
        match = re.search(r'(0x[0-9a-f]+) "OpenYR', tree)
        if match and "native main menu ready" in (out / "native.log").read_text():
            break
        time.sleep(0.1)
    else:
        raise RuntimeError("OpenYR did not enter the Main Menu")
    win = int(match[1], 16)
    x.XSetInputFocus(display, win, 2, 0)
    x.XFlush(display)
    # Initial art is already cached. Only later sessions see this loose file.
    (install / "MOUSE.SHA").write_bytes(b"authored invalid optional cursor fixture")
    time.sleep(0.7)
    click(962, 320)
    time.sleep(0.5)
    click(962, 404)
    time.sleep(3)
    click(962, 362)
    time.sleep(5)
    assert "cursor art unavailable" in (out / "native.log").read_text(), "match did not read the override"
    key("Escape")
    time.sleep(0.5)
    click(1020, 355)
    time.sleep(0.4)
    snapshot("01-abort-before-restart")
    recording = out / "transition.mkv"
    video = subprocess.Popen(
        ["ffmpeg", "-hide_banner", "-loglevel", "warning", "-f", "x11grab",
         "-draw_mouse", "0", "-framerate", "60", "-video_size", "1280x800",
         "-i", env["DISPLAY"] + ".0+0,0", "-t", "2.5", "-c:v", "libx264rgb",
         "-preset", "ultrafast", "-crf", "0", str(recording)],
        env=env, stdout=(out / "ffmpeg.log").open("w"), stderr=subprocess.STDOUT,
    )
    time.sleep(0.6)
    assert video.poll() is None, "live recording exited"
    click(1020, 282)
    move(45, 50)
    assert video.wait(timeout=12) == 0, "live recording failed"
    # The captured software cursor sits in an otherwise black loading margin.
    width, height = 100, 93
    raw = run("ffmpeg", "-v", "error", "-i", str(recording), "-vf",
              f"crop={width}:{height}:0:0", "-pix_fmt", "rgb24",
              "-threads", "1", "-f", "rawvideo", "pipe:1", capture_output=True).stdout
    stride = width * height * 3
    for index in range(len(raw) // stride):
        data = memoryview(raw)[index * stride:(index + 1) * stride]
        region = [data[(y * width + x) * 3:(y * width + x + 1) * 3]
                  for y in range(50, 93) for x in range(45, 100)]
        nonblack = sum(any(pixel) for pixel in region)
        outside = b"".join(data[(y * width) * 3:(y * width + 30) * 3]
                           for y in range(0, 93))
        if 20 < nonblack < 500 and not any(outside):
            break
    else:
        raise RuntimeError("battle loading software cursor was not captured")
    path = out / "02-battle-loading-cursor.png"
    run("ffmpeg", "-v", "error", "-i", str(recording), "-vf",
        rf"select=eq(n\,{index})", "-frames:v", "1", "-threads", "1", str(path))
    seconds = index / 60
    snapshot("03-restarted-match")
    log = (out / "native.log").read_text()
    report = {
        "build": json.loads(receipt.read_text()),
        "platform": "Linux Xorg live Winit window with XTest input",
        "cursor_test": "valid loading cache, invalid loose cursor presented to the match",
        "seconds_into_recording": round(seconds, 3),
        "nonblack_software_cursor_pixels": nonblack,
        "cursor_override_diagnostics": log.count("cursor art unavailable"),
        "image": path.name,
        "size": path.stat().st_size,
        "sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
    }
    assert report["cursor_override_diagnostics"] >= 2
    (out / "receipt.json").write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps(report, indent=2), flush=True)
finally:
    if display:
        x.XCloseDisplay(display)
    if native and native.poll() is None:
        os.killpg(native.pid, signal.SIGTERM)
        native.wait(timeout=10)
    if server and server.poll() is None:
        server.terminate()
        server.wait(timeout=10)

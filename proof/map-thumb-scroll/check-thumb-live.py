"""Drive the verified OpenYR build with task-local X11 pointer events."""
import ctypes as c
import ctypes.util
import hashlib
import json
import os
from pathlib import Path
import re
import signal
import subprocess
import time

repo = Path.cwd()
out = repo / ".tmp/thumb-live"
out.mkdir()
receipt = repo / ".tmp/thumb-build/receipt.json"
env = dict(
    os.environ,
    DISPLAY=":159",
    OPENYR_GAMEDIR="/workspace/game-data/RA2",
    XDG_CACHE_HOME=str(out / "cache"),
)
x = c.CDLL(ctypes.util.find_library("X11"))
xt = c.CDLL(ctypes.util.find_library("Xtst"))
x.XOpenDisplay.argtypes = [c.c_char_p]
x.XOpenDisplay.restype = c.c_void_p
x.XCloseDisplay.argtypes = [c.c_void_p]
x.XFlush.argtypes = [c.c_void_p]
x.XSetInputFocus.argtypes = [c.c_void_p, c.c_ulong, c.c_int, c.c_ulong]
xt.XTestFakeMotionEvent.argtypes = [c.c_void_p, c.c_int, c.c_int, c.c_int, c.c_ulong]
xt.XTestFakeButtonEvent.argtypes = [c.c_void_p, c.c_uint, c.c_int, c.c_ulong]

def run(*args, **kwargs):
    return subprocess.run(args, env=env, check=True, text=True, timeout=10, **kwargs)

def move(px, py):
    assert xt.XTestFakeMotionEvent(display, 0, px, py, 0)
    x.XFlush(display)

def button(n, down):
    assert xt.XTestFakeButtonEvent(display, n, down, 0)
    x.XFlush(display)

def click(px, py):
    move(px, py)
    button(1, True)
    button(1, False)

events = []
def snapshot(name):
    assert native.poll() is None, "OpenYR exited"
    path = out / f"{name}.png"
    run("import", "-window", hex(win), str(path))
    assert run("identify", "-format", "%wx%h", str(path), capture_output=True).stdout == "1280x800"
    crop = out / f"{name}-list.png"
    run("convert", str(path), "-crop", "177x342+578+228", "+repage", "-strip", str(crop))
    events.append({
        "name": name, "seconds": round(time.monotonic() - start, 3),
        "list_crop": crop.name, "size": crop.stat().st_size,
        "sha256": hashlib.sha256(crop.read_bytes()).hexdigest(),
    })
    return crop

def diff(a, b):
    result = subprocess.run(
        ["compare", "-metric", "AE", str(a), str(b), "null:"],
        capture_output=True, text=True, timeout=10,
    )
    assert result.returncode in (0, 1), result.stderr
    return int(result.stderr.strip())

server = native = display = None
try:
    server = subprocess.Popen(
        ["/usr/lib/xorg/Xorg", env["DISPLAY"], "-config", str(repo / ".tmp/thumb-xorg.conf"),
         "-logfile", str(out / "xorg-details.log"), "-noreset", "-nolisten", "tcp", "-ac"],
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
    start = time.monotonic()
    for _ in range(250):
        assert native.poll() is None, "OpenYR exited"
        tree = run("xwininfo", "-root", "-tree", capture_output=True).stdout
        match = re.search(r'(0x[0-9a-f]+) "OpenYR', tree)
        if match and "native main menu ready" in (out / "native.log").read_text():
            break
        time.sleep(0.1)
    else:
        raise RuntimeError("OpenYR Main Menu did not open")
    win = int(match[1], 16)
    x.XSetInputFocus(display, win, 2, 0)
    x.XFlush(display)
    time.sleep(2)
    click(962, 320)
    time.sleep(0.5)
    click(962, 404)
    time.sleep(4)
    click(962, 404)
    time.sleep(4)

    initial = snapshot("01-chooser")
    move(765, 270)
    button(1, True)
    move(765, 330)
    time.sleep(0.6)
    dragged = snapshot("02-dragged")
    for _ in range(2):
        button(5, True)
        button(5, False)
    time.sleep(0.6)
    held_wheel = snapshot("03-wheel-while-held")
    move(766, 330)
    time.sleep(0.6)
    moved = snapshot("04-next-motion")
    button(1, False)
    time.sleep(0.3)
    button(5, True)
    button(5, False)
    time.sleep(0.6)
    released = snapshot("05-wheel-after-release")
    pixels = {
        "after_drag": diff(initial, dragged),
        "wheel_during_drag": diff(dragged, held_wheel),
        "next_pointer_motion": diff(dragged, moved),
        "wheel_after_release": diff(moved, released),
    }
    report = {
        "platform": "Linux Xorg, live Winit window and XTest whole-row wheel events",
        "window": "1280x800",
        "crop": "177x342+578+228",
        "build": json.loads(receipt.read_text()),
        "events": events,
        "list_pixels_changed": pixels,
    }
    (out / "receipt.json").write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps(pixels), flush=True)
    assert pixels["after_drag"] > 0, "drag did not scroll the retail map list"
    assert pixels["wheel_during_drag"] == 0, "wheel unexpectedly scrolled during drag"
    assert pixels["next_pointer_motion"] == 0, "horizontal pointer displacement changed list"
    assert pixels["wheel_after_release"] > 0, "wheel did not scroll after release"
finally:
    if display:
        x.XCloseDisplay(display)
    if native and native.poll() is None:
        os.killpg(native.pid, signal.SIGTERM)
        native.wait(timeout=10)
    if server and server.poll() is None:
        server.terminate()
        server.wait(timeout=10)

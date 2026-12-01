"""Check camera ownership in a live powered-radar retail match."""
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

out = Path(".tmp/radar-pan-live")
out.mkdir(exist_ok=False)
receipt = Path(".tmp/radar-pan-build/receipt.json")
env = dict(os.environ, DISPLAY=":171", XDG_CACHE_HOME=str(out / "cache"))
x = c.CDLL(ctypes.util.find_library("X11"))
xt = c.CDLL(ctypes.util.find_library("Xtst"))
x.XOpenDisplay.argtypes = [c.c_char_p]
x.XOpenDisplay.restype = c.c_void_p
x.XCloseDisplay.argtypes = [c.c_void_p]
x.XSetInputFocus.argtypes = [c.c_void_p, c.c_ulong, c.c_int, c.c_ulong]
x.XWarpPointer.argtypes = [
    c.c_void_p, c.c_ulong, c.c_ulong, c.c_int, c.c_int, c.c_uint, c.c_uint, c.c_int, c.c_int
]
x.XSync.argtypes = [c.c_void_p, c.c_int]
x.XStringToKeysym.argtypes = [c.c_char_p]
x.XStringToKeysym.restype = c.c_ulong
x.XKeysymToKeycode.argtypes = [c.c_void_p, c.c_ulong]
x.XKeysymToKeycode.restype = c.c_ubyte
xt.XTestFakeButtonEvent.argtypes = [c.c_void_p, c.c_uint, c.c_int, c.c_ulong]
xt.XTestFakeKeyEvent.argtypes = [c.c_void_p, c.c_uint, c.c_int, c.c_ulong]


def run(*args, **kwargs):
    return subprocess.run(args, env=env, check=True, timeout=10, **kwargs)


def move(point):
    x.XWarpPointer(display, 0, win, 0, 0, 0, 0, *point)
    x.XSync(display, False)


fixture = Path(".tmp/powered/active.oyrsave")
layout = next(entry for entry in json.loads(Path(".tmp/powered/receipt.json").read_text())["layouts"]
              if entry["size"] == [1280, 800])
target = tuple(map(int, layout["position"]))
radar_region = "140x104+1126+50"


def key(pressed):
    assert xt.XTestFakeKeyEvent(display, left, pressed, 0)
    x.XSync(display, False)


def click():
    move(target)
    for pressed in [True, False]:
        assert xt.XTestFakeButtonEvent(display, 1, pressed, 0)
        x.XSync(display, False)
        time.sleep(0.08)


def capture(path):
    assert native.poll() is None, "OpenYR exited"
    run("import", "-window", hex(win), "-strip", str(path))
    assert run("identify", "-format", "%wx%h", str(path), capture_output=True).stdout == b"1280x800"
    data = run("convert", str(path), "-crop", radar_region, "+repage", "-depth", "8",
               "rgb:-", capture_output=True).stdout
    assert len(data) == 140 * 104 * 3
    return bytes(data[i:i+3] == b"\xff\xff\xff" for i in range(0, len(data), 3))


events = []


def record(name, path, mask):
    data = path.read_bytes()
    events.append({
        "event": name, "frame": path.name, "elapsed_ms": round((time.monotonic() - start) * 1000),
        "bytes": len(data), "sha256": hashlib.sha256(data).hexdigest(),
        "radar_outline_white_pixels": sum(mask), "radar_outline_sha256": hashlib.sha256(mask).hexdigest(),
    })


def snapshot(name):
    path = out / f"{name}.png"
    mask = capture(path)
    record(name, path, mask)
    return mask


server = native = display = None
try:
    server = subprocess.Popen(
        ["/usr/lib/xorg/Xorg", env["DISPLAY"], "-config", str(Path(".tmp/radar-pan-xorg.conf").resolve()),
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
        ["python3", "scripts/proof_build.py", "run", "--receipt", str(receipt), "--",
         "/workspace/game-data/RA2", "EB1.MMX", "--load", str(fixture)],
        env=env, stdout=(out / "native.log").open("w"), stderr=subprocess.STDOUT,
        start_new_session=True,
    )
    for _ in range(300):
        assert native.poll() is None, "OpenYR exited on startup"
        tree = run("xwininfo", "-root", "-tree", capture_output=True).stdout.decode()
        match = re.search(r'(0x[0-9a-f]+) "OpenYR', tree)
        if match and "left-click select/order" in (out / "native.log").read_text():
            break
        time.sleep(0.1)
    else:
        raise RuntimeError("OpenYR did not open retail EB1")
    win = int(match[1], 16)
    # The input announcement can precede the first submitted game frame.
    readiness_frame = out / "startup-frame.png"
    for _ in range(40):
        run("import", "-window", hex(win), "-strip", str(readiness_frame))
        colors = run("identify", "-format", "%k", str(readiness_frame), capture_output=True)
        if int(colors.stdout) > 64:
            break
        time.sleep(0.1)
    else:
        raise RuntimeError("OpenYR never presented the retail game frame")
    readiness_frame.unlink()
    left = x.XKeysymToKeycode(display, x.XStringToKeysym(b"Left"))
    assert left
    fixture_hash = hashlib.sha256(fixture.read_bytes()).hexdigest()
    x.XSetInputFocus(display, win, 2, 0)
    move(target)
    time.sleep(0.25)
    start = time.monotonic()
    initial = snapshot("00-initial-camera")
    assert sum(initial) > 20, "powered radar viewport outline missing"
    key(True)
    samples = out / "moving-camera.png"
    last = initial
    stable_frames = 0
    for _ in range(30):
        time.sleep(0.18)
        current = capture(samples)
        stable_frames = stable_frames + 1 if current == last else 0
        last = current
        if current != initial and stable_frames >= 3:
            break
    else:
        raise RuntimeError("held camera arrow did not reach a stable boundary")
    at_boundary = snapshot("01-held-arrow-at-boundary")
    assert at_boundary == last and at_boundary != initial
    click()
    blocked = snapshot("02-click-during-held-arrow")
    assert blocked == at_boundary, "radar jumped the camera during keyboard pan"
    key(False)
    time.sleep(0.18)
    click()
    navigated = snapshot("03-click-after-key-release")
    assert navigated != at_boundary and sum(navigated) > 20, "fresh radar click failed to navigate"
    assert hashlib.sha256(fixture.read_bytes()).hexdigest() == fixture_hash
    result = {
        "executor": "Linux Xorg with Winit window and XTest input",
        "map": "EB1.MMX", "radar_target": layout, "radar_outline_region": radar_region,
        "fixture_sha256": fixture_hash, "build": json.loads(receipt.read_text()), "captures": events,
    }
    (out / "live-receipt.json").write_text(json.dumps(result, indent=2) + "\n")
    print(json.dumps(result, indent=2), flush=True)
finally:
    if display:
        x.XCloseDisplay(display)
    if native and native.poll() is None:
        os.killpg(native.pid, signal.SIGTERM)
        native.wait(timeout=10)
    if server and server.poll() is None:
        server.terminate()
        server.wait(timeout=10)

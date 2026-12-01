"""Resize an actual OpenYR window with a saved powered radar."""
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

out = Path(".tmp/resize-live")
out.mkdir()
receipt = Path(".tmp/resize-build/receipt.json")
fixture = Path(".tmp/narrow-frames/active-radar.oyrsave")
env = dict(os.environ, DISPLAY=":161", XDG_CACHE_HOME=str(out / "cache"))
x = c.CDLL(ctypes.util.find_library("X11"))
x.XOpenDisplay.argtypes = [c.c_char_p]
x.XOpenDisplay.restype = c.c_void_p
x.XCloseDisplay.argtypes = [c.c_void_p]
x.XResizeWindow.argtypes = [c.c_void_p, c.c_ulong, c.c_uint, c.c_uint]
x.XSync.argtypes = [c.c_void_p, c.c_int]

def run(*args, **kwargs):
    return subprocess.run(args, env=env, check=True, text=True, timeout=10, **kwargs)

events = []
def resize_capture(name, width, height, outline):
    x.XResizeWindow(display, win, width, height)
    x.XSync(display, False)
    time.sleep(0.6)
    assert native.poll() is None, "OpenYR exited on resize"
    frame = out / f"{name}.png"
    run("import", "-window", hex(win), str(frame))
    size = run("identify", "-format", "%wx%h", str(frame), capture_output=True).stdout
    assert size == f"{width}x{height}", size
    crop = out / f"{name}-radar.png"
    radar_x = max(width - 168, 0) + 14
    run("convert", str(frame), "-crop", f"140x104+{radar_x}+50", "+repage", "-strip", str(crop))
    histogram = run("convert", str(crop), "-depth", "8", "-format", "%c",
                    "histogram:info:-", capture_output=True).stdout
    white = sum(
        int(line.split(":")[0])
        for line in histogram.splitlines()
        if re.search(r"\s#FFFFFF(?:FF)?\s", line)
    )
    colors = len(histogram.splitlines())
    assert colors > 16, (name, "powered radar is missing")
    assert (white > 0) == outline, (name, "unexpected white outline", white)
    events.append({
        "name": name, "size": size, "elapsed_seconds": round(time.monotonic() - start, 3),
        "radar_colors": colors, "white_radar_pixels": white,
        "file": frame.name, "bytes": frame.stat().st_size,
        "sha256": hashlib.sha256(frame.read_bytes()).hexdigest(),
    })

server = native = display = None
try:
    server = subprocess.Popen(
        ["/usr/lib/xorg/Xorg", env["DISPLAY"], "-config", str(Path(".tmp/resize-xorg.conf").resolve()),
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
    fixture_hash = hashlib.sha256(fixture.read_bytes()).hexdigest()
    native = subprocess.Popen(
        ["python3", "scripts/proof_build.py", "run", "--receipt", str(receipt), "--",
         "/workspace/game-data/RA2", "EB1.MMX", "--load", str(fixture)],
        env=env, stdout=(out / "native.log").open("w"), stderr=subprocess.STDOUT,
        start_new_session=True,
    )
    start = time.monotonic()
    for _ in range(300):
        assert native.poll() is None, "OpenYR exited on startup"
        tree = run("xwininfo", "-root", "-tree", capture_output=True).stdout
        match = re.search(r'(0x[0-9a-f]+) "OpenYR', tree)
        if match and "session live" in (out / "native.log").read_text():
            break
        time.sleep(0.1)
    else:
        raise RuntimeError("OpenYR did not enter the loaded match")
    win = int(match[1], 16)
    resize_capture("01-supported", 640, 480, True)
    resize_capture("02-below-sidebar", 167, 480, False)
    resize_capture("03-equal-sidebar", 168, 480, False)
    resize_capture("04-restored", 640, 480, True)
    assert hashlib.sha256(fixture.read_bytes()).hexdigest() == fixture_hash
    report = {
        "platform": "Linux Xorg, live Winit window resized through XResizeWindow",
        "build": json.loads(receipt.read_text()),
        "fixture_sha256": fixture_hash,
        "events": events,
    }
    (out / "receipt.json").write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps(events, indent=2), flush=True)
finally:
    if display:
        x.XCloseDisplay(display)
    if native and native.poll() is None:
        os.killpg(native.pid, signal.SIGTERM)
        native.wait(timeout=10)
    if server and server.poll() is None:
        server.terminate()
        server.wait(timeout=10)

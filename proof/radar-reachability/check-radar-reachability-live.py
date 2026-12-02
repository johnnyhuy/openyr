"""Verify live blocked Move and Ctrl+Shift Attack-move radar acknowledgement glyphs."""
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

out = Path(".tmp/radar-563-live-verified")
out.mkdir()
proof = Path(".tmp/bering-proof")
receipt = Path(".tmp/runtime-563-verified/receipt.json")
fixture = proof / "bering-active.oyrsave"
layout = json.loads((proof / "bering-receipt.json").read_text())
fixture_sha = hashlib.sha256(fixture.read_bytes()).hexdigest()
env = dict(os.environ, DISPLAY=":181", XDG_CACHE_HOME=str(out / "cache"))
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

def key(name, pressed):
    code = x.XKeysymToKeycode(display, x.XStringToKeysym(name.encode()))
    assert code
    assert xt.XTestFakeKeyEvent(display, code, pressed, 0)
    x.XFlush(display)

def radar_click():
    assert xt.XTestFakeMotionEvent(display, 0, *map(int, layout["position"]), 0)
    assert xt.XTestFakeButtonEvent(display, 1, True, 0)
    assert xt.XTestFakeButtonEvent(display, 1, False, 0)
    x.XFlush(display)

def mask(path):
    rgb = run("convert", str(path), "-crop", "166x14+10+12", "-depth", "8",
              "rgb:-", capture_output=True).stdout
    assert len(rgb) == 166 * 14 * 3
    return tuple(rgb[i:i+3] == b"\xff\xff\x00" for i in range(0, len(rgb), 3))

def snapshot(name):
    assert native.poll() is None, "OpenYR exited"
    path = out / f"{name}.png"
    run("import", "-window", hex(win), str(path))
    assert run("identify", "-format", "%wx%h", str(path), capture_output=True).stdout == b"1280x800"
    return path

events = []
server = native = display = None
try:
    server = subprocess.Popen(
        ["/usr/lib/xorg/Xorg", env["DISPLAY"], "-config", str(Path(".tmp/radar-563-xorg.conf").resolve()),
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
         env["OPENYR_GAMEDIR"], "XMP26S6.MAP", "--load", str(fixture)],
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
        raise RuntimeError("OpenYR did not enter Bering Strait")
    win = int(match[1], 16)
    x.XSetInputFocus(display, win, 2, 0)
    x.XFlush(display)
    time.sleep(0.8)
    assert xt.XTestFakeMotionEvent(display, 0, 300, 350, 0)
    key("p", True)
    time.sleep(0.08)
    key("p", False)
    time.sleep(0.3)
    assert sum(mask(snapshot("selection"))) > 40, "selection acknowledgement is missing"
    template = mask(proof / "1280x800-blocked-radar-visible.png")
    assert sum(template) > 40
    assert template != mask(Path(".tmp/bering-baseline/1280x800-blocked-radar-visible.png"))
    for name, chord in (("blocked-move", False), ("blocked-ctrl-shift-attack-move", True)):
        if chord:
            key("Control_L", True)
            key("Shift_L", True)
            time.sleep(0.1)
        clicked = time.monotonic()
        radar_click()
        time.sleep(0.2)
        frame = snapshot(name)
        if chord:
            key("Shift_L", False)
            key("Control_L", False)
        assert mask(frame) == template, f"{name} notice differs from the controlled reference"
        events.append({"event": name, "frame": frame.name,
                       "seconds_from_click_until_capture_completed": round(time.monotonic() - clicked, 3),
                       "status_pixels": sum(template),
                       "sha256": hashlib.sha256(frame.read_bytes()).hexdigest(),
                       "size": frame.stat().st_size})
    assert hashlib.sha256(fixture.read_bytes()).hexdigest() == fixture_sha
    report = {
        "build": json.loads(receipt.read_text()),
        "platform": "Linux Xorg live Winit window and XTest key and pointer events",
        "radar_target": layout,
        "loaded_fixture_sha256": fixture_sha,
        "status_region": "166x14+10+12",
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

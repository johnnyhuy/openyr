"""Capture an active sidebar scroll hold in an actual OpenYR X11 window."""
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

out = Path(".tmp/sidebar-pan-live")
out.mkdir(exist_ok=False)
receipt = Path(".tmp/sidebar-pan-build/receipt.json")
env = dict(os.environ, DISPLAY=":167", XDG_CACHE_HOME=str(out / "cache"))
x = c.CDLL(ctypes.util.find_library("X11"))
xt = c.CDLL(ctypes.util.find_library("Xtst"))
x.XOpenDisplay.argtypes = [c.c_char_p]
x.XOpenDisplay.restype = c.c_void_p
x.XCloseDisplay.argtypes = [c.c_void_p]
x.XSetInputFocus.argtypes = [c.c_void_p, c.c_ulong, c.c_int, c.c_ulong]
x.XResizeWindow.argtypes = [c.c_void_p, c.c_ulong, c.c_uint, c.c_uint]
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


def snapshot(name):
    assert native.poll() is None, "OpenYR exited"
    path = out / f"{name}.png"
    run("import", "-window", hex(win), "-strip", str(path))
    return path


def pixels(path, geometry):
    return run("convert", str(path), "-crop", geometry, "+repage", "-depth", "8",
               "rgb:-", capture_output=True).stdout


def button(pressed):
    assert xt.XTestFakeButtonEvent(display, 1, pressed, 0)
    x.XSync(display, False)


def key(pressed):
    assert xt.XTestFakeKeyEvent(display, arrow, pressed, 0)
    x.XSync(display, False)


def proof_frame(path):
    data = path.read_bytes()
    return {"file": path.name, "bytes": len(data), "sha256": hashlib.sha256(data).hexdigest()}


server = native = display = None
try:
    server = subprocess.Popen(
        ["/usr/lib/xorg/Xorg", env["DISPLAY"], "-config", str(Path(".tmp/sidebar-pan-xorg.conf").resolve()),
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
    run("xset", "r", "rate", "200", "12")
    native = subprocess.Popen(
        ["python3", "scripts/proof_build.py", "run", "--receipt", str(receipt), "--",
         "/workspace/game-data/RA2", "EB1.MMX"],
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
    x.XResizeWindow(display, win, 800, 302)
    x.XSetInputFocus(display, win, 2, 0)
    x.XWarpPointer(display, 0, win, 0, 0, 0, 0, 722, 288)
    x.XSync(display, False)
    time.sleep(0.4)
    before = snapshot("00-before")
    size = run("identify", "-format", "%wx%h", str(before), capture_output=True).stdout
    assert size == b"800x302", size
    gold = bytes((255, 220, 96))
    pressed_color = bytes((68, 58, 30))
    panel_color = bytes((24, 26, 32))
    cards = "122x48+655+228"
    assert pixels(before, "1x1+717+278") == gold, "down arrow is not enabled"
    assert pixels(before, "1x1+719+280") == panel_color
    arrow = x.XKeysymToKeycode(display, x.XStringToKeysym(b"Right"))
    assert arrow
    key(True)
    time.sleep(0.22)
    panning = snapshot("01-before-click-during-pan")
    assert pixels(before, "500x165+50+35") != pixels(panning, "500x165+50+35"), "map did not pan"
    assert pixels(panning, cards) == pixels(before, cards), "pan changed the sidebar row"
    button(True)
    start = time.monotonic()
    first_row = None
    events = []
    for i in range(12):
        time.sleep(0.033)
        elapsed_ms = round((time.monotonic() - start) * 1000)
        frame = snapshot(f"hold-{i:02}")
        inset = pixels(frame, "1x1+719+280")
        if inset != pressed_color:
            continue
        row = pixels(frame, cards)
        if first_row is None:
            first_row = row
            assert row != pixels(before, cards), "press did not change visible row"
            frame = frame.rename(out / "02-held.png")
            events.append({"event": "held arrow with first scrolled row", "elapsed_ms": elapsed_ms,
                           **proof_frame(frame)})
        elif row != first_row:
            frame = frame.rename(out / "03-repeated.png")
            events.append({"event": "distinct row with arrow still held", "elapsed_ms": elapsed_ms,
                           **proof_frame(frame)})
            break
    assert len(events) == 2, "pressed scroll arrow did not repeat during pan"
    button(False)
    time.sleep(0.25)
    released = snapshot("04-released")
    assert pixels(released, "1x1+719+280") == panel_color, "inset survived a release"
    time.sleep(0.40)
    stable = snapshot("05-release-stable")
    assert pixels(stable, cards) == pixels(released, cards), "scroll kept repeating after release"
    key(False)
    events.extend({"event": name, **proof_frame(frame)} for name, frame in [
        ("before input", before), ("camera panning", panning), ("button released", released),
        ("sidebar row stable 400ms after released frame", stable)
    ])
    result = {
        "executor": "Linux Xorg with live Winit window and XTest input",
        "map": "retail EB1.MMX",
        "window": "800x302, forced through XResizeWindow",
        "auto_repeat_config": {"delay_ms": 200, "keys_per_second": 12},
        "build": json.loads(receipt.read_text()),
        "captures": events,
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

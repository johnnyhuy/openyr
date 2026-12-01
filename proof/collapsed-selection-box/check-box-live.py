"""Compare an out-and-back selection drag and a deliberate click on retail EB1."""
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

out = Path(".tmp/box-live")
out.mkdir(exist_ok=False)
receipt = Path(".tmp/box-final-build/receipt.json")
env = dict(os.environ, DISPLAY=":169", XDG_CACHE_HOME=str(out / "cache"))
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


def button(pressed):
    assert xt.XTestFakeButtonEvent(display, 1, pressed, 0)
    x.XSync(display, False)


def key(name):
    code = x.XKeysymToKeycode(display, x.XStringToKeysym(name.encode()))
    assert code
    for pressed in [True, False]:
        assert xt.XTestFakeKeyEvent(display, code, pressed, 0)
        x.XSync(display, False)
        time.sleep(0.05)


def pixel_mask(path, geometry, color):
    rgb = run("convert", str(path), "-crop", geometry, "+repage", "-depth", "8",
              "rgb:-", capture_output=True).stdout
    return bytes(rgb[i:i+3] == color for i in range(0, len(rgb), 3))


events = []


def snapshot(name):
    assert native.poll() is None, "OpenYR exited"
    path = out / f"{name}.png"
    captured_ms = round(1000 * (time.monotonic() - start))
    run("import", "-window", hex(win), "-strip", str(path))
    assert run("identify", "-format", "%wx%h", str(path), capture_output=True).stdout == b"1280x800"
    data = path.read_bytes()
    notice_mask = pixel_mask(path, "68x14+12+10", b"\xff\xff\x00")
    event = {
        "frame": path.name, "elapsed_ms": captured_ms, "bytes": len(data),
        "sha256": hashlib.sha256(data).hexdigest(),
        "selection_box_edge_white_pixels": sum(pixel_mask(path, "80x1+440+360", b"\xff\xff\xff")),
        "order_notice_yellow_pixels": sum(notice_mask),
        "order_notice_mask_sha256": hashlib.sha256(notice_mask).hexdigest(),
    }
    events.append(event)
    return event


server = native = display = None
try:
    server = subprocess.Popen(
        ["/usr/lib/xorg/Xorg", env["DISPLAY"], "-config", str(Path(".tmp/box-xorg.conf").resolve()),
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
    origin = (430, 360)
    far = (530, 455)
    x.XSetInputFocus(display, win, 2, 0)
    move(origin)
    time.sleep(0.35)
    start = time.monotonic()
    key("p")
    time.sleep(0.2)
    assert snapshot("00-owned-units-selected")["order_notice_yellow_pixels"] > 40
    time.sleep(3.1)
    key("a")
    time.sleep(0.15)
    before = snapshot("01-before-press")
    assert before["order_notice_yellow_pixels"] == 0, "previous notice still present"
    assert before["selection_box_edge_white_pixels"] < 8
    button(True)
    move(far)
    time.sleep(0.23)
    assert snapshot("02-box-expanded")["selection_box_edge_white_pixels"] == 80
    move(origin)
    time.sleep(0.15)
    button(False)
    time.sleep(0.25)
    collapsed = snapshot("03-box-returned-and-released")
    assert collapsed["selection_box_edge_white_pixels"] < 8
    assert collapsed["order_notice_yellow_pixels"] == 0, "collapsed box issued an order"
    button(True)
    time.sleep(0.08)
    button(False)
    time.sleep(0.2)
    click = snapshot("04-fresh-click")
    assert click["order_notice_yellow_pixels"] > 40, "fresh attack-move missing at the same point"
    # Match the Attack-move prefix from the live radar-order proof for PR #507.
    reference = "66e94741074dfbc916abfba828dd05bb73ea2cbd49e2e4287bc1a3eaf8bc506c"
    assert click["order_notice_mask_sha256"] == reference
    result = {
        "executor": "Linux Xorg and XTest native Winit events",
        "map": "retail EB1.MMX",
        "origin": origin, "expanded_to": far, "attack_move_reference_mask_sha256": reference,
        "build": json.loads(receipt.read_text()), "captures": events,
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

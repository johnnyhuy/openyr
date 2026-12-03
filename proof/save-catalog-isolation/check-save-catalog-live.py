"""Verify save-folder error recovery in a native retail EB1 window."""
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
from PIL import Image

out = Path(".tmp/save-catalog-578-live")
out.mkdir()
saves = out / "saves"
saves.mkdir()
backup = out / "original-saves"
fixture = saves / "Checkpoint.oyrsave"
receipt = Path(".tmp/runtime-578/receipt.json")
env = dict(os.environ, DISPLAY=":187", XDG_CACHE_HOME=str(out.resolve() / "cache"))
launch = ["python3", "scripts/proof_build.py", "run", "--receipt", str(receipt), "--",
          env["OPENYR_GAMEDIR"], "EB1.MMX"]
created = subprocess.run([*launch, "--save", str(fixture), "--ticks", "1"],
                         env=env, check=True, timeout=30, capture_output=True, text=True)
print(created.stdout, end="", flush=True)
fixture_bytes = fixture.read_bytes()
fixture_sha = hashlib.sha256(fixture_bytes).hexdigest()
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

def tap(name):
    key(name, True)
    time.sleep(0.08)
    key(name, False)
    time.sleep(0.18)

def click(x_pos, y_pos, button=1):
    assert xt.XTestFakeMotionEvent(display, 0, x_pos, y_pos, 0)
    assert xt.XTestFakeButtonEvent(display, button, True, 0)
    assert xt.XTestFakeButtonEvent(display, button, False, 0)
    x.XFlush(display)
    time.sleep(0.22)

def mask(path, box, color):
    with Image.open(path) as image:
        return tuple(value == color for value in image.convert("RGB").crop(box).get_flattened_data())

def title(path):
    return mask(path, (350, 43, 750, 74), (255, 232, 0))

def row_selection(path):
    return mask(path, (175, 166, 750, 214), (28, 62, 108))

def tick():
    value = run("xprop", "-id", hex(win), "_NET_WM_NAME", capture_output=True).stdout.decode()
    match = re.search(r"\| tick ([0-9]+) \|", value)
    return int(match[1]) if match else 0

def record(name, frame):
    events.append({"event": name, "frame": frame.name, "title_pixels": sum(title(frame)),
                   "selection_pixels": sum(row_selection(frame)), "tick": tick(),
                   "sha256": hashlib.sha256(frame.read_bytes()).hexdigest(),
                   "size": frame.stat().st_size})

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
        ["/usr/lib/xorg/Xorg", env["DISPLAY"], "-config", str(Path(".tmp/catalog-578-xorg.conf").resolve()),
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
        [*launch, "--load", str(fixture)],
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
        raise RuntimeError("OpenYR did not enter EB1")
    win = int(match[1], 16)
    x.XSetInputFocus(display, win, 2, 0)
    x.XFlush(display)
    time.sleep(0.8)
    # Change only the disposable fixture path after loading its real match.
    saves.rename(backup)
    marker = b"save folder unavailable fixture"
    saves.write_bytes(marker)
    tap("Escape")
    pause = snapshot("01-pause-with-unavailable-folder")
    assert not any(title(pause))
    record("pause", pause)
    paused_tick = tick()
    assert paused_tick > 5

    click(1050, 281)
    error = snapshot("02-load-reports-catalog-error")
    assert sum(title(error)) > 100
    record("error", error)
    assert tick() == paused_tick
    tap("Escape")
    recovered = snapshot("03-back-to-pause")
    assert title(recovered) == title(pause)
    record("back", recovered)
    assert tick() == paused_tick
    assert saves.read_bytes() == marker

    saves.rename(out / "folder-marker")
    backup.rename(saves)
    click(1050, 281)
    tap("Home")
    fresh = snapshot("04-retry-reads-checkpoint")
    assert sum(title(fresh)) == 291
    assert sum(row_selection(fresh)) > 100
    record("retry", fresh)
    click(1050, 255)
    tap("Return")
    for _ in range(100):
        if 0 < tick() < paused_tick:
            break
        time.sleep(0.05)
    else:
        raise RuntimeError("retry did not restore the starting checkpoint")
    restored = snapshot("05-retry-restored-match")
    record("restored", restored)
    log = (out / "native.log").read_text()
    assert log.count(f"loaded {fixture} at tick 1, hash fe2a5132258a2b27") >= 2
    assert fixture.read_bytes() == fixture_bytes and (out / "folder-marker").read_bytes() == marker
    report = {
        "build": json.loads(receipt.read_text()),
        "platform": "Linux Xorg live Winit window and XTest key and pointer events",
        "protected_fixture_sha256": fixture_sha,
        "map": "EB1.MMX",
        "starting_fixture_tick": 1,
        "paused_tick": paused_tick,
        "restored_hash": "fe2a5132258a2b27",
        "title_box": [350, 43, 750, 74],
        "selection_box": [175, 166, 750, 214],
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

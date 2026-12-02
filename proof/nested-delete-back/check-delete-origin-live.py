"""Verify the native in-match Delete return route with two disposable retail EB1 saves."""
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

out = Path(".tmp/delete-569-live-verified")
out.mkdir()
saves = out / "saves"
saves.mkdir()
reference = Path(".tmp/delete-fixed")
receipt = Path(".tmp/runtime-569-verified/receipt.json")
fixture = saves / "Checkpoint 01.oyrsave"
second = saves / "Checkpoint 02.oyrsave"
env = dict(os.environ, DISPLAY=":185", XDG_CACHE_HOME=str(out.resolve() / "cache"))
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

def second_row(path):
    return mask(path, (175, 190, 750, 214), (220, 232, 240))

def verify(name, template, row=False):
    frame = snapshot(name)
    expected = title(template)
    assert title(frame) == expected, f"{name} title differs from {template}"
    row_count = sum(second_row(frame))
    if row:
        assert second_row(frame) == second_row(template) and row_count > 20
    events.append({"event": name, "frame": frame.name, "title_pixels": sum(expected),
                   "second_row_pixels": row_count,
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
        ["/usr/lib/xorg/Xorg", env["DISPLAY"], "-config", str(Path(".tmp/delete-569-xorg.conf").resolve()),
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
    baseline_pause = Path(".tmp/delete-baseline/14-back-from-nested-delete.png")
    load = reference / "12-pause-load.png"
    delete = reference / "13-delete-from-pause-load.png"
    refreshed = reference / "14-back-from-nested-delete.png"
    assert sum(title(load)) > 100 and sum(title(delete)) > 100
    assert title(load) != title(delete)
    assert not any(title(baseline_pause))

    tap("Escape")
    verify("01-pause", baseline_pause)
    click(1050, 281)
    verify("02-load", load)
    click(1050, 281)
    verify("03-delete-from-load", delete)
    second.write_bytes(fixture_bytes)
    click(1050, 731)
    verify("04-back-to-refreshed-load", refreshed, row=True)

    click(1050, 281)
    click(1050, 731, button=3)
    verify("05-right-click-to-load", refreshed, row=True)

    click(1050, 281)
    tap("End")
    click(1050, 255)
    click(1050, 255)
    assert not second.exists(), "the disposable second slot was not deleted"
    click(1050, 731)
    verify("06-dismiss-result-to-delete", delete)
    tap("Escape")
    verify("07-escape-to-load-after-deletion", load)
    assert not any(second_row(out / "07-escape-to-load-after-deletion.png"))

    click(1050, 731)
    click(1050, 331)
    verify("08-direct-delete-from-pause", delete)
    click(1050, 731)
    verify("09-direct-delete-back-to-pause", baseline_pause)

    assert fixture.read_bytes() == fixture_bytes
    report = {
        "build": json.loads(receipt.read_text()),
        "platform": "Linux Xorg live Winit window and XTest key and pointer events",
        "protected_fixture_sha256": fixture_sha,
        "map": "EB1.MMX",
        "starting_fixture_tick": 1,
        "title_box": [350, 43, 750, 74],
        "second_row_box": [175, 190, 750, 214],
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

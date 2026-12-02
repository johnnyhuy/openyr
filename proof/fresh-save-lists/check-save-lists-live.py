"""Verify fresh save catalogs and recovery in a live retail EB1 match."""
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

out = Path(".tmp/save-lists-live")
out.mkdir(exist_ok=False)
receipt = Path(".tmp/runtime-549/receipt.json")
env = dict(os.environ, DISPLAY=":176", XDG_CACHE_HOME=str(out / "cache"))
x = c.CDLL(ctypes.util.find_library("X11"))
xt = c.CDLL(ctypes.util.find_library("Xtst"))
x.XOpenDisplay.argtypes = [c.c_char_p]
x.XOpenDisplay.restype = c.c_void_p
x.XCloseDisplay.argtypes = [c.c_void_p]
x.XSetInputFocus.argtypes = [c.c_void_p, c.c_ulong, c.c_int, c.c_ulong]
x.XSync.argtypes = [c.c_void_p, c.c_int]
x.XStringToKeysym.argtypes = [c.c_char_p]
x.XStringToKeysym.restype = c.c_ulong
x.XKeysymToKeycode.argtypes = [c.c_void_p, c.c_ulong]
x.XKeysymToKeycode.restype = c.c_ubyte
xt.XTestFakeKeyEvent.argtypes = [c.c_void_p, c.c_uint, c.c_int, c.c_ulong]


def run(*args, **kwargs):
    return subprocess.run(args, env=env, check=True, timeout=10, **kwargs)


launch = ["python3", "scripts/proof_build.py", "run", "--receipt", str(receipt), "--",
          "/workspace/game-data/RA2", "EB1.MMX"]
folder = out / "saves"
folder.mkdir()
checkpoint = folder / "Old checkpoint.oyrsave"
subprocess.run([*launch, "--save", str(checkpoint)], env=env, check=True, timeout=60,
               stdout=(out / "fixture.log").open("w"), stderr=subprocess.STDOUT)
old_hash = hashlib.sha256(checkpoint.read_bytes()).hexdigest()


def key(name):
    code = x.XKeysymToKeycode(display, x.XStringToKeysym(name.encode()))
    assert code
    for pressed in (True, False):
        assert xt.XTestFakeKeyEvent(display, code, pressed, 0)
        x.XSync(display, False)
        time.sleep(0.08)


def open_load_from_pause():
    key("Down")
    key("Return")


events = []


def snapshot(name):
    assert native.poll() is None, "OpenYR exited"
    path = out / f"{name}.png"
    run("import", "-window", hex(win), "-strip", str(path))
    assert run("identify", "-format", "%wx%h", str(path), capture_output=True).stdout == b"1280x800"
    data = path.read_bytes()
    rgb = run("convert", str(path), "-depth", "8", "rgb:-", capture_output=True).stdout
    assert len(rgb) == 1280 * 800 * 3
    events.append({
        "frame": path.name, "elapsed_ms": round((time.monotonic() - start) * 1000),
        "bytes": len(data), "sha256": hashlib.sha256(data).hexdigest(),
        "rgb_sha256": hashlib.sha256(rgb).hexdigest(),
    })
    return events[-1]["rgb_sha256"]


server = native = display = None
try:
    server = subprocess.Popen(
        ["/usr/lib/xorg/Xorg", env["DISPLAY"], "-config", str(Path(".tmp/save-lists-xorg.conf").resolve()),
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
        [*launch, "--load", str(checkpoint)],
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
    x.XSetInputFocus(display, win, 2, 0)
    x.XSync(display, False)
    time.sleep(0.25)
    start = time.monotonic()
    key("Escape")
    open_load_from_pause()
    original_catalog = snapshot("00-original-load-list")
    key("Escape")

    renamed = folder / "Renamed while paused.oyrsave"
    checkpoint.rename(renamed)
    added = folder / "Added while paused.oyrsave"
    shutil.copyfile(renamed, added)
    open_load_from_pause()
    current_catalog = snapshot("01-load-after-rename-and-add")
    assert current_catalog != original_catalog
    key("End")
    key("Return")
    current_confirmation = snapshot("02-confirm-renamed-file")
    assert current_confirmation != current_catalog
    key("Escape")
    key("Escape")

    previous = out / "previous-saves"
    folder.rename(previous)
    folder.write_bytes(b"directory replacement")
    open_load_from_pause()
    error = snapshot("03-catalog-read-error")
    assert error != current_catalog and error != current_confirmation

    folder.rename(out / "blocked")
    folder.mkdir()
    fresh = folder / "Recovered checkpoint.oyrsave"
    shutil.copyfile(previous / renamed.name, fresh)
    key("Escape")
    open_load_from_pause()
    recovered = snapshot("04-recovered-load")
    assert recovered != error and recovered != original_catalog
    key("End")
    key("Return")
    confirmation = snapshot("05-confirm-recovered-file")
    assert confirmation != recovered and confirmation != current_confirmation
    key("Escape")
    for file in [previous / renamed.name, previous / added.name, fresh]:
        assert hashlib.sha256(file.read_bytes()).hexdigest() == old_hash
    assert sorted(p.name for p in folder.iterdir()) == [fresh.name]
    result = {
        "executor": "Linux Xorg, Winit window and XTest keyboard input",
        "map": "retail EB1.MMX", "retained_save_sha256": old_hash,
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

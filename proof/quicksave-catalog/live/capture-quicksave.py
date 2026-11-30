"""Capture the repaired OpenYR quicksave path in a private Linux X11 session."""
import ctypes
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

repo = Path.cwd()
out = repo / ".tmp/quicksave-live"
out.mkdir()
saves = out / "saves"
saves.mkdir()
seed = saves / "slot-00.oyrsave"
receipt = repo / ".tmp/quicksave-window-build/receipt.json"
run = ["python3", "scripts/proof_build.py", "run", "--receipt", str(receipt), "--",
       "/workspace/game-data/RA2", "EB1.MMX"]
with (out / "seed.log").open("w") as log:
    subprocess.run(run + ["--save", str(seed), "--ticks", "1"], check=True,
                   stdout=log, stderr=subprocess.STDOUT, timeout=60)
original = seed.read_bytes()
for index in range(1, 11):
    shutil.copyfile(seed, saves / f"slot-{index:02}.oyrsave")

env = dict(os.environ, DISPLAY=":144", XDG_CACHE_HOME=str(out / "cache"))
x = ctypes.CDLL(ctypes.util.find_library("X11"))
xt = ctypes.CDLL(ctypes.util.find_library("Xtst"))
x.XOpenDisplay.argtypes = [ctypes.c_char_p]
x.XOpenDisplay.restype = ctypes.c_void_p
x.XFlush.argtypes = [ctypes.c_void_p]
x.XSetInputFocus.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_int, ctypes.c_ulong]
x.XStringToKeysym.argtypes = [ctypes.c_char_p]
x.XStringToKeysym.restype = ctypes.c_ulong
x.XKeysymToKeycode.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
x.XKeysymToKeycode.restype = ctypes.c_ubyte
xt.XTestFakeKeyEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint, ctypes.c_int, ctypes.c_ulong]
xt.XTestFakeMotionEvent.argtypes = [
    ctypes.c_void_p, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_ulong
]
server = native = None
events = []
try:
    server = subprocess.Popen(
        ["/usr/lib/xorg/Xorg", env["DISPLAY"], "-config", str(repo / ".tmp/quicksave-xorg.conf"),
         "-logfile", str(out / "xorg-detail.log"), "-noreset", "-nolisten", "tcp", "-ac"],
        env=env, stdout=(out / "xorg.log").open("w"), stderr=subprocess.STDOUT,
    )
    for _ in range(50):
        assert server.poll() is None, "Xorg exited before capture"
        display = x.XOpenDisplay(env["DISPLAY"].encode())
        if display:
            break
        time.sleep(0.1)
    assert display, "cannot connect to the task-local Xorg server"
    native = subprocess.Popen(run + ["--load", str(seed)], env=env,
                              stdout=(out / "native.log").open("w"), stderr=subprocess.STDOUT,
                              start_new_session=True)
    for _ in range(250):
        assert native.poll() is None, "verified OpenYR exited before capture"
        tree = subprocess.check_output(["xwininfo", "-root", "-tree"], env=env, text=True)
        match = re.search(r'(0x[0-9a-f]+) "OpenYR', tree)
        if match:
            break
        time.sleep(0.12)
    assert match, "no OpenYR window appeared"
    win = int(match[1], 16)
    x.XSetInputFocus(display, win, 2, 0)
    xt.XTestFakeMotionEvent(display, 0, 2, 2, 0)
    x.XFlush(display)
    geometry = subprocess.check_output(["xwininfo", "-id", hex(win)], env=env, text=True)
    assert "Width: 1280" in geometry and "Height: 800" in geometry
    def key(name):
        code = x.XKeysymToKeycode(display, x.XStringToKeysym(name.encode()))
        assert code
        assert xt.XTestFakeKeyEvent(display, code, 1, 0)
        assert xt.XTestFakeKeyEvent(display, code, 0, 0)
        x.XFlush(display)
        time.sleep(0.4)
    def capture(name):
        path = out / (name + ".png")
        subprocess.run(["import", "-window", hex(win), str(path)], env=env, check=True, timeout=10)
        geometry, colors = subprocess.check_output(
            ["identify", "-format", "%wx%h %k", str(path)], text=True
        ).split()
        assert geometry == "1280x800" and int(colors) > 100, (geometry, colors)
        events.append({"image": path.name, "size": path.stat().st_size,
                       "sha256": hashlib.sha256(path.read_bytes()).hexdigest()})
    time.sleep(2)
    for action in ("Escape", "Tab", "Return", "End"):
        key(action)
    capture("01-previous-selection")
    for action in ("Escape", "Escape"):
        key(action)
    extra = saves / "added-save.oyrsave"
    extra.write_bytes(original)
    inode = seed.stat().st_ino
    key("F5")
    for _ in range(50):
        if seed.stat().st_ino != inode:
            break
        time.sleep(0.1)
    assert seed.stat().st_ino != inode, "F5 did not replace the active save"
    capture("02-quicksave-success")
    for action in ("Escape", "Tab", "Return", "Return"):
        key(action)
    capture("03-no-stale-confirmation")
    for action in ("Home", "Return"):
        key(action)
    capture("04-deliberate-confirmation")
    assert extra.read_bytes() == original
    assert all((saves / f"slot-{i:02}.oyrsave").read_bytes() == original for i in range(1, 11))
    result = {"build": json.loads(receipt.read_text()), "events": events,
              "input": "Linux Xorg and synthetic XTest key events",
              "save_replaced_by_f5": True, "other_saves_preserved": True}
    (out / "capture.json").write_text(json.dumps(result, indent=2) + "\n")
    print(json.dumps(events, indent=2))
finally:
    if native and native.poll() is None:
        os.killpg(native.pid, signal.SIGTERM)
        native.wait(timeout=10)
    if server and server.poll() is None:
        server.terminate()
        server.wait(timeout=10)

"""Exercise OpenYR window close and modifier events in a task-local Xorg session."""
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
out = repo / ".tmp/desktop-modifier-live"
out.mkdir()
receipt = repo / ".tmp/desktop-modifier-build/receipt.json"
run = ["python3", "scripts/proof_build.py", "run", "--receipt", str(receipt), "--",
       "/workspace/game-data/RA2", "EB1.MMX"]
env = dict(os.environ, DISPLAY=":146", XDG_CACHE_HOME=str(out / "cache"))
x = c.CDLL(ctypes.util.find_library("X11"))
xt = c.CDLL(ctypes.util.find_library("Xtst"))
x.XOpenDisplay.argtypes = [c.c_char_p]
x.XOpenDisplay.restype = c.c_void_p
x.XFlush.argtypes = [c.c_void_p]
x.XSetInputFocus.argtypes = [c.c_void_p, c.c_ulong, c.c_int, c.c_ulong]
x.XStringToKeysym.argtypes = [c.c_char_p]
x.XStringToKeysym.restype = c.c_ulong
x.XKeysymToKeycode.argtypes = [c.c_void_p, c.c_ulong]
x.XKeysymToKeycode.restype = c.c_ubyte
x.XInternAtom.argtypes = [c.c_void_p, c.c_char_p, c.c_int]
x.XInternAtom.restype = c.c_ulong
xt.XTestFakeKeyEvent.argtypes = [c.c_void_p, c.c_uint, c.c_int, c.c_ulong]

class ClientMessage(c.Structure):
    _fields_ = [
        ("type", c.c_int), ("serial", c.c_ulong), ("send_event", c.c_int),
        ("display", c.c_void_p), ("window", c.c_ulong), ("message_type", c.c_ulong),
        ("format", c.c_int), ("data", c.c_long * 5)
    ]

class Event(c.Union):
    _fields_ = [("message", ClientMessage), ("pad", c.c_long * 24)]

x.XSendEvent.argtypes = [c.c_void_p, c.c_ulong, c.c_int, c.c_long, c.POINTER(Event)]
x.XSendEvent.restype = c.c_int
server = native = None
events = []
try:
    server = subprocess.Popen(
        ["/usr/lib/xorg/Xorg", env["DISPLAY"], "-config", str(repo / ".tmp/desktop-xorg.conf"),
         "-logfile", str(out / "xorg-detail.log"), "-noreset", "-nolisten", "tcp", "-ac"],
        env=env, stdout=(out / "xorg.log").open("w"), stderr=subprocess.STDOUT,
    )
    for _ in range(50):
        assert server.poll() is None, "Xorg exited"
        display = x.XOpenDisplay(env["DISPLAY"].encode())
        if display:
            break
        time.sleep(0.1)
    assert display, "task-local Xorg failed to respond"
    for modifier in ("Alt_L", "Super_L"):
        native = subprocess.Popen(run, env=env,
                                  stdout=(out / (modifier + ".log")).open("w"),
                                  stderr=subprocess.STDOUT, start_new_session=True)
        for _ in range(250):
            assert native.poll() is None, "native app exited at startup"
            tree = subprocess.check_output(["xwininfo", "-root", "-tree"], env=env, text=True)
            match = re.search(r'(0x[0-9a-f]+) "OpenYR', tree)
            if match:
                break
            time.sleep(0.1)
        assert match, "no OpenYR window appeared"
        win = int(match[1], 16)
        x.XSetInputFocus(display, win, 2, 0)
        x.XFlush(display)
        def key(name, down):
            code = x.XKeysymToKeycode(display, x.XStringToKeysym(name.encode()))
            assert code
            assert xt.XTestFakeKeyEvent(display, code, down, 0)
            x.XFlush(display)
        def snapshot(name):
            path = out / f"{modifier}-{name}.png"
            subprocess.run(["import", "-window", hex(win), str(path)], env=env,
                           check=True, timeout=10)
            geometry, colors = subprocess.check_output(
                ["identify", "-format", "%wx%h %k", str(path)], text=True
            ).split()
            assert geometry == "1280x800" and int(colors) > 100, (geometry, colors)
            return path
        time.sleep(2)
        key(modifier, True)
        time.sleep(0.3)
        event = Event()
        event.message = ClientMessage(
            33, 0, 1, display, win, x.XInternAtom(display, b"WM_PROTOCOLS", False), 32,
            (c.c_long * 5)(x.XInternAtom(display, b"WM_DELETE_WINDOW", False), 0, 0, 0, 0)
        )
        assert x.XSendEvent(display, win, False, 0, c.byref(event))
        x.XFlush(display)
        time.sleep(0.7)
        before = snapshot("abort-before-enter")
        key("Return", True)
        key("Return", False)
        time.sleep(0.7)
        assert native.poll() is None, f"{modifier}+Enter quit unexpectedly"
        after = snapshot("abort-after-modified-enter")
        compare = subprocess.run(["compare", "-metric", "AE", str(before), str(after), "null:"],
                                 capture_output=True, text=True)
        assert compare.returncode == 0 and compare.stderr.strip() == "0", compare.stderr
        key(modifier, False)
        time.sleep(0.25)
        key("Return", True)
        key("Return", False)
        assert native.wait(timeout=10) == 0, "plain Enter should quit"
        events.append({
            "modifier": modifier, "changed_pixels": 0,
            "modified_enter_kept_process_alive": True, "plain_enter_exit_code": 0,
            "snapshots": [{"path": p.name, "size": p.stat().st_size,
                           "sha256": hashlib.sha256(p.read_bytes()).hexdigest()}
                          for p in [before, after]],
        })
    record = {"build": json.loads(receipt.read_text()), "platform": "Linux Xorg and XTest",
              "events": events}
    (out / "capture.json").write_text(json.dumps(record, indent=2) + "\n")
    print(json.dumps(events, indent=2), flush=True)
finally:
    if native and native.poll() is None:
        os.killpg(native.pid, signal.SIGTERM)
        native.wait(timeout=10)
    if server and server.poll() is None:
        server.terminate()
        server.wait(timeout=10)

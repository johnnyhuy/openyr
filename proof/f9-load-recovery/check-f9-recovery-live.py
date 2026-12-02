"""Verify failed F9 load recovery in a live EB1 window."""
import ctypes
import ctypes.util
import hashlib
import json
import os
from pathlib import Path
import re
import signal
import subprocess
import time

output = Path(".tmp/f9-recovery-live")
output.mkdir()
receipt = Path(".tmp/runtime-561/receipt.json")
environment = dict(
    os.environ, DISPLAY=":180", XDG_CACHE_HOME=str(output.resolve() / "cache")
)
x11 = ctypes.CDLL(ctypes.util.find_library("X11"))
x11.XOpenDisplay.argtypes = [ctypes.c_char_p]
x11.XOpenDisplay.restype = ctypes.c_void_p
x11.XCloseDisplay.argtypes = [ctypes.c_void_p]
x11.XSetInputFocus.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_int, ctypes.c_ulong]
x11.XStringToKeysym.argtypes = [ctypes.c_char_p]
x11.XStringToKeysym.restype = ctypes.c_ulong
x11.XKeysymToKeycode.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
x11.XKeysymToKeycode.restype = ctypes.c_ubyte
x11.XSync.argtypes = [ctypes.c_void_p, ctypes.c_int]
xtest = ctypes.CDLL(ctypes.util.find_library("Xtst"))
xtest.XTestFakeKeyEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint, ctypes.c_int, ctypes.c_ulong]


def key(display, name):
    code = x11.XKeysymToKeycode(display, x11.XStringToKeysym(name.encode()))
    assert code
    for pressed in (True, False):
        assert xtest.XTestFakeKeyEvent(display, code, pressed, 0)
        x11.XSync(display, False)
        time.sleep(0.08)


def command(*args):
    return subprocess.check_output(args, env=environment, timeout=10)


def stop(process, process_group=False):
    if process.poll() is None:
        if process_group:
            os.killpg(process.pid, signal.SIGTERM)
        else:
            process.terminate()
        process.wait(timeout=10)


def screenshot(window, path):
    command("import", "-window", window, "-strip", str(path))
    assert command("identify", "-format", "%wx%h", str(path)) == b"1280x800"
    pixels = command("convert", str(path), "-depth", "8", "rgb:-")
    assert len(pixels) == 1280 * 800 * 3
    return hashlib.sha256(pixels).hexdigest()


def tick(window):
    title = command("xprop", "-id", window, "_NET_WM_NAME").decode()
    match = re.search(r"\| tick ([0-9]+) \|", title)
    return int(match[1]) if match else 0


records = {}
fixture = output / "Named checkpoint.oyrsave"
launch = [
    "python3", "scripts/proof_build.py", "run", "--receipt", str(receipt), "--",
    os.environ["OPENYR_GAMEDIR"], "EB1.MMX",
]
with (output / "fixture.txt").open("w") as log:
    subprocess.run(
        [*launch, "--save", str(fixture)], env=environment, stdout=log,
        stderr=subprocess.STDOUT, timeout=60, check=True,
    )
saved = fixture.read_bytes()
server = subprocess.Popen(
    ["/usr/lib/xorg/Xorg", environment["DISPLAY"], "-config",
     str(Path(".tmp/quickload-recovery-xorg.conf").resolve()), "-logfile",
     str(output.resolve() / "xorg-detail.log"), "-noreset", "-nolisten", "tcp", "-ac"],
    env=environment, stdout=(output / "xorg.log").open("w"), stderr=subprocess.STDOUT,
)
display = None
try:
    for _ in range(70):
        assert server.poll() is None, "Xorg exited"
        display = x11.XOpenDisplay(environment["DISPLAY"].encode())
        if display:
            break
        time.sleep(0.1)
    assert display, "Xorg did not respond"
    log_path = output / "native.txt"
    with log_path.open("w") as log:
        native = subprocess.Popen(
            [*launch, "--load", str(fixture)],
            env=environment, stdout=log, stderr=subprocess.STDOUT, start_new_session=True,
        )
    try:
        for _ in range(300):
            assert native.poll() is None, "OpenYR exited"
            windows = command("xwininfo", "-root", "-tree").decode()
            match = re.search(r'(0x[0-9a-f]+) "OpenYR:', windows)
            if match and "left-click select/order" in log_path.read_text() and tick(match[1]):
                break
            time.sleep(0.1)
        else:
            raise RuntimeError("OpenYR did not open EB1")
        window = match[1]
        x11.XSetInputFocus(display, int(window, 16), 2, 0)
        x11.XSync(display, False)
        time.sleep(0.25)
        backup = fixture.with_suffix(".offline")
        fixture.rename(backup)
        try:
            key(display, "F9")
            time.sleep(0.25)
            paused_tick = tick(window)
            assert paused_tick > 0
            confirm_path = output / "f9-confirmation.png"
            prompt = screenshot(window, confirm_path)
            key(display, "Return")
            time.sleep(0.9)
            error_path = output / "f9-error.png"
            error = screenshot(window, error_path)
            assert prompt != error
            assert tick(window) == paused_tick, "failed load advanced the match"
            key(display, "Escape")
            for _ in range(50):
                resumed_tick = tick(window)
                if resumed_tick > paused_tick:
                    break
                time.sleep(0.08)
            else:
                raise RuntimeError("dismissing the load error did not resume the match")
            after_path = output / "f9-resumed.png"
            after = screenshot(window, after_path)
            assert after != error and after != prompt
            assert backup.read_bytes() == saved and not fixture.exists()
        finally:
            backup.rename(fixture)
        assert fixture.read_bytes() == saved
        records = {
            "confirmation": confirm_path.name, "diagnostic": error_path.name,
            "resumed": after_path.name, "paused_tick": paused_tick,
            "resumed_tick": resumed_tick, "confirmation_rgb_sha256": prompt,
            "diagnostic_rgb_sha256": error, "resumed_rgb_sha256": after,
        }
    finally:
        stop(native, process_group=True)
finally:
    if display:
        x11.XCloseDisplay(display)
    stop(server)

report = {
    "executor": "Linux Xorg, native Winit window and XTest keyboard input",
    "map": "retail EB1.MMX",
    "build": json.loads(receipt.read_text()),
    "recovery": records,
    "save_sha256": hashlib.sha256(saved).hexdigest(),
}
(output / "live-receipt.json").write_text(json.dumps(report, indent=2) + "\n")
print(json.dumps(report, indent=2))

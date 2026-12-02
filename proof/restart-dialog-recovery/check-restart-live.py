"""Verify recovery from a failed Restart in a live EB1 window."""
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

output = Path(".tmp/restart-live")
output.mkdir()
fixtures = Path(".tmp/terminal-fixtures")
receipt = Path(".tmp/runtime-557/receipt.json")
environment = dict(
    os.environ, DISPLAY=":178", XDG_CACHE_HOME=str(output.resolve() / "cache")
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


records = {}
install = output.resolve() / "retail-link"
unavailable = install.with_name("retail-link-offline")
install.symlink_to(Path(os.environ["OPENYR_GAMEDIR"]).resolve(), target_is_directory=True)
server = subprocess.Popen(
    ["/usr/lib/xorg/Xorg", environment["DISPLAY"], "-config",
     str(Path(".tmp/restart-xorg.conf").resolve()), "-logfile",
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
    for result in ("won", "lost"):
        fixture = fixtures / f"{result}.oyrsave"
        saved = fixture.read_bytes()
        native_log = output / f"{result}-native.txt"
        with native_log.open("w") as log:
            native = subprocess.Popen(
                ["python3", "scripts/proof_build.py", "run", "--receipt", str(receipt), "--",
                 str(install), "EB1.MMX", "--load", str(fixture)],
                env=environment, stdout=log, stderr=subprocess.STDOUT, start_new_session=True,
            )
        try:
            for _ in range(300):
                assert native.poll() is None, f"{result}: OpenYR exited"
                windows = command("xwininfo", "-root", "-tree").decode()
                match = re.search(r'(0x[0-9a-f]+) "OpenYR:', windows)
                if match and "left-click select/order" in native_log.read_text():
                    break
                time.sleep(0.1)
            else:
                raise RuntimeError(f"{result}: OpenYR did not open EB1")
            window = match[1]
            x11.XSetInputFocus(display, int(window, 16), 2, 0)
            x11.XSync(display, False)
            time.sleep(0.25)
            frame = output / f"{result}-before.png"
            for _ in range(40):
                first = screenshot(window, frame)
                colors = int(command("identify", "-format", "%k", str(frame)))
                if colors > 64:
                    break
                time.sleep(0.1)
            else:
                raise RuntimeError(f"{result}: no painted frame")
            # Remove only the private link. The supplied retail install is untouched.
            install.rename(unavailable)
            try:
                key(display, "Return")
                time.sleep(1)
                diagnostic = output / f"{result}-restart-error.png"
                error = screenshot(window, diagnostic)
                assert error != first
                key(display, "Escape")
                time.sleep(0.35)
                returned = output / f"{result}-returned.png"
                assert screenshot(window, returned) == first
            finally:
                unavailable.rename(install)
            assert fixture.read_bytes() == saved
            records[result] = {
                "before": frame.name, "error": diagnostic.name,
                "returned": returned.name, "result_rgb_sha256": first,
                "error_rgb_sha256": error, "save_sha256": hashlib.sha256(saved).hexdigest(),
            }
        finally:
            stop(native, process_group=True)
finally:
    if display:
        x11.XCloseDisplay(display)
    stop(server)

assert records["won"]["result_rgb_sha256"] != records["lost"]["result_rgb_sha256"]
report = {
    "executor": "Linux Xorg, native Winit window and XTest keyboard input",
    "map": "retail EB1.MMX",
    "build": json.loads(receipt.read_text()),
    "restored_saves": records,
}
(output / "live-receipt.json").write_text(json.dumps(report, indent=2) + "\n")
print(json.dumps(report, indent=2))

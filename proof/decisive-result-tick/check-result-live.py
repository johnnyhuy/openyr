"""Verify finished EB1 saves in the real OpenYR window on Xorg."""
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

output = Path(".tmp/result-live")
output.mkdir()
fixtures = Path(".tmp/terminal-fixtures")
receipt = Path(".tmp/runtime-553-verified/receipt.json")
environment = dict(
    os.environ, DISPLAY=":177", XDG_CACHE_HOME=str(output.resolve() / "cache")
)
x11 = ctypes.CDLL(ctypes.util.find_library("X11"))
x11.XOpenDisplay.argtypes = [ctypes.c_char_p]
x11.XOpenDisplay.restype = ctypes.c_void_p
x11.XCloseDisplay.argtypes = [ctypes.c_void_p]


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
server = subprocess.Popen(
    ["/usr/lib/xorg/Xorg", environment["DISPLAY"], "-config",
     str(Path(".tmp/result-xorg.conf").resolve()), "-logfile",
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
                 os.environ["OPENYR_GAMEDIR"], "EB1.MMX", "--load", str(fixture)],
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
            frame = output / f"{result}-startup.png"
            for _ in range(40):
                first = screenshot(window, frame)
                colors = int(command("identify", "-format", "%k", str(frame)))
                if colors > 64:
                    break
                time.sleep(0.1)
            else:
                raise RuntimeError(f"{result}: no painted frame")
            time.sleep(1)
            after = output / f"{result}-after-one-second.png"
            assert screenshot(window, after) == first
            title = command("xprop", "-id", window, "_NET_WM_NAME").decode()
            assert "OpenYR: EB1.MMX" in title
            assert "| tick " not in title, f"{result}: the native tick loop changed the title"
            assert "OpenYR: match OpenYR:" not in native_log.read_text()
            assert fixture.read_bytes() == saved
            records[result] = {
                "frame": frame.name, "bytes": frame.stat().st_size,
                "frame_sha256": hashlib.sha256(frame.read_bytes()).hexdigest(),
                "rgb_sha256": first,
                "save_sha256": hashlib.sha256(saved).hexdigest(),
                "window_title": title.strip(),
            }
        finally:
            stop(native, process_group=True)
finally:
    if display:
        x11.XCloseDisplay(display)
    stop(server)

assert records["won"]["rgb_sha256"] != records["lost"]["rgb_sha256"]
report = {
    "executor": "Linux Xorg and native Winit window",
    "map": "retail EB1.MMX",
    "build": json.loads(receipt.read_text()),
    "restored_saves": records,
}
(output / "live-receipt.json").write_text(json.dumps(report, indent=2) + "\n")
print(json.dumps(report, indent=2))

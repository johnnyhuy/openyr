"""Verify cursor families in the native radar hover path on retail Bering Strait."""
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

out = Path(".tmp/radar-565-live")
out.mkdir()
proof = Path(".tmp/cursor-fixed")
receipt = Path(".tmp/runtime-565/receipt.json")
fixture = proof / "bering-active.oyrsave"
layout = json.loads((proof / "bering-receipt.json").read_text())
fixture_sha = hashlib.sha256(fixture.read_bytes()).hexdigest()
env = dict(os.environ, DISPLAY=":183", XDG_CACHE_HOME=str(out / "cache"))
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
xt.XTestFakeKeyEvent.argtypes = [c.c_void_p, c.c_uint, c.c_int, c.c_ulong]

def run(*args, **kwargs):
    return subprocess.run(args, env=env, check=True, timeout=10, **kwargs)

def key(name, pressed):
    code = x.XKeysymToKeycode(display, x.XStringToKeysym(name.encode()))
    assert code
    assert xt.XTestFakeKeyEvent(display, code, pressed, 0)
    x.XFlush(display)

def hover(pos):
    assert xt.XTestFakeMotionEvent(display, 0, *map(int, pos), 0)
    x.XFlush(display)
    time.sleep(0.25)

def color_masks(path, pos):
    x, y = map(int, pos)
    with Image.open(path) as im:
        pixels = im.convert("RGB").crop((max(1112, x - 27), y - 21, x + 28, y + 22))
        mask = [set(), set()]
        for index, (r, g, b) in enumerate(pixels.get_flattened_data()):
            if r > 105 and g <= 18 and b <= 18:
                mask[0].add(index)
            if g > 105 and r <= 18 and b <= 18:
                mask[1].add(index)
    return mask

def record(name, frame, pos, counts):
    events.append({"event": name, "frame": frame.name, "position": pos,
                   "red_pixels": counts[0], "green_pixels": counts[1],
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
        ["/usr/lib/xorg/Xorg", env["DISPLAY"], "-config", str(Path(".tmp/radar-565-xorg.conf").resolve()),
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
         env["OPENYR_GAMEDIR"], "XMP26S6.MAP", "--load", str(fixture)],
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
        raise RuntimeError("OpenYR did not enter Bering Strait")
    win = int(match[1], 16)
    x.XSetInputFocus(display, win, 2, 0)
    x.XFlush(display)
    time.sleep(0.8)
    blocked_pos = layout["position"]
    reachable_pos = layout["reachable_position"]

    hover(blocked_pos)
    neutral = snapshot("neutral")
    neutral_mask = color_masks(neutral, blocked_pos)
    assert [len(mask) for mask in neutral_mask] == [0, 0]
    record("empty-selection", neutral, blocked_pos, [0, 0])

    key("p", True)
    time.sleep(0.08)
    key("p", False)
    time.sleep(0.3)
    blocked_frame = snapshot("blocked")
    expected = color_masks(proof / "1280x800-blocked.png", blocked_pos)
    assert min(map(len, expected)) > 80
    assert color_masks(blocked_frame, blocked_pos) == expected, "blocked cursor pixels differ"
    record("blocked", blocked_frame, blocked_pos, list(map(len, expected)))

    hover(reachable_pos)
    move = snapshot("move")
    move_counts = list(map(len, color_masks(move, reachable_pos)))
    assert move_counts[0] == 0 and move_counts[1] > 35, move_counts
    record("move", move, reachable_pos, move_counts)

    key("Control_L", True)
    key("Shift_L", True)
    time.sleep(0.25)
    attack = snapshot("attack-move")
    attack_counts = list(map(len, color_masks(attack, reachable_pos)))
    assert min(attack_counts) > 35, attack_counts
    record("attack-move", attack, reachable_pos, attack_counts)
    key("Shift_L", False)
    key("Control_L", False)

    time.sleep(0.25)
    released = snapshot("move-after-release")
    release_counts = list(map(len, color_masks(released, reachable_pos)))
    assert release_counts[0] == 0 and release_counts[1] > 35, release_counts
    record("move-after-release", released, reachable_pos, release_counts)
    assert hashlib.sha256(fixture.read_bytes()).hexdigest() == fixture_sha
    report = {
        "build": json.loads(receipt.read_text()),
        "platform": "Linux Xorg live Winit window and XTest key and pointer events",
        "radar_target": layout,
        "loaded_fixture_sha256": fixture_sha,
        "sample": "cursor canvas clipped to sidebar, red/green color masks",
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

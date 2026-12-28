#!/usr/bin/env python3
"""Check OpenYR menu presentation and resize on a Linux X11 software GL display."""

import argparse
import hashlib
import os
import struct
import subprocess
import sys
import tempfile
import time
from pathlib import Path

import proof_build

MENU_SIZE = (800, 600)
INITIAL_SIZE = (1280, 800)
RESIZED_SIZE = (960, 640)


def write_fixture(directory):
    archive = struct.pack("<HIII", 1, 1, 1, 0) + struct.pack("<I", 1) + bytes(1)
    for name in ("ra2.mix", "ra2md.mix"):
        (directory / name).write_bytes(archive)
    # One silent 8x8 BIKi frame with skip blocks and a terminal index.
    frame = bytes(4) + ((1 << 92) | (1 << 102)).to_bytes(24, "little") * 3
    start = 52
    end = start + len(frame)
    header = struct.pack("<10I", end - 8, 1, len(frame), 1, 8, 8, 1, 1, 0, 0)
    (directory / "RA2TS_L.BIK").write_bytes(
        b"BIKi" + header + struct.pack("<2I", start | 1, end) + frame
    )


def output_of(*command):
    return subprocess.check_output(command, timeout=8)


def window_for(pid):
    result = subprocess.run(
        ["xdotool", "search", "--onlyvisible", "--all", "--pid", str(pid), "--name", "^OpenYR$"],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        check=False,
        timeout=8,
    )
    if result.returncode and result.stderr:
        raise RuntimeError(result.stderr.decode(errors="replace").strip())
    windows = result.stdout.split()
    if len(windows) == 1:
        return windows[0].decode("ascii")
    return None


def menu_pixels(window, path, size):
    subprocess.run(["import", "-silent", "-window", window, f"PNG24:{path}"], check=True, timeout=8)
    width, height = size
    if output_of("identify", "-format", "%w %h", str(path)) != f"{width} {height}".encode():
        return None
    panel_width, panel_height = MENU_SIZE
    x = (width - panel_width) // 2
    y = (height - panel_height) // 2
    pixels = output_of(
        "convert", str(path), "-crop", f"{panel_width}x{panel_height}+{x}+{y}",
        "+repage", "-depth", "8", "rgb:-",
    )
    pixel_count = panel_width * panel_height
    if len(pixels) != pixel_count * 3 or pixels == pixels[:3] * pixel_count:
        return None
    return pixels


def wait_for(process, log_path, description, probe):
    deadline = time.monotonic() + 20
    while time.monotonic() < deadline:
        if (status := process.poll()) is not None:
            with log_path.open("rb") as log:
                log.seek(max(0, log_path.stat().st_size - 4096))
                detail = log.read().decode(errors="replace").strip()
            raise RuntimeError(f"OpenYR exited with status {status} before {description}\n{detail}")
        if result := probe():
            return result
        time.sleep(0.2)
    raise RuntimeError(f"Timed out waiting for {description}. See {log_path}.")


def check_window(process, log_path, output):
    window = wait_for(process, log_path, "the X11 window", lambda: window_for(process.pid))
    before = wait_for(
        process, log_path, "the first menu frame",
        lambda: menu_pixels(window, output / "startup.png", INITIAL_SIZE),
    )
    print("The native window presented a 1280 x 800 frame.", flush=True)
    subprocess.run(
        ["xdotool", "windowsize", window, *map(str, RESIZED_SIZE)], check=True, timeout=8
    )
    wait_for(
        process, log_path, "the same menu at 960 x 640",
        lambda: menu_pixels(window, output / "resized.png", RESIZED_SIZE) == before,
    )
    print(f"960 x 640 redraw preserved all 480,000 menu pixels. SHA256 {hashlib.sha256(before).hexdigest()}")
    # Click Single Player at its client-relative location on the resized menu.
    subprocess.run(
        [
            "xdotool", "windowfocus", "--sync", window,
            "mousemove", "--window", window, "746", "234",
            "sleep", "0.1", "mousedown", "1", "sleep", "0.08", "mouseup", "1",
            "sleep", "0.1", "mousemove", "--window", window, "120", "555",
        ],
        check=True,
        timeout=8,
    )

    # Check another row, away from the clicked control and any pointer highlight.
    row = slice(3 * 241 * MENU_SIZE[0], 3 * 283 * MENU_SIZE[0])

    def single_player():
        pixels = menu_pixels(window, output / "single-player.png", RESIZED_SIZE)
        return pixels is not None and pixels[row] != before[row]

    wait_for(process, log_path, "the result of a Single Player click", single_player)
    print("Single Player redrew after a fresh click in the resized window.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", type=Path, default=Path(__file__).resolve().parent.parent)
    parser.add_argument("--receipt", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    try:
        if sys.platform != "linux" or not os.environ.get("DISPLAY"):
            raise RuntimeError("Use a Linux X11 session with a DISPLAY.")
        program = proof_build.verify(args.repo, args.receipt)
        print(f"Verified {program}", flush=True)
        args.output.mkdir()
        log_path = args.output / "openyr.log"
        with tempfile.TemporaryDirectory(prefix="fixture-", dir=args.output) as directory:
            write_fixture(Path(directory))
            env = dict(
                os.environ, OPENYR_GAMEDIR=str(Path(directory).resolve()),
                WGPU_BACKEND="gl", LIBGL_ALWAYS_SOFTWARE="1",
            )
            env.pop("WAYLAND_DISPLAY", None)
            env.pop("WAYLAND_SOCKET", None)
            with log_path.open("wb") as log:
                process = subprocess.Popen([str(program)], cwd=args.repo, env=env, stdout=log, stderr=log)
            try:
                check_window(process, log_path, args.output)
            finally:
                if process.poll() is None:
                    process.terminate()
                try:
                    process.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait()
    except (RuntimeError, proof_build.ProofError, OSError, subprocess.SubprocessError) as error:
        print(f"error: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())

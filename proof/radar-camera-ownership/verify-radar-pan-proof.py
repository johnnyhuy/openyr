"""Recheck the stored live capture and radar outline pixels."""
from hashlib import sha256
import json
from pathlib import Path
import subprocess

out = Path(".tmp/radar-pan-live")
data = json.loads((out / "live-receipt.json").read_text())
region = data["radar_outline_region"]
masks = []
for frame in data["captures"]:
    path = out / frame["frame"]
    png = path.read_bytes()
    assert len(png) == frame["bytes"]
    assert sha256(png).hexdigest() == frame["sha256"]
    rgb = subprocess.check_output([
        "convert", str(path), "-crop", region, "+repage", "-depth", "8", "rgb:-"
    ])
    assert len(rgb) == 140 * 104 * 3
    mask = bytes(rgb[i:i+3] == b"\xff\xff\xff" for i in range(0, len(rgb), 3))
    assert sum(mask) == frame["radar_outline_white_pixels"]
    assert sha256(mask).hexdigest() == frame["radar_outline_sha256"]
    masks.append(mask)
initial, boundary, blocked, after_key_up = masks
assert initial != boundary
assert boundary == blocked
assert after_key_up != blocked and sum(after_key_up) > 20
print("Four PNG sizes, SHA256 hashes and outline masks verified.")
print("The held-arrow radar click kept exactly the same outline. The fresh click moved it.")

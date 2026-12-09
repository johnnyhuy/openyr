import pathlib
import random
import statistics
import struct
import subprocess
import sys
import time
import zlib

root = pathlib.Path(".tmp/mount-bench")
root.mkdir(exist_ok=True)
count = 4095

def mix_id(name):
    raw = name.upper().encode("ascii")
    trailing = len(raw) % 4
    if trailing:
        raw += bytes([trailing]) + bytes([raw[-trailing]]) * (3 - trailing)
    return zlib.crc32(raw)

def archive(label):
    names = [f"PART{label:02}_{index:04}.TXT" for index in range(count)]
    ids = sorted(mix_id(name) for name in names)
    assert len(set(ids)) == count
    header = struct.pack("<HI", count, count)
    index = b"".join(struct.pack("<III", id_, offset, 1) for offset, id_ in enumerate(ids))
    return header + index + bytes([label]) * count, names

for label in range(16):
    contents, names = archive(label)
    (root / f"EXPANDMD{label:02}.MIX").write_bytes(contents)

bins = [pathlib.Path(arg).resolve() for arg in sys.argv[1:]]
names = ["PART00_0000.TXT", "PART03_0256.TXT", "PART15_4094.TXT", "MISSING.TXT"]
args = ["vfs", str(root.resolve()), *names]
times = {binary: [] for binary in bins}
output = {}
for binary in bins:
    output[binary] = subprocess.check_output([str(binary), *args])
for _ in range(7):
    order = list(bins)
    random.Random(_).shuffle(order)
    for binary in order:
        start = time.perf_counter()
        result = subprocess.check_output([str(binary), *args])
        times[binary].append(time.perf_counter() - start)
        assert result == output[binary]

assert len(set(output.values())) == 1
orders = {subprocess.check_output([str(binary), *args[:2]]) for binary in bins}
assert len(orders) == 1
mount_order = next(iter(orders)).decode().splitlines()[1:]
assert len(mount_order) == 16
assert all(line.strip().endswith(f"EXPANDMD{label:02}.MIX")
           for line, label in zip(mount_order, range(15, -1, -1)))
decoded = output[bins[0]].decode()
for name, label in zip(names[:3], [0, 3, 15]):
    assert any(name in line and f"EXPANDMD{label:02}.MIX" in line for line in decoded.splitlines())
assert any(names[3] in line for line in decoded.splitlines())
print("16 authored classic archives with 4,095 entries each.")
print("Mount order and lookup output matched byte-for-byte.")
print(decoded)
for binary in bins:
    samples = [round(duration * 1000, 3) for duration in times[binary]]
    print(f"{binary.name}: median {statistics.median(samples):.3f} ms, samples {samples}")
if len(bins) == 2:
    print(f"Median process speedup: {statistics.median(times[bins[0]]) / statistics.median(times[bins[1]]):.1f}x")

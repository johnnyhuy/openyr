from collections import Counter
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import struct
import subprocess
import sys


def stress():
    print("$ cargo test --locked -p mix-dump --tests --no-run --message-format=json", flush=True)
    built = subprocess.check_output([
        "cargo", "test", "--locked", "-p", "mix-dump", "--tests", "--no-run",
        "--message-format=json",
    ])
    executables = {}
    for line in built.splitlines():
        artifact = json.loads(line)
        target = artifact.get("target", {})
        if artifact.get("executable") and target.get("kind") == ["test"]:
            executables[target["name"]] = artifact["executable"]

    runs = ["closed_stdout"] * 64
    for index in (8, 16, 24, 32, 40, 48, 56, 64):
        runs.insert(index, "cli")

    def check(name):
        argv = [executables[name], "--test-threads=5"]
        result = subprocess.run(argv, capture_output=True, text=True, timeout=30)
        if result.returncode:
            print(result.stdout)
            print(result.stderr, file=sys.stderr)
            result.check_returncode()
        return name

    with ThreadPoolExecutor(max_workers=8) as pool:
        count = Counter(pool.map(check, runs))
    print(f"Passed {count['closed_stdout']} isolated closed-output runs and {count['cli']} concurrent general CLI runs with 8 workers.")


def probe():
    receipt = ".tmp/proof-build-closed-stdout/receipt.json"
    subprocess.run(["python3", "scripts/proof_build.py", "verify", "--receipt", receipt], check=True)
    archive = Path(".tmp/malformed-wave.mix")
    archive.write_bytes(struct.pack("<HIIII", 1, 4, 1, 0, 4) + b"RIFF")
    program = Path(receipt).parent / "program"
    args = [str(program), "scan", str(archive)]
    expected = b"error: archive scan found 1 parser error(s)\n"

    normal = subprocess.run(args, capture_output=True, timeout=10)
    assert normal.returncode == 1 and normal.stderr == expected, normal
    assert b"errors (1):" in normal.stdout, normal
    print(f"Normal scan reported the parser error and wrote {len(normal.stdout)} bytes.", flush=True)

    reader, writer = os.pipe()
    with subprocess.Popen(
        [sys.executable, "-c", "import os, sys; os.fstat(int(sys.argv[1])); sys.stdin.buffer.read()", str(reader)],
        pass_fds=(reader,), stdin=subprocess.PIPE,
    ) as keeper:
        os.close(reader)
        try:
            held = subprocess.run(args, stdout=writer, stderr=subprocess.PIPE, timeout=10)
            assert held.returncode == 1 and held.stderr == expected, held
            print("An unrelated child held the only reader. The scan reached the reported parser error.", flush=True)
        finally:
            os.close(writer)
            keeper.communicate(timeout=10)

    reader, writer = os.pipe()
    os.close(reader)
    try:
        closed = subprocess.run(args, stdout=writer, stderr=subprocess.PIPE, timeout=10)
        assert closed.returncode == 0 and not closed.stderr, closed
        print("The same scan exited 0 with empty stderr after the only reader was closed.")
    finally:
        os.close(writer)


if sys.argv[1:] == ["stress"]:
    stress()
elif sys.argv[1:] == ["probe"]:
    probe()
else:
    raise SystemExit("usage: check-closed-stdout.py stress|probe")

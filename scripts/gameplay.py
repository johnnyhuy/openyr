"""Read-only gameplay checks. Run from the repository root via mise."""

import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

GROUPS = {
    "movement",
    "animation",
    "rendering",
    "combat",
    "audio",
    "replay",
    "save-load",
    "determinism",
}
SIM = Path("crates/yr-sim")
# Reviewed retail arithmetic in docs/formats/native-kernels.md. No update command.
NATIVE = "8788ea784fc39afdd3cca79ee11086658af0d0e20e4d6d459e4a0a3c9f2c48cd"


def require(ok, message):
    if not ok:
        raise ValueError(message)


def guard(source, native=False):
    # Screen explicit spellings, including imports, before aliases are used.
    code = re.sub(
        r'r(#+)".*?"\1|//[^\n]*|"(?:\\.|[^"\\])*"', " ", source, flags=re.DOTALL
    )
    rules = {
        "clock": r"\b(Instant|SystemTime|UNIX_EPOCH|clock_gettime|time_now|now)\b",
        "randomness": r"\b(rand|rand_core|random|thread_rng|getrandom|RandomState|fastrand)\b",
        "unordered collection": r"\b(HashMap|HashSet|hash_map|hash_set|par_iter)\b",
        "float": r"\bf(?:32|64)\b|\b[\d_]+(?:\.(?![.a-zA-Z_])|[eE][+-]?\d|_?f(?:32|64)\b)",
    }
    if native:
        require(
            hashlib.sha256(source.encode()).hexdigest() == NATIVE,
            "review native kernels",
        )
        del rules["float"]
    for name, pattern in rules.items():
        match = re.search(pattern, code)
        if match:
            raise ValueError(f"{name}: {match[0]}")


def dependencies(manifest):
    for table in [manifest, *manifest.get("target", {}).values()]:
        for key in ("dependencies", "build-dependencies"):
            for name, spec in table.get(key, {}).items():
                package = spec.get("package", name) if isinstance(spec, dict) else name
                require(
                    package in {"serde", "serde_json", "yr-rules"},
                    f"sim dependency {package}",
                )


def architecture():
    dependencies(tomllib.loads((SIM / "Cargo.toml").read_text()))
    src = SIM / "src"
    require((src / "lib.rs").is_file() and (src / "native.rs").is_file(), "missing sim")
    for path in sorted(src.rglob("*.rs")):
        try:
            source = path.read_text()
            if path == src / "save.rs":
                # Existing hostile JSON fixture for fractional coordinates.
                source = source.replace('("x", serde_json::json!(1.5)),', "", 1)
            guard(source, path == src / "native.rs")
        except ValueError as error:
            raise ValueError(f"{path}: {error}") from error
    print("Simulation guard passed")


def check_evidence(value):
    require(isinstance(value, str), "expected an evidence path")
    path = Path(value)
    require(
        path.is_relative_to("docs/formats")
        and ".." not in path.parts
        and path.resolve().is_relative_to(Path("docs/formats").resolve())
        and path.is_file()
        and path.stat().st_size > 0,
        f"expected a non-empty file under docs/formats, got {value!r}",
    )


def register(rows):
    groups = set()
    tests = set()
    fields = {"scope", "state", "issue", "evidence", "groups", "target", "test"}
    for index, row in enumerate(rows, 1):
        where = f"scenario {index} ({row.get('scope', '')})"
        unknown = row.keys() - fields
        require(not unknown, f"{where}: unknown fields {sorted(unknown)}")
        scope = row.get("scope")
        require(isinstance(scope, str) and scope.strip(), f"{where}: missing scope")
        state = row.get("state")
        require(
            state in ("verified", "implemented", "approximate", "missing", "regressed"),
            f"{where}: invalid state {state!r}",
        )
        if "issue" in row or state in ("missing", "regressed"):
            issue = row.get("issue")
            require(
                type(issue) is int and issue > 0,
                f"{where}: expected a positive issue number",
            )
        if "evidence" in row or state == "verified":
            try:
                check_evidence(row.get("evidence"))
            except ValueError as error:
                raise ValueError(f"{where}: {error}") from error
        if state == "missing":
            require(
                "test" not in row and "target" not in row,
                f"{where}: missing coverage has a test",
            )
            continue
        selected = row.get("groups")
        require(
            isinstance(selected, list)
            and selected
            and all(isinstance(group, str) and group in GROUPS for group in selected)
            and len(set(selected)) == len(selected),
            f"{where}: invalid groups {selected!r}",
        )
        target = row.get("target")
        require(
            isinstance(target, str)
            and re.fullmatch(r"yr-(app|sim|render) --(lib|(?:bin|test) [\w-]+)", target),
            f"{where}: invalid target {target!r}",
        )
        test = row.get("test")
        require(
            isinstance(test, str) and re.fullmatch(r"\w+", test) and test not in tests,
            f"{where}: invalid or duplicate test {test!r}",
        )
        tests.add(test)
        groups.update(selected)
    require(groups == GROUPS, f"absent groups {sorted(GROUPS - groups)}")
    return [row for row in rows if "test" in row]


def check_targets(rows):
    manifest = json.loads(
        subprocess.check_output(
            ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"]
        )
    )
    targets = set()
    for package in manifest["packages"]:
        for target in package["targets"]:
            for kind in target["kind"]:
                if target["test"] and kind in ("bin", "test", "lib"):
                    suffix = "" if kind == "lib" else " " + target["name"]
                    targets.add(f"{package['name']} --{kind}{suffix}")
    for row in rows:
        require(
            row["target"] in targets,
            f"{row['test']}: unknown Cargo target {row['target']}",
        )
    print(f"Gameplay register passed ({len(rows)} tests in {len(GROUPS)} groups)")


def check_results(output, expected):
    passed = re.findall(r"^test (?:\w+::)*(\w+) \.\.\. ok$", output, re.MULTILINE)
    require(expected, "no selected tests")
    for name in expected:
        require(passed.count(name) == 1, f"expected exactly one passing {name}")


def run(args, expected):
    env = os.environ.copy()
    env.setdefault("CARGO_BUILD_JOBS", "2")
    env.setdefault("RUST_TEST_THREADS", "2")
    command = ["cargo", "test", "--locked", *args, "--", "--format", "pretty"]
    with tempfile.TemporaryDirectory(prefix="oy-") as scratch:
        env["TMPDIR"] = scratch
        with subprocess.Popen(
            command, stdout=subprocess.PIPE, text=True, env=env
        ) as child:
            results = []
            for line in child.stdout:
                print(line, end="")
                if line.startswith("test ") and line.endswith(" ... ok\n"):
                    results.append(line)
            if child.wait():
                raise subprocess.CalledProcessError(child.returncode, command)
    check_results("".join(results), expected)


CHUNK = 65536


def compare(before, after):
    for path in (before, after):
        require(path.is_file() and path.stat().st_size, f"missing or empty {path}")
    require(not before.samefile(after), "need distinct proofs")
    size = before.stat().st_size
    offset = 0
    with before.open("rb") as left, after.open("rb") as right:
        while True:
            a, b = left.read(CHUNK), right.read(CHUNK)
            if a != b:
                first = next(
                    (
                        i
                        for i, pair in enumerate(zip(a, b, strict=False))
                        if pair[0] != pair[1]
                    ),
                    min(len(a), len(b)),
                )
                raise ValueError(f"proofs differ at byte {offset + first}")
            if not a:
                break
            offset += len(a)
    require(offset == size == after.stat().st_size, "incomplete proof comparison")
    print(f"Proof bytes match ({offset} bytes)")


def main(task, *args):
    if task == "architecture":
        return architecture()
    if task == "compare":
        return compare(*map(Path, args))
    if task == "installed":
        root = os.environ.get("OPENYR_GAMEDIR")
        require(root and Path(root).is_dir(), "set OPENYR_GAMEDIR to a retail install")
        name = "retail_theme_eva_voices_and_weapon_reports_decode"
        return run(["-p", "yr-app", "--test", "audio", name], [name])
    rows = register(tomllib.loads(Path("docs/gameplay.toml").read_text())["scenario"])
    if task == "register":
        return check_targets(rows)
    if task == "workspace":
        return run(["--workspace"], [row["test"] for row in rows])
    require(task in GROUPS, task)
    for row in rows:
        if task in row["groups"]:
            run(["-p", *row["target"].split(), row["test"]], [row["test"]])


if __name__ == "__main__":
    main(*sys.argv[1:])

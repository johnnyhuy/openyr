"""Build and check the macOS ZIP without game data or release credentials."""

import os
from pathlib import Path
import platform
import plistlib
import subprocess
import tempfile
import tomllib


def require(condition: bool, message: str) -> None:
    if not condition:
        raise SystemExit(message)


def main() -> None:
    require(platform.system() == "Darwin", "The macOS package check requires macOS.")
    repo = Path(__file__).resolve().parents[1]
    with (repo / "Cargo.toml").open("rb") as manifest:
        version = tomllib.load(manifest)["workspace"]["package"]["version"]
    bundle_version = version.split("-")[0].split("+")[0]
    architecture = platform.machine()

    with tempfile.TemporaryDirectory(prefix="openyr-package-") as temporary:
        root = Path(temporary)
        output = root / "ZIP output"
        subprocess.run([repo / "scripts/package-macos.sh", "--archive", output], check=True)
        archive = output / f"OpenYR-{version}-macos-{architecture}.zip"
        require(
            list(output.iterdir()) == [archive],
            f"Expected only {archive.name} in the output directory.",
        )

        extracted = root / "Extracted app"
        subprocess.run(["ditto", "-x", "-k", archive, extracted], check=True)
        app = extracted / "OpenYR.app"
        binary = app / "Contents/MacOS/openyr"
        launcher = app / "Contents/MacOS/launch-openyr"
        info = app / "Contents/Info.plist"
        licence = app / "Contents/Resources/LICENSE"
        signature = app / "Contents/_CodeSignature"
        expected = {binary, launcher, info, licence, signature / "CodeResources"}
        # macOS versions can write different supplemental signature files.
        optional = {
            signature / "CodeDirectory",
            signature / "CodeRequirements",
            signature / "CodeRequirements-1",
            signature / "CodeSignature",
        }
        actual = {path for path in extracted.rglob("*") if path.is_symlink() or not path.is_dir()}
        mismatched = (expected - actual) | (actual - expected - optional)
        mismatched_paths = sorted(str(path.relative_to(extracted)) for path in mismatched)
        require(not mismatched_paths, f"Missing or extra bundle files: {mismatched_paths}")
        require(
            all(path.is_file() and not path.is_symlink() for path in actual),
            "Expected regular bundle files.",
        )
        require(
            licence.read_bytes() == (repo / "LICENSE").read_bytes(),
            "The bundled licence differs from LICENSE.",
        )
        print("Verified the engine-only bundle and GPL licence.", flush=True)

        with info.open("rb") as plist:
            metadata = plistlib.load(plist)
        require(
            metadata.get("CFBundleShortVersionString") == bundle_version,
            "The bundle version differs from Cargo.toml.",
        )
        require(
            metadata.get("CFBundleExecutable") == launcher.name and os.access(launcher, os.X_OK),
            "The bundle launcher is missing or cannot run.",
        )
        for executable in (binary, launcher):
            actual_arch = subprocess.check_output(["lipo", "-archs", executable], text=True).strip()
            require(
                actual_arch == architecture,
                f"Expected {architecture} for {executable.name}, found {actual_arch}.",
            )
        subprocess.run(["codesign", "--verify", "--deep", "--strict", "--verbose", app], check=True)
        print(f"Verified the signature, version {version} and architecture {architecture}.", flush=True)

        env = os.environ | {"OPENYR_GAMEDIR": str(root / "missing-game-data")}
        help_output = subprocess.check_output([binary, "--help"], cwd=root, env=env, text=True)
        require(help_output.startswith("openyr "), "The extracted engine did not print its usage.")
        print("Extracted engine help ran from outside the checkout with no game data.")
        print(help_output.splitlines()[0])

        home = root / "Launcher home"
        log_dir = home / "Library/Logs/OpenYR"
        log_dir.mkdir(parents=True)
        old_log = "Earlier launch\n"
        (log_dir / "openyr.log").write_text(old_log)
        launch = subprocess.run(
            [launcher, "--help"],
            cwd=root,
            env=env | {"HOME": str(home)},
            text=True,
            capture_output=True,
            check=True,
        )
        require(not launch.stdout and not launch.stderr, "The launcher did not redirect output.")
        require(
            (log_dir / "openyr.log").read_text() == help_output,
            "The launch log differs from engine help.",
        )
        require(
            (log_dir / "previous.log").read_text() == old_log,
            "The launcher did not rotate the previous log.",
        )
        print("Verified launcher argument forwarding, output redirection and log rotation.")

        bad_args = [str(root / "Missing game"), "--invalid-option"]
        engine_error = subprocess.run(
            [binary, *bad_args], cwd=root, env=env, text=True, capture_output=True, check=False
        )
        launch_error = subprocess.run(
            [launcher, *bad_args], cwd=root, env=env | {"HOME": str(home)},
            text=True, capture_output=True, check=False,
        )
        require(
            engine_error.returncode == launch_error.returncode == 1 and bool(engine_error.stderr),
            "The launcher did not preserve the engine's failure exit status.",
        )
        require(
            not launch_error.stderr and (log_dir / "openyr.log").read_text() == engine_error.stderr,
            "The launcher did not log the engine's error.",
        )
        print("Verified launcher error logging and engine exit status.")

        blocked_home = root / "Blocked home"
        blocked_home.touch()
        fallback_output = subprocess.check_output(
            [launcher, "--help"],
            cwd=root,
            env=env | {"HOME": str(blocked_home)},
            text=True,
        )
        require(fallback_output == help_output, "The launcher did not fall back to inherited output.")
        print("Verified launcher fallback when the log directory is unavailable.")


if __name__ == "__main__":
    main()

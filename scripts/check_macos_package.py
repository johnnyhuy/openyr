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
        actual_arch = subprocess.check_output(["lipo", "-archs", binary], text=True).strip()
        require(actual_arch == architecture, f"Expected architecture {architecture}, found {actual_arch}.")
        subprocess.run(["codesign", "--verify", "--deep", "--strict", "--verbose", app], check=True)
        print(f"Verified the signature, version {version} and architecture {architecture}.", flush=True)

        help_output = subprocess.check_output(
            [binary, "--help"],
            cwd=root,
            env=os.environ | {"OPENYR_GAMEDIR": str(root / "missing-game-data")},
            text=True,
        )
        require(help_output.startswith("openyr "), "The extracted engine did not print its usage.")
        print("Extracted engine help ran from outside the checkout with no game data.")
        print(help_output.splitlines()[0])


if __name__ == "__main__":
    main()

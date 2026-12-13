"""Exercise the archive script without a certificate or Apple services."""

import os
from pathlib import Path
import subprocess
import tempfile
import unittest


SCRIPT = Path(__file__).with_name("package-macos.sh").resolve()
IDENTITY = "Developer ID Application: Example (TEAMID)"


class ArchiveSigning(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        release = self.root / "release"
        release.mkdir()
        for name in ("openyr", "launch-openyr"):
            (release / name).touch()
        self.log = self.root / "commands"
        self.archive = self.root / "OpenYR-1-macos-arm64.zip"
        self.archive.write_text("previous")
        for name, body in {
            "uname": "echo Darwin",
            "cargo": "echo 'yr-app@1'",
            "lipo": """
case "$2" in
    */launch-openyr) echo "$LAUNCHER_ARCH" ;;
    */openyr) echo arm64 ;;
    *) exit 1 ;;
esac
""",
            "plutil": "exit 0",
            "codesign": """
for arg do printf '<%s>' "$arg" >> "$LOG"; done
echo >> "$LOG"
[ "$(wc -l < "$LOG")" -ne "$FAIL" ]
""",
            "ditto": 'echo new > "$5"',
            # The production script uses the BSD mv -h option.
            "mv": 'exec /bin/mv -f "$2" "$3"',
        }.items():
            tool = self.root / name
            tool.write_text("#!/bin/sh\n" + body + "\n")
            tool.chmod(0o755)

    def package(self, *args, fail=0, launcher_arch="arm64"):
        env = os.environ | {
            "PATH": f"{self.root}:/usr/bin:/bin",
            "CARGO": str(self.root / "cargo"),
            "CARGO_TARGET_DIR": str(self.root),
            "LOG": str(self.log),
            "FAIL": str(fail),
            "LAUNCHER_ARCH": launcher_arch,
        }
        return subprocess.run([SCRIPT, "--archive", *args], env=env, capture_output=True, text=True)

    def test_mismatched_launcher_preserves_archive_before_signing(self):
        for arch in ("x86_64", "arm64 x86_64"):
            with self.subTest(arch=arch):
                result = self.package(self.root, launcher_arch=arch)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn(f"Expected arm64 for launch-openyr, found {arch}", result.stderr)
                self.assertFalse(self.log.exists())
                self.assertEqual(self.archive.read_text(), "previous")

    def test_signing_order(self):
        for args, flags in [
            ([], "<--sign><->"),
            (["--sign", IDENTITY], f"<--options><runtime><--timestamp><--sign><{IDENTITY}>"),
        ]:
            with self.subTest(args=args):
                self.log.write_text("")
                result = self.package(*args, self.root)
                self.assertEqual(result.returncode, 0, result.stderr)
                engine, app, verify = self.log.read_text().splitlines()
                prefix = "<--force>" + flags
                bundle = app[len(prefix):]
                self.assertTrue(bundle.endswith("/OpenYR.app>"))
                self.assertEqual(app, prefix + bundle)
                self.assertEqual(engine, prefix + bundle[:-1] + "/Contents/MacOS/openyr>")
                self.assertEqual(verify, "<--verify><--deep><--strict>" + bundle)
                self.assertEqual(self.archive.read_text(), "new\n")

    def test_failure_preserves_archive(self):
        for step in (1, 2, 3):
            with self.subTest(step=step):
                self.log.write_text("")
                result = self.package("--sign", IDENTITY, self.root, fail=step)
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(len(self.log.read_text().splitlines()), step)
                self.assertEqual(self.archive.read_text(), "previous")
                self.assertFalse(list(self.root.glob(".openyr-package.*")))

    def test_invalid_identity_never_falls_back_to_ad_hoc(self):
        for args in [[], [""], ["-"], ["Apple Development: Example"]]:
            self.assertEqual(self.package("--sign", *args).returncode, 2)
            self.assertFalse(self.log.exists())

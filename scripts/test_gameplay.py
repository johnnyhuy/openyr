import tempfile
import tomllib
import unittest
from pathlib import Path
from unittest.mock import patch

import gameplay as g


class Gameplay(unittest.TestCase):
    def test_guard(self):
        g.guard('let steps = 1..5; // f32\nlet s = "1.0";')
        for bad in [
            "std::time::Instant::now()",
            "rand::random()",
            "HashMap::new()",
            "HashSet::new()",
            "1.0",
            "2e9",
            "4_f32",
            "x as f64",
        ]:
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                g.guard(bad)
        with self.assertRaises(ValueError):
            g.guard("let added = 0.5;", native=True)
        g.dependencies({"dependencies": {"serde": "1"}})
        with self.assertRaises(ValueError):
            g.dependencies(
                {
                    "target": {
                        "cfg(unix)": {"dependencies": {"a": {"package": "yr-app"}}}
                    }
                }
            )

    def test_register(self):
        rows = tomllib.loads(Path("docs/gameplay.toml").read_text())["scenario"]
        g.register(rows)
        for change in [
            {"state": "unknown"},
            {"state": "verified", "evidence": "none"},
            {"state": "regressed", "issue": 0},
            {"groups": []},
        ]:
            with self.assertRaises(ValueError):
                g.register([rows[0] | change, *rows[1:]])

    def test_selection(self):
        g.check_results("test a::scenario ... ok", ["scenario"])
        for output in [
            "running 0 tests",
            "test scenario ... ignored",
            "test wrong ... ok",
        ]:
            with self.assertRaises(ValueError):
                g.check_results(output, ["scenario"])

    def test_proof_is_read_only(self):
        with tempfile.TemporaryDirectory() as directory:
            a, b = Path(directory) / "before", Path(directory) / "after"
            a.write_bytes(b"original")
            for content in [None, b"", b"changed"]:
                if content is not None:
                    b.write_bytes(content)
                with self.assertRaises(ValueError):
                    g.compare(a, b)
                self.assertEqual(a.read_bytes(), b"original")
            b.write_bytes(a.read_bytes())
            g.compare(a, b)

    def test_install_required(self):
        with (
            patch.dict("os.environ", {"OPENYR_GAMEDIR": ""}),
            self.assertRaises(ValueError),
        ):
            g.main("installed")

    def test_final_chunk_and_length(self):
        with tempfile.TemporaryDirectory() as root:
            a, b = Path(root) / "a", Path(root) / "b"
            prefix = b"x" * (2 * g.CHUNK)
            a.write_bytes(prefix + b"y")
            for tail in [b"", b"z"]:
                b.write_bytes(prefix + tail)
                with self.assertRaisesRegex(ValueError, "byte 131072"):
                    g.compare(a, b)
            self.assertEqual(set(Path(root).iterdir()), {a, b})

    def test_scratch_lifetime(self):
        for status in [0, 1]:
            with (
                patch.object(g.subprocess, "Popen") as process,
                patch.dict("os.environ", {}, clear=True),
            ):
                child = process.return_value.__enter__.return_value
                child.stdout = ["test scenario ... ok\n"]
                child.wait.return_value = status
                if status:
                    with self.assertRaises(g.subprocess.CalledProcessError):
                        g.run([], ["scenario"])
                else:
                    g.run([], ["scenario"])
                env = process.call_args.kwargs["env"]
                self.assertEqual(
                    (env["CARGO_BUILD_JOBS"], env["RUST_TEST_THREADS"]), ("2", "2")
                )
                self.assertFalse(Path(env["TMPDIR"]).exists())

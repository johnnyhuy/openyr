import copy
import json
import unittest
from unittest.mock import patch

import pr_artifact as artifacts


class ReviewReport(unittest.TestCase):
    def setUp(self):
        self.head = "a" * 40
        base = {"id": 42, "full_name": "owner/project"}
        source = {"id": 32}
        self.pr = {
            "number": 23,
            "head": {"repo": source, "sha": self.head, "ref": "topic"},
            "base": {"repo": base},
        }
        self.run = {
            "event": "pull_request",
            "path": ".github/workflows/ci.yml",
            "id": 71,
            "run_attempt": 2,
            "run_number": 54,
            "conclusion": "failure",
            "repository": base,
            "head_repository": source,
            "head_branch": "topic",
            "head_sha": self.head,
            "pull_requests": [self.pr],
        }
        self.root = "repos/owner/project"
        self.path = f"{self.root}/pulls/23"
        self.writes = []
        self.jobs = [{"name": "test", "conclusion": "failure", "steps": [
            {"name": "Install project tools", "conclusion": "success"},
            {"name": "Cache Cargo build", "conclusion": "skipped"},
            {"name": "Lint, test and verify the macOS ZIP", "conclusion": "failure"},
            {"name": "untrusted text", "conclusion": "failure"},
        ]}]
        self.responses = {
            self.path: copy.deepcopy(self.pr),
            f"{self.root}/actions/runs/71": {"run_attempt": 2},
            f"{self.root}/actions/runs/71/attempts/2/jobs": {"jobs": self.jobs},
        }
        self.api = self.enterContext(patch.object(artifacts, "api", side_effect=self.request))

    def request(self, path, payload=None):
        if payload is None:
            return self.responses[path]
        self.assertEqual(path, f"{self.path}/artifacts/ci-verification")
        self.writes.append(payload)
        self.responses.setdefault(f"{self.path}/artifacts/5", {
            "artifact": dict(payload, id=10, name="ci-verification")
        })
        return {"number": 5, "id": 10}

    def test_reports_failed_step_on_the_tested_commit_and_reads_it_back(self):
        artifacts.publish(self.run)
        report, = self.writes
        self.assertEqual(report["commit_oid"], self.head)
        self.assertIn("attempts/2", report["body"])
        self.assertIn("| Run `mise run ci` | failure |", report["body"])
        self.assertIn("| Cargo cache | skipped |", report["body"])
        self.assertNotIn("untrusted text", report["body"])
        self.api.assert_called_with(f"{self.path}/artifacts/5")

    def test_recovers_a_fork_run_only_for_a_unique_matching_head(self):
        self.run["pull_requests"] = []
        other = copy.deepcopy(self.pr)
        other["head"]["repo"] = {"id": 43}
        choices = [other, self.pr]
        self.responses[f"{self.root}/commits/{self.head}/pulls"] = choices
        self.jobs.clear()
        artifacts.publish(self.run)
        self.assertIn("unreported", self.writes[0]["body"])
        choices.append(dict(self.pr, number=24))
        artifacts.publish(self.run)
        self.assertEqual(len(self.writes), 1)

    def test_skips_pushes_other_workflows_new_heads_and_superseded_attempts(self):
        artifacts.publish(dict(self.run, event="push"))
        artifacts.publish(dict(self.run, path="other.yml"))
        self.api.assert_not_called()
        artifacts.publish(dict(self.run, run_attempt=1))
        self.responses[self.path]["head"]["sha"] = "b" * 40
        artifacts.publish(self.run)
        self.assertEqual(self.writes, [])

    def test_rejects_a_report_with_a_stale_commit_or_altered_body(self):
        artifacts.publish(self.run)
        saved = self.responses[f"{self.path}/artifacts/5"]["artifact"]
        for key in ("commit_oid", "body", "id"):
            with patch.dict(saved, {key: "unexpected"}), self.assertRaises(RuntimeError):
                artifacts.publish(self.run)

class Transport(unittest.TestCase):
    @patch("pr_artifact.subprocess.check_output", return_value='{"number": 5}')
    def test_markdown_goes_to_gh_on_stdin_as_json(self, call):
        path = "repos/owner/project/pulls/23/artifacts/ci-verification"
        data = {"commit_oid": "a" * 40, "body": "## Results\n\nTest `mise run ci`"}
        self.assertEqual(artifacts.api(path, data), {"number": 5})
        command, = call.call_args.args
        self.assertEqual(command[:2], ["gh", "api"])
        self.assertEqual(command[-5:], [path, "--method", "PUT", "--input", "-"])
        self.assertEqual(json.loads(call.call_args.kwargs["input"]), data)

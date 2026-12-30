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


class ProofAudit(unittest.TestCase):
    def setUp(self):
        self.head = "b" * 40
        self.pr = {
            "number": 99,
            "base": {"repo": {"full_name": "owner/project"}},
            "head": {"sha": self.head},
            "body": "Summary.\n\n[Verification](https://github.com/owner/project/pull/99/artifacts/1)\n",
            "body_html": (
                '<p>Summary.</p><p><a href="https://github.com/owner/project/pull/99/artifacts/1">'
                'Verification</a></p>'
            ),
        }
        self.report = {
            "number": 1,
            "name": "verification-report",
            "type": "generic",
            "commit_oid": self.head,
            "body": (
                "# Proof\n\n"
                "![After](https://github.com/user-attachments/assets/1868ff8a-f157-412d-8f3a-1549af6946c1)\n"
            ),
        }

    def test_accepts_commit_linked_markdown_report_with_gh_attachments(self):
        summary = artifacts.audit_pr_proof(self.pr, [self.report])
        self.assertEqual(summary["errors"], [])
        self.assertEqual(summary["matching_reports"], [1])
        self.assertEqual(summary["attachment_count"], 1)

    def test_requires_a_link_in_the_rendered_description(self):
        markdown = self.pr["body"]
        for name, body in (
            ("single-line comment", f"<!-- {markdown.strip().splitlines()[-1]} -->"),
            ("multiline comment", f"<!--\n{markdown}-->"),
            ("code block", f"```\n{markdown}```"),
        ):
            with self.subTest(name=name):
                pr = dict(self.pr, body=body, body_html="<p>Summary.</p>")
                summary = artifacts.audit_pr_proof(pr, [self.report])
                self.assertTrue(any("does not link" in err for err in summary["errors"]))
                self.assertEqual(summary["attachment_count"], 0)

        pr = dict(self.pr, body=f"{markdown}\n<!-- {markdown} -->")
        summary = artifacts.audit_pr_proof(pr, [self.report])
        self.assertEqual(summary["errors"], [])
        self.assertEqual(summary["attachment_count"], 1)

    def test_requires_rendered_html_from_github(self):
        pr = dict(self.pr)
        del pr["body_html"]
        summary = artifacts.audit_pr_proof(pr, [self.report])
        self.assertIn("GitHub did not return the rendered PR description", summary["errors"])
        self.assertEqual(summary["attachment_count"], 0)

    def test_requires_the_exact_repository_artifact_url(self):
        url = "https://github.com/owner/project/pull/99/artifacts/1"
        for bad_url in (
            url.replace("owner/", "other-owner/"),
            url.replace("/project/", "/another-project/"),
            url.replace("github.com", "example.com"),
            url + "/history",
            "/pull/99/artifacts/1",
        ):
            with self.subTest(url=bad_url):
                pr = dict(self.pr, body_html=self.pr["body_html"].replace(url, bad_url))
                summary = artifacts.audit_pr_proof(pr, [self.report])
                self.assertTrue(any("does not link" in err for err in summary["errors"]))
                self.assertEqual(summary["attachment_count"], 0)

    def test_requires_an_attachment_in_the_linked_report_for_the_current_head(self):
        text_only = dict(self.report, body="# Checks\n\nAll tests passed.\n")
        stale_report = dict(self.report, number=2, commit_oid="c" * 40)
        unlinked_report = dict(self.report, number=3)
        body_only = dict(self.pr, body=self.pr["body"] + self.report["body"])
        for name, pr, reports in (
            ("no attachment", self.pr, [text_only]),
            ("stale attachment", self.pr, [text_only, stale_report]),
            ("unlinked attachment", self.pr, [text_only, unlinked_report]),
            ("description attachment", body_only, [text_only]),
        ):
            with self.subTest(name=name):
                summary = artifacts.audit_pr_proof(pr, reports)
                self.assertTrue(any("has no GitHub attachment" in err for err in summary["errors"]))
                self.assertEqual(summary["attachment_count"], 0)

    def test_rejects_missing_or_stale_verification_report_and_unlinked_body(self):
        missing = artifacts.audit_pr_proof(self.pr, [])
        self.assertTrue(any("Missing `verification-report`" in err for err in missing["errors"]))

        stale = dict(self.report, commit_oid="c" * 40)
        res = artifacts.audit_pr_proof(self.pr, [stale])
        self.assertTrue(any("commit mismatch" in err for err in res["errors"]))

        unlinked = dict(
            self.pr, body_html=self.pr["body_html"].replace("/artifacts/1", "/artifacts/10"),
        )
        res = artifacts.audit_pr_proof(unlinked, [self.report])
        self.assertTrue(any("does not link" in err for err in res["errors"]))

    def test_rejects_proof_commits_releases_base64_and_relative_media(self):
        cases = [
            (
                "proof-commit raw URL",
                "![Before](https://raw.githubusercontent.com/owner/project/deadbeef/proof/a/before.png)",
            ),
            (
                "proof-commit repository link",
                "[Before](https://github.com/owner/project/blob/deadbeef/proof/a/before.png)",
            ),
            (
                "release download URL",
                "[Video](https://github.com/owner/project/releases/download/v1/demo.mp4)",
            ),
            (
                "inline base64 image",
                '<img src="data:image/png;base64,iVBORw0KGgo=">',
            ),
            (
                "unresolved relative media path",
                "![Before](./before.png)",
            ),
        ]
        for expected, snippet in cases:
            bad_report = dict(self.report, body=snippet)
            res = artifacts.audit_pr_proof(self.pr, [bad_report])
            self.assertTrue(
                any(expected in err for err in res["errors"]),
                f"Expected {expected!r} in {res['errors']!r}",
            )

    def test_rejects_embedded_html_verification_report(self):
        html_report = dict(self.report, type="embedded_html")
        res = artifacts.audit_pr_proof(self.pr, [html_report])
        self.assertTrue(any("must be Markdown" in err for err in res["errors"]))

    def test_parses_pr_url_and_number(self):
        self.assertEqual(
            artifacts.parse_pr_target("https://github.com/owner/project/pull/1757", None),
            ("owner/project", 1757),
        )
        self.assertEqual(
            artifacts.parse_pr_target("1757", "owner/project"),
            ("owner/project", 1757),
        )

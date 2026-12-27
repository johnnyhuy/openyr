"""Publish CI metadata from a completed pull request run on GitHub."""
import json
import os
from pathlib import Path
import re
import subprocess


NAME = "ci-verification"
STEPS = {
    "Install project tools": "Install tools",
    "Cache Cargo build": "Cargo cache",
    "Lint, test and verify the macOS ZIP": "Run `mise run ci`",
}


def api(path, payload=None):
    command = ["gh", "api", "-H", "X-GitHub-Api-Version: 2026-03-10", path]
    if payload is not None:
        command.extend(["--method", "PUT", "--input", "-"])
    data = json.dumps(payload) if payload is not None else None
    return json.loads(subprocess.check_output(command, text=True, input=data))


def target(repo, run):
    sha = run["head_sha"]
    source = run["head_repository"]
    if not source:
        return None
    # GitHub can omit the PR association on runs from forks.
    candidates = run["pull_requests"] or api(f"{repo}/commits/{sha}/pulls")
    matches = [
        pr["number"] for pr in candidates
        if pr["head"]["sha"] == sha
        and (pr["head"]["repo"] or {}).get("id") == source["id"]
        and pr["head"]["ref"] == run["head_branch"]
        and pr["base"]["repo"]["id"] == run["repository"]["id"]
    ]
    if len(matches) != 1:
        return None
    path = f"{repo}/pulls/{matches[0]}"
    # An older run can finish after a new push.
    current = api(path)["head"]
    if current["sha"] == sha and (current["repo"] or {}).get("id") == source["id"]:
        return path
    return None


def result(value):
    if not value or not re.fullmatch("[a-z_]+", value):
        return "unreported"
    return value.replace("_", " ")


def report(repo, run):
    attempt = f"actions/runs/{run['id']}/attempts/{run['run_attempt']}"
    jobs = api(f"{repo}/{attempt}/jobs")["jobs"]
    test = next((job for job in jobs if job["name"] == "test"), {})
    steps = {step["name"]: step["conclusion"] for step in test.get("steps", [])}
    lines = [
        f"## CI for `{run['head_sha']}`",
        "",
        f"[Run {run['run_number']}, attempt {run['run_attempt']}]"
        f"(https://github.com/{run['repository']['full_name']}/{attempt})"
        f" finished with **{result(run['conclusion'])}**.",
        "",
        "| macOS check | Result |",
        "| --- | --- |",
        f"| Required `test` job | {result(test.get('conclusion'))} |",
    ]
    lines.extend(f"| {label} | {result(steps.get(name))} |" for name, label in STEPS.items())
    lines.extend([
        "",
        "CI checks the proposed merge. Tests that require installed game data can skip on the runner.",
        "See the separate verification report for local evidence when available.",
    ])
    return "\n".join(lines)


def publish(run):
    if run["event"] != "pull_request" or run["path"] != ".github/workflows/ci.yml":
        return
    name = run["repository"]["full_name"]
    repo = f"repos/{name}"
    path = target(repo, run)
    if not path:
        print("No single matching pull request at the tested head.")
        return
    latest = api(f"{repo}/actions/runs/{run['id']}")
    if latest["run_attempt"] != run["run_attempt"]:
        print("A newer CI attempt superseded this one.")
        return
    body = report(repo, run)
    payload = {"commit_oid": run["head_sha"], "body": body, "type": "generic"}
    saved = api(f"{path}/artifacts/{NAME}", payload)
    check = api(f"{path}/artifacts/{saved['number']}")["artifact"]
    expected = dict(payload, name=NAME, id=saved["id"])
    if any(check[key] != value for key, value in expected.items()):
        raise RuntimeError("Published report does not match the tested head and body")
    number = path.rsplit("/", 1)[1]
    print(f"https://github.com/{name}/pull/{number}/artifacts/{saved['number']}")


if __name__ == "__main__":
    publish(json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text())["workflow_run"])

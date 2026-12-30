"""Publish CI metadata and audit PR proof artifacts on GitHub."""
import argparse
from html.parser import HTMLParser
import json
import os
from pathlib import Path
import re
import subprocess
import sys


NAME = "ci-verification"
VERIFICATION_NAME = "verification-report"
STEPS = {
    "Install project tools": "Install tools",
    "Cache Cargo build": "Cargo cache",
    "Lint, test and verify the macOS ZIP": "Run `mise run ci`",
}
USER_ATTACHMENT_RE = re.compile(
    r"https://github\.com/user-attachments/assets/[0-9a-fA-F-]+",
)
DISALLOWED_PATTERNS = (
    (
        "proof-commit raw URL",
        re.compile(
            r"https://raw\.githubusercontent\.com/[^\s)\"'>]+"
            r"(?:/proof/|\.(?:png|jpe?g|gif|webp|mp4|mov|webm)(?:[?#][^\s)\"'>]*)?$)",
            re.IGNORECASE | re.MULTILINE,
        ),
    ),
    (
        "proof-commit repository link",
        re.compile(
            r"https://github\.com/[^\s)\"'>]+/(?:blob|tree)/[^\s)\"'>]+/proof/",
            re.IGNORECASE,
        ),
    ),
    (
        "release download URL",
        re.compile(r"https://github\.com/[^\s)\"'>]+/releases/download/", re.IGNORECASE),
    ),
    (
        "inline base64 image",
        re.compile(r"data:image/[a-z0-9.+-]+;base64,", re.IGNORECASE),
    ),
    (
        "unresolved relative media path",
        re.compile(
            r"!\[[^\]]*\]\(\./[^)]+\)|src=[\"']\./[^\"']+"
            r"\.(?:png|jpe?g|gif|webp|mp4|mov|webm)[\"']",
            re.IGNORECASE,
        ),
    ),
)


def api(path, payload=None, *, accept=None):
    command = ["gh", "api", "-H", "X-GitHub-Api-Version: 2026-03-10", path]
    if accept is not None:
        command.extend(["-H", f"Accept: {accept}"])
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


def find_disallowed_media(text):
    findings = []
    for label, pattern in DISALLOWED_PATTERNS:
        if pattern.search(text):
            findings.append(label)
    return findings


class DescriptionLinks(HTMLParser):
    def __init__(self):
        super().__init__()
        self.hrefs = set()

    def handle_starttag(self, tag, attrs):
        if tag == "a" and (href := dict(attrs).get("href")):
            self.hrefs.add(href)


def audit_pr_proof(pr_data, artifacts):
    """Validate that a PR uses commit-linked PR artifacts and gh --attach media."""
    errors = []
    pr_number = pr_data["number"]
    head_sha = pr_data["head"]["sha"]
    pr_body = pr_data.get("body") or ""

    if isinstance(artifacts, dict):
        artifacts = artifacts.get("artifacts", [])

    for finding in find_disallowed_media(pr_body):
        errors.append(f"PR description contains {finding}")

    reports = [item for item in artifacts if item.get("name") == VERIFICATION_NAME]
    matching = [item for item in reports if item.get("commit_oid") == head_sha]
    linked_reports = []
    if not reports:
        errors.append(f"Missing `{VERIFICATION_NAME}` PR artifact")
    elif not matching:
        found = ", ".join(str(item.get("commit_oid") or "none") for item in reports)
        errors.append(
            f"`{VERIFICATION_NAME}` commit mismatch (head {head_sha}, found {found})",
        )
    else:
        for item in matching:
            if item.get("type") not in (None, "generic"):
                errors.append(
                    f"`{VERIFICATION_NAME}` artifact #{item.get('number')} must be Markdown "
                    f"(type `generic`), got `{item.get('type')}`",
                )
        repo_name = pr_data["base"]["repo"]["full_name"]
        repo_url = re.escape(f"https://github.com/{repo_name}")
        report_url = re.compile(rf"(?i:{repo_url})/pull/{pr_number}/artifacts/([0-9]+)")
        description = DescriptionLinks()
        if isinstance(body_html := pr_data.get("body_html"), str):
            description.feed(body_html)
            description.close()
        else:
            errors.append("GitHub did not return the rendered PR description")
        linked_numbers = {
            match[1] for href in description.hrefs if (match := report_url.fullmatch(href))
        }
        linked_reports = [
            item for item in matching if str(item.get("number")) in linked_numbers
        ]
        if not linked_reports:
            numbers = ", ".join(f"#{item.get('number')}" for item in matching)
            errors.append(
                f"PR description does not link to `{VERIFICATION_NAME}` artifact {numbers} "
                f"on {repo_name}#{pr_number}",
            )

    asset_urls = {
        url
        for item in linked_reports
        if item.get("type") in (None, "generic")
        for url in USER_ATTACHMENT_RE.findall(item.get("body") or "")
    }
    if linked_reports and not asset_urls:
        errors.append(f"Linked `{VERIFICATION_NAME}` has no GitHub attachment at the current head")

    for item in artifacts:
        if item.get("name") == NAME:
            continue
        body = item.get("body") or ""
        for finding in find_disallowed_media(body):
            errors.append(
                f"Artifact #{item.get('number')} (`{item.get('name')}`) contains {finding}",
            )

    return {
        "pr_number": pr_number,
        "head_sha": head_sha,
        "matching_reports": [item.get("number") for item in matching],
        "attachment_count": len(asset_urls),
        "errors": errors,
    }


def parse_pr_target(spec, default_repo):
    match = re.fullmatch(
        r"https://github\.com/([^/]+/[^/]+)/pull/(\d+)(?:/.*)?",
        spec.strip(),
    )
    if match:
        return match.group(1), int(match.group(2))
    if spec.strip().isdigit():
        if not default_repo:
            default_repo = subprocess.check_output(
                ["gh", "repo", "view", "--json", "nameWithOwner", "--jq", ".nameWithOwner"],
                text=True,
            ).strip()
        return default_repo, int(spec.strip())
    raise SystemExit(f"Expected a pull request number or GitHub PR URL, got: {spec}")


def run_audit(argv):
    parser = argparse.ArgumentParser(
        prog="pr_artifact.py audit",
        description="Verify a pull request's verification-report artifact and gh --attach links.",
    )
    parser.add_argument("pr", help="Pull request number or GitHub URL")
    parser.add_argument("--repo", help="GitHub repository in OWNER/REPO format")
    args = parser.parse_args(argv)
    repo_name, pr_number = parse_pr_target(args.pr, args.repo)
    base = f"repos/{repo_name}/pulls/{pr_number}"
    pr_data = api(base, accept="application/vnd.github.full+json")
    artifacts = api(f"{base}/artifacts?per_page=100")
    summary = audit_pr_proof(pr_data, artifacts)
    if summary["errors"]:
        print(
            f"FAIL {repo_name}#{pr_number} ({summary['head_sha']}):",
            file=sys.stderr,
        )
        for error in summary["errors"]:
            print(f"- {error}", file=sys.stderr)
        raise SystemExit(1)
    report_links = ", ".join(
        f"https://github.com/{repo_name}/pull/{pr_number}/artifacts/{num}"
        for num in summary["matching_reports"]
    )
    print(
        f"OK {repo_name}#{pr_number} ({summary['head_sha']}): "
        f"{report_links} ({summary['attachment_count']} gh attachment asset(s))",
    )


def main(argv=None):
    args = list(sys.argv[1:] if argv is None else argv)
    if args and args[0] == "audit":
        run_audit(args[1:])
        return
    publish(json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text())["workflow_run"])


if __name__ == "__main__":
    main()

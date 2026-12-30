# Runtime proof builds

Use `scripts/proof_build.py` before runtime captures or terminal proof. A shared
`CARGO_TARGET_DIR` can leave the root executable from another worktree even when
Cargo reports success. In the #238 fixture, two clean worktrees have the same
package name/version but print different strings. Both exist before building.
Building A, B and A through one target directory produced A, A and A on the
cloud toolchain; Cargo reported B as fresh. This bounds the observed failure
without claiming every Cargo version or platform behaves identically.

## Build and run

Commit source changes first. The tool refuses dirty tracked files and untracked
nonignored files. Use a new output directory outside the checkout or under an
ignored path such as `.tmp/`; existing output directories are never overwritten.
Python 3.9 or later, Git and Cargo are required. Normal Cargo/Rustup and platform
dependency configuration remain in effect; do not replace HOME.

```sh
python3 scripts/proof_build.py build --output .tmp/runtime-001
python3 scripts/proof_build.py verify --receipt .tmp/runtime-001/receipt.json
python3 scripts/proof_build.py run --receipt .tmp/runtime-001/receipt.json -- \
  /path/to/RA2 EB1.MMX --ticks 1
```

The default package/binary is `yr-app`/`openyr`. `--package` and `--bin` select
other Rust tools for small reproductions. `--repo <checkout>` before the
subcommand selects an explicit checkout; otherwise the script's own checkout
is used. Program arguments follow `--` for `run`.

Every build uses a newly created private target directory through Cargo's
explicit `--target-dir`. The build also sets `CARGO_BUILD_BUILD_DIR` to that
same temporary path (#1484). A shared intermediate directory can otherwise
copy stale executables into a fresh target. The tool reads the requested
executable from Cargo's JSON artifact event, checks that it resides inside
the target and copies it to `<output>/program`. After copying, it removes the
temporary target and leaves other worktrees' build caches untouched.
Compiler diagnostics and `cargo.jsonl` remain available if a build fails. Failed
builds and source changes during compilation produce no receipt.
On POSIX systems, both the Cargo artifact and the copy must be executable
by the worker before the build issues a receipt (#1476).

`receipt.json` records the Git commit/tree, Cargo version, package/binary,
release build command, and the copied program's byte size and SHA256. `verify`
and `run` require a clean checkout whose tree matches the receipt, then check
the program's size and hash. `run` executes that verified copy and forwards
its exit status, never selecting `target/release/openyr`. The receipt's program
location is fixed beside the receipt. Receipt reads are capped at 64 KiB.
Removing execute permission from the copy also causes verification to fail.

The tree comparison permits a later commit with identical source. It rejects
additional source changes even when their commit messages look similar. Record
the receipt and executable hash with the capture's commands and results; keep
the executable, generated saves and retail assets outside Git. A receipt detects
accidental stale/replaced artifacts. It does not fingerprint retail data,
ignored inputs, environment settings or compiler wrappers, and is not a signed
attestation. A correct artifact still needs the slice's behavioral checks.

## Verification

```sh
python3 -m unittest discover -s scripts -p 'test_*.py' -v
```

The dependency-free Cargo fixture uses two temporary Git worktrees and reports
actual shared-target outputs and Cargo freshness flags. It accepts Cargo
versions that already handle reuse correctly. It then verifies isolated A/B
executables despite an inherited shared target or intermediate directory,
rejects another tree's receipt, and proves `run` refuses a replaced
executable. It also covers dirty source, preservation of existing output,
invalid receipts and failed Rust compilation.
These tests run in required CI. Native OpenYR proof additionally builds the
actual app through the isolated path and runs a retail-backed headless check;
physical macOS/Retina, audio-device and original-game checks remain separate.

## Pull request artifacts

Open the PR's **Artifacts** tab and check the commit on each report.
[GitHub's reference](https://docs.github.com/en/pull-requests/reference/pull-request-artifacts)
explains the preview and how to enable it. A completed PR run of CI triggers
`ci-verification`. It lists the outcome, links to the run attempt and flags
missing step results. The required macOS `test` check still decides whether
the PR can merge.

Publish local evidence as a Markdown (`generic`) document named
`verification-report`. Keep the report and media files in a new directory
under `.tmp/`. Include the tested commit, baseline, commands and results,
reviewer notes and limitations. For gameplay, identify the input, tick and
display phase. Share only authored fixtures or redacted terminal evidence.
Keep installed game files, derived images and audio, saves, local paths and
credentials private.

Upload every public screenshot, GIF or video as a GitHub user-attachment
asset through `gh` `--attach` so the rendered report points to
`https://github.com/user-attachments/assets/...`. Never host proof media in
temporary proof commits (even if removed before squash merge),
`raw.githubusercontent.com` or `/blob/<sha>/proof/` links, GitHub releases,
external image hosts, or `embedded_html` artifacts carrying inline
`data:image/...;base64,...` payloads.

Set `PR` to the pull request URL and `SHA` to the full tested head. Check
that the PR still has that head. Run these commands from the report directory.
Install `github/gh-pr-artifact` with `gh extension install github/gh-pr-artifact`
if the extension is missing.

```sh
gh pr-artifact publish --help
gh pr-artifact list "$PR" --commit all --json number,name,creator,commitOid,url
gh pr-artifact publish "$PR" --name verification-report --commit "$SHA" \
  --body-file report.md --attach ./before.png --attach ./after.png
```

Reference the same paths in the Markdown, for example
`![Vehicle before the click](./before.png)`. Supply one `--attach` for each
new image or video. For a redacted recording, use its filename in both
places. Reuse any previously verified `https://github.com/user-attachments/assets/...`
URL directly. To replace legacy media links on an existing artifact by number,
use `gh pr-artifact edit "$PR" "$NUMBER" --commit "$SHA" --body-file report.md --attach ...`.
For issue evidence, attach media with `gh issue comment --attach` or
`gh issue artifact create --attach` and verify the resulting attachment URLs.

Read back the result even if publication failed. Use the returned artifact
number for `NUMBER`. Check the author, commit, content and each URL before
linking the report from the PR description, then run the proof audit helper.

```sh
gh pr-artifact list "$PR" --commit "$SHA" --json number,name,creator,commitOid,url
gh pr-artifact view "$PR" "$NUMBER" --json name,creator,commitOid,body,url
mise run proof:audit -- "$PR"
```

`mise run proof:audit` (backed by `python3 scripts/pr_artifact.py audit`)
checks that `verification-report` is a Markdown (`generic`) artifact matching
the PR's current head commit. The PR description must link to the report's
full GitHub URL in the same repository and pull request. The audit checks
links in GitHub's rendered description, which excludes HTML comments. The
linked report must contain a GitHub user-attachment URL. The audit counts
URLs in linked Markdown reports at the current head. Verify that
each attachment opens when reading back the report. The audit also rejects
proof-commit URLs, release downloads, unresolved `./` media paths, and
inline `data:image/` base64 payloads in the PR description and artifacts.

A partial upload can succeed. Preserve working URLs and retry only missing
files. Publishing again under your own existing name updates that report.
After a push, verify the new head and repeat the relevant checks before
publishing the next version. If publication or `--attach` upload is blocked,
do not fall back to proof commits or inline base64 HTML. Keep the evidence
private and report the error. Never commit proof or create a release to host it.

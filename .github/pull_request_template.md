## Summary

Describe what changed and link the relevant issue (`Closes #...` or `Refs #...`).

## Verification

Link the commit-linked `verification-report` artifact published with `gh pr-artifact publish --name verification-report --commit <head-sha> --body-file report.md --attach ...`.

- Commands run and pass/fail counts
- Limitations, skips, or follow-ups

## Proof checklist

- [ ] Published `verification-report` as a Markdown PR artifact for the current head commit
- [ ] Uploaded every public image or video with `gh` `--attach` (`https://github.com/user-attachments/assets/...`)
- [ ] No proof commits (`raw.githubusercontent.com` or `/blob/<sha>/proof/`), releases, or inline `data:image/` base64 HTML artifacts
- [ ] No retail game assets, derived retail frames, saves, local paths, or credentials included
- [ ] Verified read-back with `mise run proof:audit -- <pr-number>`

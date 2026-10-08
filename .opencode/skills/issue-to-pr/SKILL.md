---
name: issue-to-pr
description: Branch naming, commit style and PR body template for agent-resolved issues.
---

# Issue to PR

- Branch: created automatically by the surrounding GitHub action as `opencode/issue<n>-<timestamp>` — you have no bash permission to create branches yourself, so there's nothing to do here.
- Commits: short imperative subject (e.g. `Fix project name validation`), one logical change per commit; reference `#<n>` in the body.
- PR body template:

```
## Summary
<what changed and why>

## New dependencies
<none, or: crate name + why it was needed for this task>

## Verification
<commands run and results>

## Not verified
<anything not checked>
```

Don't add a `Closes #<n>` line yourself — the surrounding GitHub action appends one automatically (confirmed from real runs: every PR body got it twice before this note existed).

There is no automated screenshot step — don't claim visual verification yourself; list any unverified UI change under `## Not verified`.

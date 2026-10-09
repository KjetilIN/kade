---
name: issue-to-pr
description: Branch naming, commit style and PR body template for agent-resolved issues.
---

# Issue to PR

- Branch: use a short kebab-case name, e.g. `issue<n>-<slug>`.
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

---
name: issue-to-pr
description: Branch naming, commit style and PR body template for agent-resolved issues.
---

# Issue to PR

- Branch: `agent/issue-<n>`
- Commits: short imperative subject (e.g. `Fix project name validation`), one logical change per commit; reference `#<n>` in the body.
- PR body template:

```
## Summary
<what changed and why>

## Verification
<commands run and results>

## Not verified
<anything not checked, e.g. visual UI appearance>

Closes #<n>
```

# Security policy

## Supported versions

kade is pre-1.0. Only the latest release gets security fixes.

## Reporting a vulnerability

Please **don't open a public issue** for security problems.

Report them privately through GitHub instead: go to the
[Security tab](https://github.com/KjetilIN/kade/security) and choose
**Report a vulnerability**. If that doesn't work for you, email
kjetilindrehus@gmail.com.

Include what you found, how to reproduce it, and what an attacker could do
with it. I aim to reply within a week. Once a fix is out, the advisory is
published and you're credited unless you'd rather not be.

## Scope

Especially relevant for kade:

- Anything that lets the agent run writes or destructive SQL without your
  approval, or escape the read-only transaction.
- Database passwords or API keys leaking out of the OS credential store, into
  logs, files under `~/.kade/`, or requests to a model provider.
- Model output that ends up rendered as raw HTML or executed.

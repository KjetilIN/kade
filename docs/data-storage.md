# Data storage

Each project's non-sensitive metadata (name, host, port, username, database)
is stored at `~/.kade/projects/<id>/project.json`, and app settings at
`~/.kade/settings.json`. The schema diagram's table positions, domain groups
and saved views are kept next to the project in
`~/.kade/projects/<id>/diagram.json` (keyed by `schema.table`). Table and
column notes, which the agent also reads, live in `notes.json`, and the last
cardinality and data-health profile is cached in `profile.json`. All three
are deleted with the project.

Database passwords and the agent providers' API keys (Anthropic, OpenAI,
OpenCode Go) are kept in the OS-native credential store, all in **one**
entry: service `kade`, account `vault`, holding a JSON map from credential
id to secret. A project's `project.json` holds only a `credential_id`
pointing into it, never the password itself.

kade opens on an unlock screen. On macOS it asks for Touch ID (or the login
password), on Windows for Windows Hello, then reads the vault once and keeps
it in memory until kade quits. Nothing reads the credential store before
that, so the system asks at most once per launch instead of once per
secret. Saving or removing a secret writes the whole entry back. A rebuilt
development binary may still get one macOS "allow access" prompt for the
vault entry, since the keychain ties access to the binary's signature.

Earlier versions stored each secret as its own entry under its credential
id. The first unlock moves those into the vault and deletes them. Any it
can't read (for example when access is denied) are left in place and kade
asks for them to be entered again.

If no credential store is available (e.g. a headless Linux environment with
no Secret Service running), `kade` falls back to keeping the password in
`project.json` rather than losing it, and logs a warning to stderr; it
retries moving the password to the credential store on every subsequent
save.

Deleting a project doesn't yet remove its secret from the vault, so an
orphaned entry can be left behind under the project's old id.

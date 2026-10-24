# Data storage

Each project's non-sensitive metadata (name, host, port, username, database)
is stored at `~/.kade/projects/<id>/project.json`, and app settings at
`~/.kade/settings.json`. The schema diagram's table positions, domain groups
and saved views are kept next to the project in
`~/.kade/projects/<id>/diagram.json` (keyed by `schema.table`). Table and
column notes, which the agent also reads, live in `notes.json`, and the last
cardinality and data-health profile is cached in `profile.json`. All three
are deleted with the project.

Database passwords and the Anthropic API key are stored separately, in the
OS-native credential store, under the service name `kade`. A project's
`project.json` holds only a `credential_id` referencing its entry, never the
password itself.

If no credential store is available (e.g. a headless Linux environment with
no Secret Service running), `kade` falls back to keeping the password in
`project.json` rather than losing it, and logs a warning to stderr; it
retries moving the password to the credential store on every subsequent
save.

Deleting a project doesn't yet remove its credential-store entry, so an
orphaned credential can be left behind under the project's old id.

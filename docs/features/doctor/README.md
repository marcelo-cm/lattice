# Library doctor

[Feature index](../../README.md) · [Track identity](../track-identity/README.md)

Before relying on a route, check that its moves still trace to the original entries. Two sets may list the same title as “DJ One” and “DJ One, DJ Two”. Doctor flags this for listening and review. It never joins recordings or changes ratings.

```sh
lattice doctor
lattice doctor --format json
lattice doctor --strict --format json
```

Doctor opens the configured database read-only and copies it to memory using SQLite backup. It applies pending migrations to the copy. Allow memory for the snapshot and graph. It never creates a missing library. The inspection includes all recordings, even those hidden by taste filters. It works offline.

## Reading the report

Doctor applies [local identity decisions](../track-identity/README.md#review-identity-decisions) when grouping performers, comparing recording pairs and checking graph observations. Undo restores the earlier interpretation.

Exit 0 means the audit finished without errors. Warnings also cause exit 1 with `--strict`. Errors and incomplete audits always return 1. Read JSON from stdout even on failure. `source_version` describes the original file. When `complete` is false, treat coverage as partial and resolve errors before drawing conclusions from totals.

Coverage counts selected entries with version labels and external IDs, including repeated appearances. Subtract selected from entries to count unresolved positions. A gap breaks adjacency. Missing optional metadata alone is informational.

Each finding includes a stable code, severity, detail, related IDs when available and an action. The [rule registry](../../../crates/core/src/doctor.rs) owns severity and guidance. Reports can contain library metadata and paths. Review before sharing.

| Code | Evidence checked |
| --- | --- |
| DB001 | File access, SQLite integrity, snapshot and migration failures |
| SES001 | Session chronology, linked personal document, confirmed IDs, gaps, retracted steps and unpublished sessions |
| SET001 | Saved document validation, portable identity, source URL and set title |
| SET002 | Supplied performance date cannot be used |
| REC001 | Foreign keys, orphan recordings, selected candidate bindings and v1 key consistency for sets, Serato assets and pool recordings |
| REC003 | Selected track missing a title or primary artist |
| GRF001 | Every adjacent pair of selected entries, ordered recording IDs, markers, origin, counts, follow-ups, rates and duplicate Serato practice evidence within a session |
| ART001 | Set performer spellings differing by leading @ or spaces after case normalization. IDs refer to sets. |
| REC002 | Distinct recording IDs with the same normalized title, first artist, ordered featured artists and version. IDs refer to recordings. |

Use `lattice sets inspect <set-id>` to compare performer credits and `lattice tracks search <title>` to compare the recordings. Check the underlying sources before deciding that two edits are interchangeable. Different explicit versions or featured credits remain separate. Exact matching can miss aliases, reordered credits and spelling differences. Doctor does not identify audio or establish that a tracklist is correct.

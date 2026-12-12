# Architecture overview

[Charter](../../CHARTER.md) · [Features](../README.md)

The Rust workspace separates the Clap CLI (`crates/cli`), persistence (`crates/storage`) and domain rules (`crates/core`). The CLI depends on both libraries. Storage depends on core.

[Dependency diagrams](dependencies.md) show the workspace and module boundaries allowed by [repository policy](../../tools/policy.toml). CI checks explicit module imports, dependency cycles and public core type ownership. Run `just glossary` to regenerate both the diagrams and glossary.

The track module owns recording metadata, ID allocation and exact matching. Storage persists [recording bindings](../features/track-identity/README.md). Taste evaluates credits and ratings. Graph derives observed sequences and routes from saved bindings. A sequence alone cannot establish the mixing technique.

SQLite stores each validated set as one JSON document with a unique primary source URL. A transaction covers the duplicate check and insertion. The diagram includes future clients and source adapters.

```text
DJ or agent ── terminal ──┐
                          ├── shared operations ── local data
Future Mac app ───────────┘          │
                              source adapters
```

An agent can find a tracklist using tools outside Lattice. It should be able to submit the same ordered entries as a local importer. Lattice owns the meaning of those entries once they arrive.

| Decision | Owner |
| --- | --- |
| What did the source report, and in what order? | Set import |
| Which recording does an entry refer to? | Track identity |
| What did the DJ save about this move? | Transitions |
| Which connections follow from the available evidence? | Graph |

Storage streams saved documents in portable ID order into the [core graph](../features/graph/README.md). The CLI queries that graph without writing derived rows. Each query reads the whole library. Revisit indexing if that becomes slow.

Start with one terminal interface that can return human-readable or structured results. Keep matching and graph rules out of the interface. A separate agent protocol or native client should be able to reuse the same operations.

## Identity and ownership

Core derives a set's portable ID with UUIDv5 over the UTF-8 bytes of the trimmed primary source URL in the standard URL namespace. Changing the URL changes the identity. A different document for the same URL is a conflict. The importer leaves the saved document untouched.

The SQLite row ID belongs to one library. For cross-library references use the set UUID and, for an occurrence, its entry key. A candidate key is only meaningful in that entry. These keys do not identify a recording across sets.

Keep device-specific file locations and Serato links local. Future graph references must survive a move without audio files. Keep DJ judgments separate from imported observations so that importing a listing cannot replace personal notes.

SQLite tracks the library version in `user_version`, independently of the JSON schema version. Migration 1 backfills and indexes UUIDs in a transaction, preserving existing row IDs and documents. Older clients must upgrade before writing new sets.

Migration 2 adds artist blocks and track ratings. Migration 3 stores optional ratings and notes keyed by the ordered pair of recording UUIDs. Scores are derived at query time. Set exports omit personal feedback.

Migration 4 freezes existing recording UUIDs, indexes selected entries and adds recording foreign keys to ratings and directional preferences. New recordings receive UUIDv4 IDs. Metadata match keys are used only during import and migration. A graph query reads the bindings and original documents in one SQLite read snapshot.

Migration 5 adds [identity decisions](../features/track-identity/README.md#review-identity-decisions). Active recording redirects project preferences through SQLite views and combine nodes when loading the graph. The original entry bindings stay intact. Doctor checks raw match keys before applying decisions to expected graph endpoints.

Migration 6 stores reversible decisions for unresolved entries alongside their original evidence.

Migration 7 adds [manual sessions](../features/sessions/README.md). A partial unique index allows one active session. Each session_steps row captures a recording ID and metadata snapshot or a gap. Undo hides the latest step. Active sessions and closed practices stay outside the graph. A personal close imports the ordered tracklist and links the resulting set in one transaction.

Migration 8 makes every session recording reference a foreign key, including archived and undone steps. Migration rolls back if a reference is missing. Local personal saves bind plays directly to their confirmed recording IDs. Another library imports the portable document using its own recording identities.

Migration 9 separates replaceable Serato asset and static crate metadata from admitted recordings. Only entry bindings, intentional additions and confirmed plays qualify for the session pool. An isolated recording can exist with zero observations. Recommendation requests calculate compatibility from the matched inventory without mutating graph edges.

## Proposed changes

The [data model proposal](data-model.md) covers permanent recording IDs, reversible corrections and migration checks. The [research](data-research.md) explains which catalog and matching conventions apply to DJ sets.

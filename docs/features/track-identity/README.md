# Track identity

[Feature index](../../README.md) · [Glossary](../../product/GLOSSARY.md)

Keep edits and remixes distinct while letting multiple sets refer to the same recording.

## Example

A listing says “Track A” and the library contains a radio edit and a club mix. Leave the version unresolved until evidence distinguishes them. Matching one entry to the club mix should leave unrelated listings alone.

## How identities work

SQLite v4 stores a permanent UUID and a unique v1 metadata match key in `recordings`. Every selected entry has one row in `entry_bindings` keyed by local set ID and entry key. That row names the candidate and recording. Unresolved entries have no binding and break adjacency. A missing, unexpected or mismatched candidate binding stops graph construction.

New sets reuse a recording when the normalized title, ordered artist and guest credits, version and external IDs match. Text normalization collapses whitespace and ignores case. Provider IDs must match exactly. Missing title or primary artist scopes the match to the source set and entry. A new match key gets a new UUIDv4 once. Graph queries never recalculate IDs. They still use the first occurrence in portable set order for display metadata.

On first open, older libraries keep their v1 UUIDs and preference targets. Migration and new imports each commit atomically. An unknown preference target aborts the upgrade and reports its ID. Back up your library before upgrading. Older binaries cannot open v4.

To move a library between Macs, quit Lattice and use a consistent SQLite backup of the whole library. A single set export retains source evidence and set identity only. A fresh library can assign different recording UUIDs to identical documents.

## Open question

The [proposed identity model](../../architecture/data-model.md) separates entry corrections from recording merges. See the [evidence review](../../architecture/data-research.md) for candidate matching and abstention.

Which identifiers can safely establish a match without asking the DJ?

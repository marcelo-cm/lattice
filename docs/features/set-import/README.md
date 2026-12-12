# Set import

[Feature index](../../README.md) · [Glossary](../../product/GLOSSARY.md)

Preserve the order of a set and enough evidence to revisit each entry. Start with an ordered tracklist supplied by a DJ or agent.

## Validate a set

Run `lattice sets schema` to print the current JSON Schema generated from the Rust types. Save the following example as `set.json` and run `lattice sets validate set.json`. Validation reads the file offline and writes nothing to the library.

```json
{
  "schema_version": 1,
  "title": "Practice set",
  "primary_source": "listing",
  "sources": {
    "listing": { "type": "tracklist", "url": "https://example.org/set" }
  },
  "entries": [
    {
      "key": "e01",
      "marker_ms": 760000,
      "candidates": { "club": { "title": "Track A", "version": "Club mix" } },
      "selected": "club",
      "evidence": [{ "type": "tracklist", "source": "listing", "candidate": "club" }]
    }
  ]
}
```

Use `"selected": null` for an unresolved entry. Keep `candidates` present even when empty. Each entry needs at least one evidence reference.

Set `"origin": "personal"` at the top level only for a session you performed. Omission defaults to `"imported"`, including for previously saved sets. This field travels with the document on export. Check it before importing another DJ's export. A future set plan does not establish a performance.

Use top-level `artists` for credited set performers and `performed_at` for a known performance date (YYYY-MM-DD) or RFC 3339 timestamp. Leave unknown dates absent. The [graph](../graph/README.md#transition-statistics) uses these values without inferring dates from uploads or track credits.

For new imports, choose the exact source and evidence types in `lattice sets schema`. Older stored documents with unknown labels remain readable and export unchanged. To import such an export into a new library, update those labels to supported values in a copy first.

The CLI also checks rules across fields. Entry keys must be unique. Source references must exist in the set. Candidate references must exist in the same entry. A marker must fall before the end of the primary recording when its duration is known. Evidence times belong to their own sources. Entries can overlap or repeat a track.

## Save and retrieve a set

1. Run `lattice sets import set.json`. The result contains the local numeric `id`, the cross-library UUID `portable_id` and a status of `imported` or `unchanged`.
2. Run `lattice sets list` for a JSON array of IDs, titles, entry counts and primary source URLs.
3. Run `lattice sets inspect 1` with the ID from the import to retrieve the complete original JSON, including unresolved entries and their evidence.

The library lives at `~/Library/Application Support/Lattice/library.sqlite3`. Set `LATTICE_DB` to a file path in an existing directory to use a separate library.

The primary source URL identifies the set. Surrounding whitespace is trimmed for lookup. Different URL variants count as separate sources. Repeating the same JSON ignores formatting and object key order. A changed document with the same URL fails without rewriting the saved set.

## Move a set to another Mac

Run `lattice sets export 1 --output practice.json` on the first Mac. The destination must be a new file. Transfer that file to the second Mac and run `lattice sets import practice.json`. Both machines can stay offline.

The file contains the original set document, including all source URLs, notes and unresolved entries. Review those fields before sharing. No audio files or library settings are bundled.

Use the returned `portable_id` with `sets inspect` or `sets export` on either machine. Numeric IDs can refer to different sets in different libraries. Both libraries derive the UUID from the same primary URL, so even older JSON files work unchanged.

## Example

A listing contains A at 12:40, an unknown track at 14:00 and B at 15:10. Keep all three entries. Importing it again must leave one set. Identifying the middle track as C should reveal A → C and C → B.

## Open question

How should a revised listing interact with corrections the DJ already made?

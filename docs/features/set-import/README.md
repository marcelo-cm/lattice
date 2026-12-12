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

Use `"selected": null` for an unresolved entry. Keep `candidates` present even when empty. Each entry needs at least one observation.

The CLI also checks rules across fields. Entry keys must be unique. Source references must exist in the set. Candidate references must exist in the same entry. A marker must fall before the end of the primary recording when its duration is known. Evidence times belong to their own sources. Entries can overlap or repeat a track.

## Save and retrieve a set

1. Run `lattice sets import set.json`. The result contains the local numeric `id` and a status of `imported` or `unchanged`.
2. Run `lattice sets list` for a JSON array of IDs, titles, entry counts and primary source URLs.
3. Run `lattice sets inspect 1` with the ID from the import to retrieve the complete original JSON, including unresolved entries and their evidence.

The library lives at `~/Library/Application Support/Lattice/library.sqlite3`. Set `LATTICE_DB` to a file path in an existing directory to use a separate library.

The primary source URL identifies the set. Surrounding whitespace is trimmed for lookup. Different URL variants count as separate sources. Repeating the same JSON ignores formatting and object key order. A changed document with the same URL fails without rewriting the saved set.

## Example

A listing contains A at 12:40, an unknown track at 14:00 and B at 15:10. Keep all three entries. Importing it again must leave one set. Identifying the middle track as C should reveal A → C and C → B.

## Open question

How should a revised listing interact with corrections the DJ already made?

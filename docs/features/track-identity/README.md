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

## Find possible duplicates

Run `lattice identity candidates` to review active recordings offline. A listing for “Night Drive” might omit a guest credited on “Night Drive!” in another set. The JSON includes both recordings, their UUIDs, title similarity, provider keys and cautions. This read-only scan includes blocked tracks and skips rejected pairs. It leaves imports and doctor rules unchanged.

The first credited artist must match after lowercasing and removing punctuation and spaces. Both titles and artists need alphanumeric text. Version labels must agree after case and whitespace normalization, so an explicit club edit stays separate from an unlabeled listing. Two missing labels still leave the version unknown.

Compare compact titles with normalized Levenshtein similarity from `strsim`. Keep scores of at least 0.8. Sort by descending review priority, then descending similarity, then UUIDs. Priority measures review order only.

| Priority | Evidence |
| --- | --- |
| 3 | A shared provider ID with no conflicting IDs |
| 2 | Matching compact title and ordered credits without conflicting IDs |
| 1 | Similar title or different credits without shared or conflicting IDs |
| 0 | A provider has different IDs on the two recordings, overriding all other signals |

The first and second UUIDs are in stable order. Choose which recording to keep before using `identity preview`. Route impact never increases match priority.

## When to merge

Would you use either version for the same moves into **and** out of the track? A merge shares both directions and projects preferences onto the kept recording. It can express a DJ's choice to treat different recordings as interchangeable. It does not establish that the audio is identical.

| Difference | Starting point for manual review |
| --- | --- |
| Clean and explicit | Merge if cue points and phrasing still work and the distinction does not matter for your sets. |
| Original and guest version | Review the vocals, intro and outro. Keep separate unless you would substitute either version. |
| Original and extended edit | Keep separate when the extra bars change where you mix. |
| Different remixes | Keep separate by default. |
| Missing artist credit | Merge into the fuller listing if the remaining evidence agrees and there is no sign of a different edit. |

These are judgment calls. Preview the impact, choose the display credit you want to keep and record the rationale with `--reason`. A large shortcut count or similar duration alone is weak evidence. Use `reject` to keep a pair separate, leave it pending if unsure, or use `undo` to revisit a decision. See [review commands](#review-identity-decisions).

## Catalog evidence

Run `lattice identity enrich` to send the title and first artist of each local pair to [MusicBrainz recording search](https://musicbrainz.org/doc/MusicBrainz_API/Search#Recording). This is an explicit network operation using macOS system curl. The library remains read-only. Add [`--spotify`](../../integrations/spotify/README.md) for human catalog display only.

Each side references a zero-based index in `lookups`. Identical searches ignoring case share a response within the command. Review the first 25 results per query and check `total` for truncation. Follow an identifier at `https://musicbrainz.org/recording/<id>`. Lattice [paces requests](https://musicbrainz.org/doc/MusicBrainz_API/Rate_Limiting) and retries transient transport failures and 503s twice. Inspect each lookup for errors even when the command succeeds.

For a listing without a version, `musicbrainz_evidence` keeps non-video results with an ISRC, matching compact title and ordered credits including guests, and either no disambiguation or a clean or explicit label. This intentionally skips labeled DJ excerpts. Named local edits need manual review. A release title is one example from the catalog. Durations are milliseconds.

| Pair comparison | Interpretation |
| --- | --- |
| `distinct_catalog_options` | Both sides have plausible catalog recordings with no shared recording ID or ISRC. Check for separate versions. |
| `shared_catalog_evidence` | At least one recording ID or ISRC overlaps. Other versions may also fit. |
| `insufficient_evidence` | At least one side lacks a qualifying result. |
| `lookup_failed` | A MusicBrainz search failed or was rate limited. Retry later. |

These labels describe catalog options. They cannot establish what a DJ played. The command never merges, rejects, stores results or changes graph weights.

## Review identity decisions

Two listings may credit the same DJ differently or omit a featured artist. Start with `lattice doctor --format json`. ART001 lists set UUIDs. REC002 lists recording UUIDs. Use recording UUIDs for preview, merge and reject. All identity commands return JSON.

```sh
lattice identity alias "@djone" "DJ One" --reason "Verified the performer credit"
lattice identity preview "$source" "$keep"
lattice identity merge "$source" "$keep" --reason "Compared both recordings and their outros"
lattice identity history
lattice identity undo 2 --reason "Found a different ending"
lattice identity reject "$source" "$keep" --reason "Different endings"
```

Replace the shell variables with active recording UUIDs and the undo number with the returned decision ID. Preview and history use a read-only snapshot. The first write upgrades the library if needed. Keep a backup before upgrading. Reasons must be nonempty. Decisions and UTC timestamps live in this library and stay out of set exports.

- **Alias** maps one existing set performer spelling to a preferred name across imported and future sets. Matching ignores case and repeated whitespace. This affects derived credits, credit counts and doctor. Track artists, artist blocks and original documents stay intact.
- **Reject** marks two recordings as distinct in both directions. Doctor skips that pair. Undo the rejection before reconsidering a merge.
- **Preview** compares the full graph before personal filters. Inspect affected sets and edges, recording counts, saved preferences and conflicts. The route totals count ordered pairs of distinct endpoints outside the two recordings. Up to five examples show the shortest resulting routes first. An absent prior route is shown as null. A shortcut alone cannot establish a match.
- **Merge** projects the first UUID onto the second. The second recording supplies display metadata. Both UUIDs resolve, artist blocks cover both sets of credits, and every observation keeps its source. The operation recomputes impact inside its transaction. A competing rating or two saved preferences for the same resulting move block the merge even if their text agrees. Review both before choosing which to keep.
- **Undo** retires an active decision and records the reason. Updating a projected preference edits its original row. A new preference belongs to the kept UUID. Undo preserves later edits. Multiple sources can point to one target. Undo incoming links before redirecting that target elsewhere. Chains and cycles are refused.

## Open question

The [identity model](../../architecture/data-model.md) separates future single-entry corrections from library-wide merges. See the [evidence review](../../architecture/data-research.md) for candidate matching and abstention.

Which identifiers can safely establish a match without asking the DJ?

# Recording identity and graph integrity

**Implemented through SQLite v7** · [Manual sessions](../features/sessions/README.md), permanent recording IDs, selected entry bindings, preference foreign keys, [reversible identity decisions](../features/track-identity/README.md#review-identity-decisions) and [gap resolution](../features/set-import/README.md#resolve-an-entry). The wider revision, occurrence correction and provider model below remains proposed. [Current storage](README.md) · [Research](data-research.md) · [Optional Spotify access](../integrations/spotify/README.md)

A DJ corrects a missing featured credit. Their favorite move should still work tomorrow. If the correction identifies a different edit, the old cue note must stay attached to the original edit.

Keep the source document immutable. Give each recording an opaque Lattice UUID once. Resolve individual entries to these IDs and rebuild the graph from those decisions. SQLite owns durability and constraints. Rust owns the meaning of an observation and the rules for resolving identities.

## What would change

The [v1 match key](../../crates/core/src/track.rs) hashes normalized title, ordered credits, version and external identifiers. Using it directly as a primary key could strand a rating after a correction. [Migration 4](../../crates/storage/src/recordings.rs) retains existing UUIDs and allocates a UUID once per new recording. The source continues to supply display metadata. The entry binding supplies identity.

Keep one graph node per recording or structural edit. A different outro can change a usable transition. Alternate encodings may point to the same recording. Keep file-specific cues with the file. Defer a composition or work table until we need composition-level search. A mashup could draw from multiple works.

## Persistent relationships

The diagram shows logical entities. Existing JSON remains the authoritative source for listing text, local candidates and evidence. The entry index stores references and order, avoiding a second editable copy of those facts.

```mermaid
erDiagram
    SET ||--|{ REVISION : preserves
    REVISION ||--o{ ENTRY : orders
    ENTRY ||--o{ RESOLUTION : receives
    RECORDING o|--o{ RESOLUTION : identifies
    RECORDING ||--o{ RECORDING_CREDIT : has
    ARTIST ||--o{ RECORDING_CREDIT : receives
    ARTIST ||--o{ ALIAS : uses
    REVISION ||--o{ SET_CREDIT : reports
    ARTIST o|--o{ SET_CREDIT : resolves
    RECORDING ||--o{ EXTERNAL_CLAIM : references
    RECORDING ||--o{ LOCAL_FILE : locates
    RECORDING ||--o| RATING : receives
    RECORDING ||--o{ TRANSITION_PREFERENCE : starts
    RECORDING ||--o{ TRANSITION_PREFERENCE : ends
```

| Owner | Key and invariant |
| --- | --- |
| Set import | Stable set UUID, with source locators stored separately. Keep the old UUID when a URL changes. One active revision per set, enforced by a pointer scoped to the same set. Alternate listings for the same performance require confirmation before grouping. |
| Revision | Immutable document plus digest, parent revision and actor. Identical reimport is a no-op. A changed listing is a conflict until explicitly accepted. Only the active revision contributes observations. |
| Entry | Unique (revision, entry key) and (revision, position). A candidate is addressed by this entry plus its candidate key. Rust validates references against that exact document. |
| Resolution | Append a decision with entry, selected candidate or evidence-backed correction, optional recording UUID, actor, time, reason and previous decision ID. An unresolved decision has no recording. Advance the entry's current pointer only if the expected previous ID still matches. |
| Credits | Ordered recording credits keyed by recording, role and position. Keep set performers separate. Preserve source spelling. Alias lookup is many-to-many because names collide. A confirmed alias alone cannot identify an edit. |
| External claims | Provider, identifier, recording, source and review status. Allow conflicting evidence. An accepted claim never changes the recording UUID. Apply provider-specific retention rules before storing any claim. |
| Local file | Device-local identity and path, linked to a recording. Moving a file changes the locator. Keep paths and credentials outside portable exports. |
| Taste | Foreign keys to recording IDs for ratings and ordered pairs. Keep current artist-name blocks effective for incoming unresolved credits. Restrict deletion of referenced identities. |

## Resolution and correction

1. Resolve a previously accepted entry decision first. A new import cannot undo local work. Carry a decision across revisions only after checking that the source entry and candidate still refer to the same evidence.
2. For a newly selected entry, look up candidates by normalized text and permitted external claims. Prefer an explicit portable binding from the same library. Until we have measured false matches, let similarity suggest a review only. A selected entry with uncertain identity can have its own provisional recording. An unidentified entry remains a gap.
3. Distinguish fixing one entry, changing a display credit and joining two recording identities. Preview each change with affected sets, edges, preferences and newly shortened paths. A decision must cite the evidence used. Keep rejected matches to avoid repeated suggestions on unchanged evidence.
4. For a confirmed merge, append a reversible redirect from one recording to another. Reject cycles and conflicting active targets. Preserve the original bindings and preferences. Resolve redirects when deriving results. If two active notes or ratings would collide, require an explicit choice before committing. Record that choice with the merge. Undo retires the redirect and restores earlier bindings. Edits made later remain on the recording explicitly targeted.
5. For a split, bind only the selected occurrences to a new recording. Never copy endorsements or cue notes automatically. Show any preferences that lose all observed support for review.

**Example.** One set reports A → X, another X′ → B. The credits differ by one artist. A confirmed X′ → X identity redirect makes A → X → B possible. Both observations retain their original entry keys. No source asserted A → B. Undo removes the cross-set route. Even when another route already exists, a false match can turn a long route into a tempting shortcut.

## Deriving the graph

Read one consistent snapshot. For each active revision, walk entries by position. Reset at set boundaries and unresolved entries. For each adjacent resolved pair emit one observation keyed by revision and both entry keys. Multiple pieces of evidence for the same pair of entries contribute once. Repeated plays at different positions count separately.

Keep the existing [origin statistics](../features/graph/README.md#transition-statistics). Store ownership separately from performance status. A plan must never add a play. Require an explicit declaration for personal performances. Preserve original imported labels, but require confirmation before treating another library's personal export as the receiving DJ's performance. Leave uncertain external listings as reported order. A reported sequence cannot establish mix technique, preference or who controlled a deck.

Compute counts before filtering. Keep scores, path results and recommendations disposable. Only add a materialized index after measuring query cost and proving parity with the rebuild.

## Safe migration and portability

- Back up the database and verify it opens. Enable foreign keys on every connection before starting the transaction. Keep the JSON contract version independent of SQLite migrations.
- At migration time, seed revisions and entry references from the original documents. Freeze existing v1 recording assignments, including the fallback for incomplete credits. Keep possible duplicates separate. Preserve artist blocks, ratings, notes, original URLs and portable set IDs. Report dangling preference keys and abort before swapping tables.
- Compare old and new graphs on the same snapshot. Require identical node IDs, ordered observation keys, markers, counts, origin totals, notes and ranked results for both views. Run integrity and foreign key checks. Roll back on any mismatch. Reopening a migrated library must add nothing.
- Keep single-set exports faithful to the source. For moving the library between Macs, a future versioned backup must preserve UUIDs, decisions, redirects and preferences, with an explicit ownership boundary. Two independent imports of raw JSON can receive different recording IDs. Restore the backup to retain identity. Never reconcile two libraries by bare UUID or name alone without verifying provenance.

## Verification contract

| Where | Required proof |
| --- | --- |
| Import | Reject broken references, blank supplied names, invalid new dates and duplicate keys. Keep unknown metadata absent. Historical exceptions remain readable and produce diagnostics. |
| SQLite | Enforce uniqueness, membership and foreign keys. Require an active revision belonging to the correct set and an active decision belonging to the correct entry. |
| Read-only audit | Report ambiguous names, conflicting versions, source duplicates, orphaned preferences and unsupported dates. Emit stable rule ID, severity, entity reference, evidence location and suggested action. No silent repairs. |
| CI with synthetic libraries | Correct one occurrence without touching its neighbors in other sets. Merge then undo. Reimport. Rebuild twice. Compare edge multisets, preferences and IDs. Include a repeated move, gap, planned set, two DJs sharing a name and two edits sharing an intro. |
| Graph arithmetic | Pair counts sum to known successors per origin. Rates sum to one within rounding tolerance when opportunities exist, otherwise rates are null. Personal exclusions leave full-history counts intact. |

**Next decision.** Exact import matching remains in place. Revision history, single-entry corrections, provider adapters and a portable backup command are future work.

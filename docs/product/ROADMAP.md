# Roadmap

[Vision](VISION.md) · [Feature index](../README.md)

**MVP · DJ a full practice set with Serato and Lattice on the same Mac.** See what is playing, get suggestions from available music using observed transitions, BPM and musical key, and retain a history of what was actually played. The DJ controls the decks. Lattice's session and recommendation loop must run offline and leave Serato playback and files untouched. Prioritize playable local files for Serato Stems. Streaming is optional.

## Available today

| Command | Capability |
| --- | --- |
| `sets` | Validate, import, inspect and export source documents. |
| `entries` | [Review gaps, select an existing candidate and undo a decision](../features/set-import/README.md#resolve-an-entry). |
| `tracks` | Search the selected recordings. |
| `transitions` | Inspect reported order and the evidence for each pair. |
| `graph` | Draw a neighborhood. |
| `path` | Find a route with the fewest observed moves in playback order. |
| `taste` | Save artist blocks and recording ratings. |
| `next` | Rank observed follow-ups by evidence and preferences, with sources. |
| `serato` | [Sync a read-only catalog, inspect matches and add tracks or static crates](../integrations/serato/README.md#library-sync). |
| `session` | [Replay a saved set, log confirmed plays and save personal history or practice](../features/sessions/README.md). |
| `doctor` | Audit library integrity, metadata coverage and possible duplicates offline. |
| `identity` | Find and enrich candidate pairs, preview and merge recordings, confirm aliases, reject matches and undo decisions. |

## Hybrid plan to the live MVP

[Serato feasibility research](../integrations/serato/README.md) found a local library and a history signal in DJ Lite on macOS. Connect the library immediately after session-aware suggestions. Use manual input and replay to exercise recommendations before connecting live deck events. Timing, cue rejection and hardware behavior still need rehearsal.

| Step | Deliverable | Proof |
| --- | --- | --- |
| 1 · Research complete | [Serato feasibility](../integrations/serato/README.md) | Identify a read-only source, its limits and a test for live readiness. Live deck observation remains pending. |
| 2 · Shipped | Manual session | Start, confirm a track, advance, correct and end. Track current and previous plays. An unknown breaks adjacency. A suggestion or an abandoned cue adds no play. |
| 3 · Shipped | [Replay](../features/sessions/README.md#replay) | Step through an imported set, pause, seek and restart. Use the same session logic. A seek resets context and replay writes no personal history. |
| 4 · Shipped | [Session-aware suggestions](../features/sessions/README.md#session-aware-suggestions) | Apply taste and a sample availability list, suppress repeats and distinguish personal from external evidence. Show when no observed follow-up is playable. Label any future metadata fallback separately. |
| 5 · Shipped | Serato library sync | Read BPM and key from a read-only Serato library snapshot. Match recordings and preserve missing values. Prefer accessible local files for Stems, distinguish streaming sources and flag uncertain availability. Check disconnected drives. |
| 6 · Shipped | [BPM and key compatibility](../features/sessions/README.md#live-terminal) | When observed choices are sparse, calculate compatibility on demand for eligible, available tracks. Respect taste and repeat filters. Label suggestions separately and keep graph edges strictly observational. Test missing metadata and tracks with no history. |
| 7 · Shipped | [Live terminal](../features/sessions/README.md#live-terminal) | Display the current track, recent plays, ranked choices and input status. Exercise stale input and manual correction in replay. |
| 8 · Implemented | Personal history import | Read a supported Serato session snapshot or verified export. Reimport without duplicate plays. Keep unplayed loads out and ambiguous edits open. |
| 9 · Awaiting rehearsal | Live observation | Feed the same session logic from a read-only Serato adapter. Run the [deck checks](../integrations/serato/README.md#performance-mac-checks). Reconcile provisional events with history exactly once. Retain manual confirmation if automatic detection fails. |
| 10 | Performance Mac rehearsal | Install the binary and transfer a consistent library backup. Mix local tracks offline with Stems. Test online streaming separately if useful. Verify accuracy, resource use and uninterrupted Serato playback when Lattice closes or restarts. |

The first useful demo is a replay-driven terminal. [Historical mix timing](../integrations/serato/README.md#historical-mix-timing) is a post-MVP research question. The MVP requires a full rehearsal on the DJ's Mac. Report manual and automatic operation separately.

### Recommendation eligibility for the MVP

Every identified recording in an intentionally imported DJ set and every confirmed personal play enters the recommendation pool automatically. Explicit track additions and selected crate imports also qualify. No second approval is needed. A recording can qualify even with zero observed transitions.

Serato library sync supplies metadata and availability. Indexing a track in Serato or Spotify, loading a deck, previewing a cue or replaying a set cannot add a candidate on its own. Both observed and BPM/key suggestions must use the same pool and respect blocks, availability and session repeats.

To verify sync, start with an eligible track and an unplayed catalog-only track with equally compatible BPM and key. Only the first may be suggested. Confirm a real play of the second and verify that it becomes eligible without a separate approval.

## After the MVP

**Weighted pathfinding** answers “How do I get to a particular track using moves I trust?” Live freestyle usually asks “What can I play next?” The existing `next` command already ranks one move. With equal positive costs, the cheapest path also uses the fewest moves. Weighting cannot create missing connections.

Revisit routing when DJs regularly choose a destination and history or ratings distinguish competing routes. Compare a familiarity-based route against the shortest one on real requests. Keep the shortest option and show why a longer route was suggested.

Defer full set generation, automated extraction from links, audio recognition and a native Mac interface until practice sessions show which would help most. Revisit recording families or automatic mixing only if the workflow calls for them.

## Later experiment · Contextual recommendations with Jev

After weighted routing, test whether [Jev](https://docs.typesafe.ai/introduction) can improve a short list of next tracks for a DJ goal such as “keep the energy up and move toward R&B.” Lattice supplies eligible options after taste filters. Give the model the recent sequence, the goal and those options, including a choice to abstain. Keep the local ranking available offline and on failure. Exclude Spotify catalog responses and private notes. A suggestion never creates an observation or changes a recording identity.

Compare local and contextual rankings on the same options. Hold out an entire set before building the graph, use only the preceding tracks as context and report how often the actual next track was available. Where it was available, compare top-three hits and ask the DJ which list they prefer without naming the method. Add an optional integration only if it improves real choices enough to justify the network dependency. No provider is required for entry review.

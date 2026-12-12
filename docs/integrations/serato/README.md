# Serato feasibility on macOS

[Roadmap](../../product/ROADMAP.md) · [Set import](../../features/set-import/README.md) · [Spotify catalog access](../spotify/README.md)

**Library sync and completed history import are available.** Live input is provisional until we measure it with a controller.

## History and live input

During practice, follow Serato without starting a manual session.

```sh
lattice session live --serato
```

The watcher reads committed history once per second. If deck 2 was loaded first but marked played later, it becomes current when that change arrives. Closing deck 1 then leaves deck 2 current. This tracks the order Serato reports plays, which can differ from what the crowd hears.

The watcher remembers this order in memory for one session. At startup, after a restart, with `--once` or for several new plays in one poll, only source timestamps are available to order those entries. Equal starts within a poll remain ambiguous. The ten-minute cutoff still uses the source timestamp. Closed-session imports use the original history order.

Recommendations use the library and preferences from launch. Restart after syncing. Pipe output for JSON lines on changes or add `--once` for one frame. Both skip capture.

- **Provisional** means a saved match or an exact source copy. A new play gets a temporary `serato:` ID only when asset ID, portable locator, title, artist and remixer agree with a usable audio asset. It can supply BPM and key even during processing. The watcher never persists this ID or offers a temporary play as a future pick. Sync the catalog for compatibility suggestions.
- **Gap** means identity or order is uncertain, including pending rows without a verified copy. No suggestions cross this gap.
- **Waiting** means there is no current open play.
- **Stale** suppresses suggestions on read failure, future timestamps or a start over ten minutes ago. This conservative cutoff also affects long tracks. Switch to manual input if needed.

### Practice

In the continuous terminal, capture starts at the first fresh current play. Older history stays out of the draft. Lattice follows observed order within one Serato session, including unresolved positions as gaps. Loaded cues alone never count.

1. After a mix, type `m` and press Return to mark the latest identified pair. Repeat on the same pair to unmark that attempt. The terminal shows both titles. Marks leave ranking and ratings unchanged.
2. Type `end` and press Return to stop watching and review. A mark on any attempt preselects its direction once. Type row numbers to change your choices.
3. Type `save` to promote only checked transitions into the active Lattice library. The command exits. Launch live again to use the updated graph.

The draft and marks live in memory. Closing the window, pressing Ctrl-C or typing `quit` discards them. Serato history is untouched. For a reusable file, export a range separately as described below.

By default the watcher leaves your graph untouched. Use the session ID and inclusive first and last entry IDs from live JSON to save a draft, even during an open session. A pair of adjacent plays works for a single transition. The draft uses Serato start order and includes all played rows between the endpoints. Review the order before importing.

```sh
lattice serato practice 7 11 18 > practice.json
lattice sets validate practice.json
```

Run `lattice serato review practice.json` to choose transitions. Type row numbers separated by spaces and press Return to toggle them. Use `all` or `none` to change the whole selection. A check mark means already saved and a dash means unresolved. Type `quit` to discard your selection or `save` to add it as personal observations without ratings.

Review groups the same two recordings in the same direction. A ×5 badge means five attempts in this draft. The first supplies the evidence when you save. Reverse moves have their own rows. Unresolved plays break the sequence. A repeat in another draft from the same Serato session is already saved, even if the entry numbers differ. A new Serato session can contribute another observation.

Only consecutive selected plays are saved together. Skipped rows and redundant attempts never create shortcuts. The original draft retains every attempt. Review checks saved entry bindings after corrections and merges. Overlapping practice and full-history imports for the same Serato session fail atomically in either order. Reimporting the identical document remains safe. A complete performance can still contain repeated moves.

### Completed history

After Serato closes a session, list it, preview the sequence and explicitly save it. Replace 7 with the listed ID.

```sh
lattice serato history
lattice serato history 7
lattice serato import-history 7
```

Only played rows count. Check overlapping decks and ambiguous edits in the preview. Equal starts and missing titles or artists leave unresolved positions. Open sessions and incomplete plays cannot be imported. The database identity and session ID keep repeat imports from duplicating evidence. A changed document for the same source conflicts. Save a performance via one route only, since manual history has a separate identity.

Observation never saves plays. Import writes only to Lattice. Set `LATTICE_SERATO_DB` to point at another master database for these commands or sync. No Spotify login is required by Lattice.

A DJ plays A, auditions B in headphones, ejects it and brings in C. Lattice should keep suggesting from A until the handoff and learn A → C exactly once. A library listing, a loaded deck and a confirmed play answer different questions.

## Library sync

```sh
lattice serato sync
lattice serato status
lattice serato search "Example title"
lattice serato crates
```

Default source on macOS is `~/Library/Application Support/Serato/Library/master.sqlite`. Supply a path after `sync` to use another consistent snapshot. A query-only read transaction sees committed WAL changes. Lattice caches audio asset metadata, local paths and static crate membership in its own database. It reads no credentials, history or audio content. An unsupported schema or busy source fails the refresh without replacing a previous snapshot. Sync again after changes or moving machines. Keep the database private.

Search returns up to 100 matches. IDs belong to this snapshot. Check them after each refresh. A null recording ID indicates no exact binding. Automatic matching uses the existing normalized recording key, including ordered credits, version and provider IDs. Comma-space separates artist credits and the remixer field supplies the version. Incomplete credits stay unbound. This deliberately misses variants or different credit spellings. Check possible duplicates with `lattice doctor`.

- `lattice serato add 42` admits one selected asset.
- `lattice serato import-crate 7` admits identified members of one static crate (type 1). Smart crates and streaming playlists are outside this cut.
- `lattice session play asset:42` confirms a real play in an active manual session. Undo or closing as practice withdraws eligibility based solely on that play. The log keeps the ID for audit. Explicit additions and personal imports keep their own eligibility.
- Sync, browsing and replay alone add no candidates. Adding or importing a crate creates no observations. The selected pool persists independently of the cache.

After sync, session recommendations default to readable local files. A local copy wins over streaming. Missing, corrupt, stale and unrecognized locations are excluded. File checks run when the engine loads, including manual refresh. Restart a replay after changes. Readability cannot prove decoding or Stems readiness.

For streaming, add `"allow_streaming": true` to the existing Lattice config. Stream availability remains unverified. No service login is required by Lattice. The optional `available_recordings` list further restricts both types of choice.

## Repeated guest credits

Serato sometimes includes the same guest twice. For example, with artists `Example DJ, Guest`, Lattice reads `Intro (feat. Guest)` as `Intro` and keeps both artists in order. The trailing credit must name a non-primary artist in full, ignoring case. Unlisted guests, remix labels and the remixer field stay intact.

Catalog sync, live observation and history preview/import share this rule. Run `lattice serato sync` again to refresh a previously cached catalog. Existing recordings and saved sets stay unchanged. If a previously imported set differs after normalization, the immutable importer reports a conflict.

## Evidence from DJ Lite 5.2.0

On one Mac, a read-only SQLite connection with query-only mode could inspect the active library. These are implementation observations from one build. Recheck on the performance Mac after any update.

| Observed | Implication |
| --- | --- |
| `~/Library/Application Support/Serato/Library/master.sqlite` contained `asset`, `history_session` and `history_entry`. A legacy `~/Music/_Serato_/database V2` also existed. | Probe for supported tables and columns. The legacy file alone cannot identify the active format. |
| Library rows included title (`name`), artist, length, BPM, key, missing and stale flags. The aggregate coexisted with `root.sqlite` and `spotify.sqlite`. | Start with the aggregate. Avoid importing all three as separate collections. Treat IDs as source references within an installation until stability is measured. |
| History was initially empty. A DJ Lite row later appeared with a deck, start time, `played=1` and `end_time=-1`. Its asset ID joined to the aggregate and its portable ID matched a Spotify asset. | A streaming entry can be visible before a final end time. Use a source-scoped session and entry key for reconciliation. Preserve the Lattice recording UUID independently. |
| The same row stayed unchanged during a 90-second passive watch at two-second intervals. No deck controls were operated. | No measured delay from audible start, cue rejection, handoff or end event. An open row alone cannot prove the current track. |

No audio, playlists, account details or database samples belong in repository fixtures. Use synthetic rows for development. The probe required no Spotify Web API credentials or access to Serato's streaming keystore.

## Input options

- **Local history first.** [Serato advertises a History panel in Lite](https://serato.com/dj/lite). The detailed [History guide](https://support.serato.com/hc/en-us/articles/223455687-History) documents Pro session exports, unplayed loads, crossfader and channel behavior, and ejection. Verify export formats and play semantics separately in Lite. A completed session can still help with personal history if live updates arrive late.
- **Implementation reference.** [SSLScrobbler](https://github.com/ben-xo/sslscrobbler#113-serato-dj-4x-and-the-pdo_sqlite-extension) documents SQLite for Serato 4 and binary session files for older versions. Reuse Lattice's Rust SQLite dependency for a narrow reader. An older parser's support does not validate Lite 5.2. [Now Playing](https://nowplayingapp.com/help/guide/track-sources/serato/) describes a separate remote integration and explicitly excludes Lite from detection.
- **Online fallback deferred.** [Live Playlists](https://support.serato.com/hc/en-us/articles/223455827-Playlists) uploads session information to Serato. Avoid a publishing or account dependency for a local assistant. No documented, supported local live-deck API for this Lite build was established in this review.

## Local files and Stems first

Use a small crate of locally acquired, playable files for the first rehearsal. [DJ Lite references the original paths](https://support.serato.com/hc/en-us/articles/360000067236-Importing-Music), so put files in a stable folder before importing. Confirm availability again after moving a file or disconnecting a drive. An indexed row alone cannot establish that Serato can load it.

[DJ Lite supports preparing Stems in advance or using them on demand](https://support.serato.com/hc/en-us/articles/5852995594511-Stems-with-Serato-DJ-Lite). Prepare a few tracks in the Stems crate and leave another for on-demand testing. Serato owns separation and playback. Lattice should prefer the verified local source when a recording also has a streaming copy. Keep file availability separate from recording identity. Leave Stems readiness unknown until verified.

## Streaming and availability

[Lite 5.2.0](https://serato.com/dj/lite/downloads) introduced Spotify batch analysis. Metadata can be present before playback. A cached row cannot guarantee that a stream will load. Keep unavailable and unknown states distinct. Never infer a successful play from analysis or playlist membership.

[Spotify in Serato](https://support.serato.com/hc/en-us/articles/13442331645711-Serato-DJ-Spotify-Frequently-Asked-Questions) needs Premium and network access and does not support Serato Stems. [SoundCloud Go+ in Lite](https://support.serato.com/hc/en-us/articles/360000680055-Serato-DJ-Lite-SoundCloud-Frequently-Asked-Questions) also needs a connection. Neither subscription supplies the live observer. Keep Spotify optional for a separate online check. Add a second service only for catalog coverage or a provider-specific test.

Keep Serato's streaming login separate from the optional Lattice catalog display. Review provider permissions before using provider metadata beyond display. Exclude Spotify content from model inputs and benchmarks. Do not copy audio or credentials.

## Proposed adapter

1. Open the existing source database read-only with short queries and a bounded busy timeout. Use a consistent snapshot for bulk reads including committed WAL changes. Never run Lattice migrations on the source, force a checkpoint or copy a live main file on its own.
2. Feed manual input, replay and later Serato observations into the same session logic. Keep raw deck observations provisional. Replay, seeking, suggestions and abandoned cues never create personal plays.
3. Track changes to existing entries as well as new IDs. Deduplicate within a source installation and session. Reconcile final history with live observations before committing personal evidence. Preserve unknown positions as gaps. Keep overlaps ambiguous until the order is supported.
4. If the schema changes, reads fail or the signal goes stale, show the input state and allow manual confirmation. Do not guess the audible deck. Lattice must be safe to close while Serato continues.

## Performance Mac checks

Record the app edition, version, controller and mixer mode. Compare a timestamped manual log against the first observed row, played flag changes, deck, end updates and final History panel. Start with local tracks. Repeat with Spotify only for streaming coverage.

| Exercise | Required outcome |
| --- | --- |
| Play A, cue B privately and unload B | No B play or learned move. |
| Bring in C with both decks running, then try channel faders without crossfading | Compare each handoff with the audible change. Measure typical and worst delay. No double-counting. |
| Isolate vocals on A over B, toggle drums and restore the full mix | Stems changes alone create no additional plays. Check audio continuity and suggestion latency during on-demand analysis. |
| Replay A, interrupt the reader and reconnect | Retain legitimate repeats. Re-reading the same session adds zero duplicate plays. |
| Disconnect streaming, remove a test drive or use an unsupported schema | Show uncertainty, retain manual control and keep Serato unaffected. |
| Run a full set and close Lattice mid-track | Check CPU, memory, audio continuity, final playback order and missing or spurious plays. |

Only promote history to automatic live input if it consistently identifies the intended track early enough to choose the next one and rejects cue-only loads. If it updates only on eject or cannot distinguish decks, use it for reconciliation and keep the live selection manual while evaluating alternatives.

## Historical mix timing

Post-MVP research only. Once live selection works, investigate whether the DJ can recall where they typically leave recording A and enter recording B. For repeated performances of the same directed pair and edits, show the number of usable examples and the spread of their playback positions. Only summarize a typical window if those observations agree.

First verify both decks' positions against an audible handoff. Check cue-only loads, seeks, overlapping decks, loops, tempo changes and Stems. A set marker locates a moment in a source mix. A manual confirmation records wall time. Neither establishes a deck's playback offset. If the signal is unreliable, leave the timing unknown. The recommendation engine needs no timing signal, audio analysis or new storage fields for this experiment.

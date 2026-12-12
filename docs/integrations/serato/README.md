# Serato feasibility on macOS

[Roadmap](../../product/ROADMAP.md) · [Set import](../../features/set-import/README.md) · [Spotify catalog access](../spotify/README.md)

**Research · 12 December 2026.** Build the manual session and replay loop next. A local library reader looks feasible. Test history as a source of plays before depending on it for real-time deck state. No Serato integration ships with this research.

A DJ plays A, auditions B in headphones, ejects it and brings in C. Lattice should keep suggesting from A until the handoff and learn A → C exactly once. A library listing, a loaded deck and a confirmed play answer different questions.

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

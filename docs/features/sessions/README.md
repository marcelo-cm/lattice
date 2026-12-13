# Sessions

Confirm each track when you actually play it. A cue or suggestion alone adds nothing. Use a unique library title or recording ID. Deck numbers are optional labels. A new play advances the timeline without assuming another deck stopped.

```sh
lattice session start
lattice session play "Track A"
lattice session gap
lattice session undo
lattice session play "Track B" --deck 2
lattice session status
lattice session end
```

Here, undo removes the unknown position, so A → B counts as one transition. Leave the gap in place to prevent that connection. Undo always removes the last remaining step while active. Repeated plays are allowed.

One session can be active per database. Close the terminal and resume with `lattice session status`. Inspect a closed timeline with `lattice session status 1` using its session number. Output defaults to terminal text interactively and JSON in pipes. Override with `--format json` or `--format terminal`.

## Defaults

No configuration is required. Plain `session end` archives a practice locally. Use `session end --personal` to save the confirmed sequence as one personal set in the graph. This requires at least one play. Closing is final.

To save performances by default, set `session_personal` to true in `~/Library/Application Support/Lattice/config.json` or the file named by `LATTICE_CONFIG`. Keep any existing settings.

```json
{"personal": true, "session_personal": true}
```

Now plain `session end` saves a personal set. Use `session end --practice` for a one-off rehearsal. The separate `personal` setting controls taste filtering on queries and defaults to true.

The terminal reports observed pairs. The existing JSON field `transitions` counts adjacent confirmed plays, including repeats. It says nothing about mixing technique. A gap has null `track` and `recording_id`.

Personal saves reuse each confirmed library ID even if credits are incomplete. A historical snapshot preserves what the DJ saw. Undoing an entry decision cannot delete a recording referenced by the session log, including a retracted play.

Manual confirmations record wall time. Serato playback and files stay untouched.

## Session-aware suggestions

After confirming a track, run `lattice session next`. For example, if both A → B and A → C have evidence and you played B earlier tonight, only C remains. This query reads the active session without advancing it. Use [standalone next](../graph/README.md#choose-the-next-track) for a track outside a session.

- Start with the same observed pairs, taste settings and weights as standalone next. Personal and imported counts are shown separately. They contribute equally to the evidence score.
- Suppress every recording already played in this session, including merged identities. Undo removes the retracted step from consideration. A gap clears the current recommendation and keeps earlier plays excluded.
- Before [Serato sync](../../integrations/serato/README.md#library-sync), availability defaults to unknown. To restrict suggestions to a sample crate, add `available_recordings` to the [config file](#defaults). Copy recording IDs from `lattice tracks search`. An empty array allows nothing. Unknown IDs produce an error.

```json
{"available_recordings": ["0b5938e5-3476-46f5-a51e-b993539627d6"]}
```

Replace the example UUID with one from your library. Listed availability is a manual assertion. After sync, the list further restricts the available catalog matches. An empty `suggestions` array means no observed move qualifies. Check `compatible` separately. JSON includes the evidence sources, origin counts, scoring breakdown and any personal note.

## Live terminal

During `lattice session live --serato`, type `m` and press Return to flag the last transition. Use `end` to [review the captured practice](../../integrations/serato/README.md#practice). Only `save` promotes choices to the graph.

Run `lattice session live --serato` with a DDJ-REV1 connected on macOS and Swift installed. Move each channel fader and the crossfader once to replace the question marks. Deck titles come from open Serato entries, including cues. Only played entries inform recommendations. “Possible overlap” means both faders are up and the crossfader is between endpoints. Audio may be silent. Restart the command after reconnecting the controller. JSON and one-shot reads stay Serato-only.

```sh
lattice session live "Example set"
```

With a set, rehearse against the read-only replay below. Use `stale` to simulate lost input. Choices disappear until the next step, seek or restart. Use `seek N` to correct the position. No manual session is required.

For manual input, run `lattice session start` once and then `lattice session live`. Type `play TITLE`, `play asset:42`, `gap` or `undo`. After 120 seconds without input the display marks the source stale and hides choices. Press Return to refresh and confirm context. Quit leaves the session active. Close it separately with `lattice session end`. For automatic input, use [provisional Serato observation](../../integrations/serato/README.md#history-and-live-input). Neither mode controls audio.

The dashboard shows three recent positions, current track, input state and choices. Piped output uses JSON lines. Observed moves keep their scores and sources. If fewer than three qualify, compatible recordings can fill remaining places. They need a known key and tempo within 4% of the current track. Local copies rank first, then identical keys, relative major/minor, then adjacent Camelot numbers in the same mode. Smaller absolute tempo differences and then recording ID break ties. Missing metadata cannot generate a compatibility suggestion. These calculations leave observed edges and paths unchanged.

## Performance feedback

The continuous Serato terminal keeps a private, local controller log by default. Add `--no-capture` to skip it. One-shot and JSON observations never start a log. The terminal still offers its normal practice review and only an explicit save promotes plays. Quitting leaves the log available even if you discard the practice.

```sh
lattice session feedback
lattice session feedback --format json
lattice session feedback path/to/performance.jsonl
```

The latest log lives in `~/Library/Application Support/Lattice/library.sqlite3.performances/` by default. A custom library gets its own sibling directory with `.performances` appended. Files contain private track names and controller actions. Delete individual files to forget a rehearsal. These logs stay outside the graph and library transfers.

Each version 1 JSON line has a kind, data and microseconds since launch. The start row anchors wall time. MIDI rows also carry CoreMIDI host ticks and microseconds for measuring intervals. Deck reports include loaded titles and Serato's latest played entry. Focus records which track Lattice displayed. A single raised channel can select the other open play among the last two when the crossfader allows it. Practice order stays unchanged.

Review shows button presses, repeat pad intervals and how long both channel faders were full before a drop to zero. A pause of at least 250 ms with both channels down prompts a listening check. This threshold is a review aid. It cannot establish audible silence or a mistake. Sampler pad names assume [Replace Sampler with Stems](https://support.serato.com/hc/en-us/articles/5852995594511-Stems-with-Serato-DJ-Lite). Presses alone cannot establish stem state, loop length, beat alignment or audio quality.

When a fresh played recording matches a starting track in a favorite DJ's set, review links to the corresponding YouTube performance up to 15 seconds before the next track marker. A marker is approximate. It cannot tell us when they moved a fader. Following a link is optional. Default capture only logs events.

## Audio review

On macOS with Swift installed, opt in for one continuous terminal session. Allow Screen & System Audio Recording if prompted. The helper requests Serato app audio only. It never falls back to the microphone. Check the recording status before mixing. Use quit or end to finalize the private AAC recording beside the log. Remove both the .m4a and .jsonl to discard it.

```sh
lattice session live --serato --audio
lattice session feedback
lattice session evaluate practice.m4a --at 42 --reference example.m4a --reference-at 98
lattice session evaluate practice.m4a --at 42 --reference 'https://www.youtube.com/watch?v=lCpWVli_SCA' --reference-at 758
```

Install FFmpeg for analysis. Only explicit YouTube references require yt-dlp and network access. The reference streams through memory. Your practice file stays local. Feedback automatically checks recorded fader handoffs after both channels were full. Timing relative to the first audio event is approximate. For other moves, choose a center in seconds with at least eight seconds of audio on each side.

Each 16-second window compares the first and last six seconds for RMS level change and estimated rhythmic pulse. Weak pulse evidence reads as unclear. The middle four seconds measure the shift in low-frequency share relative to the flanks and the quietest quarter-second relative to the quieter flank. Listen for the effect of changes in level, bass or space. Intentional breaks can trigger prompts. These measurements cannot establish beat alignment, stem choices or musical quality on their own. They leave recommendations unchanged.

### Optional musical review

When a handoff feels early or two hooks seem to compete, use the following offline review to locate passages worth replaying. It runs after practice. Live input and graph weights stay unchanged.

With uv installed, run the first command once while online to cache Python, dependencies and the [Hybrid Demucs weights](https://docs.pytorch.org/audio/stable/generated/torchaudio.pipelines.HDEMUCS_HIGH_MUSDB_PLUS.html). The model alone uses about 320 MiB. Set the environment variable in your shell or launcher to enable this for both commands.

```sh
uv run --no-project --python 3.12 --with torch==2.8.0 --with torchaudio==2.8.0 --with numpy==2.2.6 python -c 'import torchaudio as a; a.pipelines.HDEMUCS_HIGH_MUSDB_PLUS.get_model()'
export LATTICE_MUSICAL_REVIEW=1
lattice session feedback
lattice session evaluate practice.m4a --at 42
```

Each seekable window gets a second stereo decode and local CPU pass. Budget several seconds per handoff. A public reference may therefore stream twice. The helper checks the cached model digest before loading it. Missing tools, unavailable weights or piped audio leave basic feedback available with a notice.

Offsets under `musical_review` in JSON are seconds from the marker. Negative means earlier. Terminal timestamps are absolute seconds into the file.

- `phrase_candidate_offset_s` locates the strongest sustained backing change within six seconds either way. It compares median drum, bass and other stem levels over two seconds on each side. Weak contrast returns null. A breakdown, fader move or loop exit can produce a change. This does not locate a guaranteed downbeat or measure the alignment of two independent grids.
- `possible_vocal_overlap_offset_s` gives one listening cue within four seconds of the marker. It requires two harmonic series in at least five of six consecutive 100 ms frames with audible estimated vocals. Null means insufficient evidence. Harmonies and separation artifacts can trigger it. Unpitched speech, unison vocals and brief collisions may escape detection.

## Audition alternative transitions

If a hard swap feels early, keep the incoming hook fixed and try leaving the previous track four or eight bars earlier or later. Give Lattice the two local source files and their original cue positions in seconds. A mixed recording alone cannot restore the parts of each track that were cut.

```sh
lattice session alternatives outgoing.mp3 incoming.mp3 \
  --out-at 96 --in-at 16 --output practice-cuts
```

The command reads BPM tags using ffprobe. Use `--out-bpm` and `--in-bpm` for missing or inaccurate tags. It assumes constant tempo, four beats per bar and a ratio within 6% of unity. For example, at 120 BPM a four-bar delay moves the outgoing exit from 96 to 104 seconds. The incoming track still starts at 16 seconds.

FFmpeg creates a new directory of 18-second MP3 previews. Every cut lands at nine seconds with a brief fade on each side to avoid clicks. The incoming track plays at the outgoing tempo. All previews share the same gain. These are full-track hard cuts without loops, stems or an overlapping blend. The baseline uses your supplied timing. Out-of-range alternatives are omitted. Existing directories are refused to avoid overwriting a previous comparison.

Each preview runs through audio review, including optional musical review if enabled. With `--format json`, `previews` lists each signed bar offset, exit time, file path and reading. An unavailable reading leaves the preview intact with a review error. Review times refer to the clip. No preview enters the graph or changes a Serato cue.

## Replay

Explore a saved set without creating a performance. Start with a local number, portable UUID or unique title fragment. Use `lattice sets list` to disambiguate titles.

```sh
lattice session replay "Example set"
```

The first entry appears paused. Type a command and press Return.

| Input | Effect |
| --- | --- |
| Return or `next` | Advance one entry and pause |
| `play` | Advance every three seconds until paused or at the last entry |
| `pause` | Hold the current entry |
| `seek 9` | Jump to entry 9, clear previous context and pause |
| `restart` | Return to entry 1 with fresh context |
| `quit` or end of input | Exit and discard the cursor |

Replay simulates the track order without playing audio. Source markers are for reference. Missing markers display as `--:--`. Gaps remain in the timeline and clear both current and previous tracks. A later known entry becomes current with no predecessor.

Each frame includes session-aware suggestions. The replayed set contributes catalog identities for matching and taste, but zero occurrences, observations or follow-up counts to ranking. JSON identifies the withheld source by portable UUID in `excluded_set_id`. Only positions reached since the last seek or restart count as played. Gaps preserve the repeat filter. The actual next entry is never used to rank choices.

Replay reads a snapshot with entry corrections and canonical recording IDs while retaining the original track credits. It never updates the library, including when a manual session is active or `session_personal` is enabled.

For agents, pipe commands on stdin. Piped stdout defaults to one JSON object per line, starting with the initial frame. Each frame includes the set identifiers, source entry key, position, total, marker, state, current and previous. Use `--format json` to force this in a terminal.

```sh
printf 'seek 2\nnext\nrestart\nquit\n' | lattice session replay 1 --format json
```

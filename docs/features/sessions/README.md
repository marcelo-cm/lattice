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

# Manual sessions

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

Manual confirmations record wall time. Serato playback and files stay untouched.

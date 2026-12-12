# Graph

[Feature index](../../README.md) · [Glossary](../../product/GLOSSARY.md)

Answer questions about possible next tracks while keeping the source of each connection visible.

## Draw a neighborhood

```sh
lattice graph "Vroom Vroom"
lattice graph "Spring breakers" --depth 2 --format mermaid
lattice graph "Neverender" --depth 3 --format json
```

Choose a track by UUID, exact title or unique search term. Ambiguous names print matching IDs. Depth defaults to one hop. Zero shows the center alone unless it has a self-loop.

Distance counts links in either direction. The view includes every observed arrow between the tracks in range. Read arrows in playback order. A branch can combine observations from different sets.

The default terminal view marks your track with `◉`. Read from top to bottom. A split shows different tracks played next. A merge shows different ways into a track. When cycles or overlapping branches would make the arrows ambiguous, the CLI prints each directed pair on its own line.

Use `--format terminal` or its older alias `--format ascii` for the Unicode diagram. Piping the output or setting `NO_COLOR` disables color. For wide graphs, reduce `--depth` or use `--format mermaid` for a Markdown flowchart. JSON returns the center UUID, nodes and directed edges with source observations.

## Find a path

```sh
lattice path "Vroom Vroom" "Hot In It"
lattice path "The Boy" "Go Ahead" --format json
lattice path "Cheerleader" "Smooth Operator" --format mermaid
```

Supply a title, unique search term or UUID for each endpoint. The CLI follows playback order and returns one path with the fewest transitions. Breadth-first search visits outgoing tracks in UUID order to break ties. The same track at both ends takes zero moves. If no route exists, the command exits with an error.

A route can switch sets at a shared recording. Each step has evidence, but the full route may never have been played together. JSON lists nodes and edges in order, marks the start as `center` and includes every source observation for each step. Path length says nothing about mix quality.

## Choose the next track

```sh
lattice next "Vroom Vroom"
lattice next "Vroom Vroom" --format json
lattice next "Vroom Vroom" --all
```

Only recordings observed immediately after the starting track qualify. The current recording is never suggested as its own follow-up. Score each eligible move with one point per observation up to five, plus five for a liked destination, eight for a favorite DJ and ten for a [liked transition](../transitions/README.md). Bonuses add up. Break ties by descending raw count, then ascending recording UUID. Points express ranking priority, not musical compatibility.

Add `"favorite_djs": ["DJ Example"]` to config.json to favor transitions from sets credited to that DJ. The default is an empty list. Names ignore case and extra spaces. A handle like `@djexample` also matches. One or more matching set credits earn the same eight points, even across multiple sets. Recording artists alone never qualify. This applies to personal next and session rankings, including replay after excluding the replayed set. Restart a live session to reload configuration.

JSON exposes `weight` with `evidence`, `favorite_dj_bonus`, `track_bonus`, `transition_bonus` and `total`. The `liked` flag refers to the destination. A personal `note` adds no points. A disliked direction disappears from personal graph, path and next results. Paths still minimize hop count. Use `--all` to ignore personal feedback and hide notes.

Each result lists its source sets and the next track's listening marker in minutes and seconds when available. JSON includes all source observations and returns an empty suggestions array if nothing qualifies. In full history mode the CLI ignores ratings, so no suggestions are marked liked.

## Transition statistics

To see whether a move is your own habit or something you heard in other sets, run `lattice transitions check "Vroom Vroom" "Everytime"`. The same `stats` object appears in `transitions from`, `transitions to` and `next --format json`.

For each [set origin](../set-import/README.md), `count` measures A → B and `followups` counts every known successor of A, including repeats. A at the end of a set or before a gap contributes nothing. The `rate` is their ratio before taste filters. If you chose B twice in three opportunities, your personal rate is 2/3 regardless of other DJs' choices. Zero means you chose other tracks every time. Null means there were no known opportunities.

Each origin reports its latest known performance date in the source's calendar. Unparseable values remain on observations as supplied. Each observation includes `origin`, `performed_at` and `set_artists`. Across both origins, `distinct_sets` counts set UUIDs and `distinct_credits` counts nonblank performer names ignoring case and repeated whitespace. Aliases stay separate. A group credit does not identify who made a particular move.

The ranking formula still uses the combined count. The origin split and date have no extra influence on ranking.

## Personal views

The `graph`, `path` and `next` commands apply taste preferences by default. If a set goes A → B → C and you dislike B, hiding B also removes both moves. A → C needs its own observation. Track search, raw transitions and set commands still show the original history.

The optional file `~/Library/Application Support/Lattice/config.json` sets the default. Set `LATTICE_CONFIG` to use a different file. Missing files default to personal mode. Use `--all` or `--personal` to override the file for one command.

```json
{ "personal": true }
```

Set `personal` to `false` for full history by default.

```sh
lattice taste block-artist "Guest DJ"
lattice taste like "Neverender"
lattice taste dislike "Go Ahead"
lattice taste check "Go Ahead"
lattice graph "Neverender"
lattice path "The Boy" "Neverender"
lattice taste list
lattice taste clear "Go Ahead"
lattice taste unblock-artist "Guest DJ"
```

Artist blocks match complete primary and featured credits across present and future imports, ignoring case and extra whitespace. Aliases and uncredited samples need separate review. A blocked collaborator excludes the recording even if you like it. Likes affect only the ordering of next tracks. Ratings use the recording UUID, so other edits keep their own preferences. Use a UUID from `tracks search` for ambiguous titles.

Preferences live in the local SQLite library and stay out of set exports.

## Query the graph

```sh
lattice tracks search "Pink Diamond"
lattice transitions from <track-id>
lattice transitions to <track-id>
```

Use the track UUID returned by search. Omit the search term to list every selected track. The search matches part of a title, artist, featured artist or version. A known track with no neighbors in the requested direction returns an empty array. An unknown UUID returns an error.

Each directed pair has a count of consecutive appearances and the observations behind it, ordered by set UUID and document position. The most frequent pairs come first. Each observation links both entry keys and listening markers to the original source. Use `lattice sets inspect <set-id>` to check the candidates, evidence and review notes.

## What counts

Only adjacent selected entries in the same set contribute a sequence. An unresolved entry breaks the chain even if it has a candidate. A repeated track contributes each time it appears. The count measures reported order. It cannot tell you whether a DJ blended the tracks or liked the result.

The CLI derives the graph in memory from SQLite on each query. It reads each selected entry's [saved recording ID](../track-identity/README.md). Older libraries migrate on open without reimporting. Independently importing set documents on another device can assign different UUIDs and change the order of tied results.

## Future personal history

Two external sets list A followed by B. A personal session shows A followed by C. Asking what others tried should surface B with both references. Asking what the DJ played should surface C.

## Open question

How should results distinguish a missing play record from a DJ explicitly saying they have never tried a move?

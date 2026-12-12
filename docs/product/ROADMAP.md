# Roadmap

[Vision](VISION.md) · [Feature index](../README.md)

## Available today

| Command | Capability |
| --- | --- |
| `sets` | Validate, import, inspect and export source documents. |
| `tracks` | Search the selected recordings. |
| `transitions` | Inspect reported order and the evidence for each pair. |
| `graph` | Draw a neighborhood. |
| `path` | Find a shortest route in playback order. |
| `taste` | Save artist blocks and recording ratings. |
| `next` | Suggest observed follow-ups with sources. |
| `doctor` | Audit library integrity, metadata coverage and possible duplicates offline. |
| `identity` | Preview recording merges, confirm aliases, reject matches and undo decisions. |

## Milestones

| Milestone | What a DJ can do | Proof |
| --- | --- | --- |
| 1 · Shipped | Give an agent a small, ordered tracklist and ask what followed a track. | The answer cites the set. Importing twice leaves counts unchanged. An unknown entry breaks the chain. |
| 2 · Start from a link | Ask an agent to extract a published set and fix a mistaken match. | The correction updates affected connections. The original listing stays inspectable. |
| 3 · Compare with personal history | Bring in a Serato history export and save a practice note. | A DJ can separate their own plays, saved moves and other DJs' sequences. |
| 4 · Partly shipped | Find a path between two tracks. Routing by familiarity remains open. | Each step includes its evidence in JSON. |

Investigate audio recognition for sets without tracklists and live Serato detection separately. Both need real-world validation. Start native Mac interface design after the terminal workflow proves useful.

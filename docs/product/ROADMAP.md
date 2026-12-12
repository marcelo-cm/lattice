# Roadmap

[Vision](VISION.md) · [Feature index](../README.md)

## Available today

| Command | Capability |
| --- | --- |
| `sets` | Validate, import, inspect and export source documents. |
| `entries` | [Review gaps, select an existing candidate and undo a decision](../features/set-import/README.md#resolve-an-entry). |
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

## Later experiment · Contextual recommendations with Jev

After weighted routing, test whether [Jev](https://docs.typesafe.ai/introduction) can improve a short list of next tracks for a DJ goal such as “keep the energy up and move toward R&B.” Lattice supplies eligible options after taste filters. Give the model the recent sequence, the goal and those options, including a choice to abstain. Keep the local ranking available offline and on failure. Exclude Spotify catalog responses and private notes. A suggestion never creates an observation or changes a recording identity.

Compare local and contextual rankings on the same options. Hold out an entire set before building the graph, use only the preceding tracks as context and report how often the actual next track was available. Where it was available, compare top-three hits and ask the DJ which list they prefer without naming the method. Add an optional integration only if it improves real choices enough to justify the network dependency. No provider is required for entry review.

# Product glossary

[Documentation](../README.md) · [Problem](PROBLEM.md)

Generated from core Rust docs and `tools/policy.toml`. Run `just glossary` to refresh.

| Term | Owner | Meaning |
| --- | --- | --- |
| Asset | [track](../../crates/core/src/track.rs) | Tempo, musical key and availability of one matched source copy. |
| Audit | [doctor](../../crates/core/src/doctor.rs) | A library inspection with coverage and actionable diagnostics. |
| Availability | [track](../../crates/core/src/track.rs) | What the latest catalog snapshot and a local file check can establish about playback. |
| Candidate | Product | One possible recording for a set entry. Its key is local to that entry. |
| Compatibility | [graph](../../crates/core/src/graph.rs) | A tempo and key match offered separately from observed sequences. |
| Coverage | [doctor](../../crates/core/src/doctor.rs) | Counts across the unfiltered library, including gaps in source metadata. |
| Direction | [graph](../../crates/core/src/graph.rs) | The endpoint used to look up incoming or outgoing sequences. |
| EdgeWeight | [taste](../../crates/core/src/taste.rs) | Ranking points for an observed pair. These are not probabilities. |
| Entry | [set](../../crates/core/src/set.rs) | One position in a set, including an unidentified recording. |
| Evidence | [set](../../crates/core/src/set.rs) | A reference supporting an entry or a particular candidate. |
| EvidenceKind | [set](../../crates/core/src/set.rs) | The kind of information used to support an entry. |
| Finding | [doctor](../../crates/core/src/doctor.rs) | A diagnostic with evidence references and a suggested next action. |
| Gap | Product | An unknown position that breaks adjacency on both sides. |
| Graph | [graph](../../crates/core/src/graph.rs) | Tracks and the directed sequences supported by imported evidence. |
| KeyRelation | [graph](../../crates/core/src/graph.rs) | The harmonic relationship between two recordings on the Camelot wheel. |
| Link | [graph](../../crates/core/src/graph.rs) | A directed pair of track IDs and its observations. |
| Node | [track](../../crates/core/src/track.rs) | One identified recording and its occurrence count in the graph. |
| Observation | [graph](../../crates/core/src/graph.rs) | One source reporting two adjacent selected entries in playback order. |
| ObservedSequence | [graph](../../crates/core/src/graph.rs) | A directed recording pair with all observations of that order. The CLI exposes these through transitions. |
| OriginStats | [graph](../../crates/core/src/graph.rs) | Frequency of a directed pair within one origin's history. |
| Path | Product | A route following directed links in playback order. Different steps may come from different sets. |
| Play | Product | An occurrence of a track being played. A planned entry alone cannot establish a play. |
| Position | [graph](../../crates/core/src/graph.rs) | An entry key and optional listening marker in one set. |
| Rating | [taste](../../crates/core/src/taste.rs) | A personal like or dislike for a recording or a directed move. |
| RecordingId | [track](../../crates/core/src/track.rs) | Permanent library identity captured at confirmation, independent of display metadata. |
| Replay | [session](../../crates/core/src/session.rs) | An in-memory traversal of a saved set. Only uninterrupted steps share context. |
| ReplayStep | [session](../../crates/core/src/session.rs) | One source entry in a replay, preserving its original key and optional listening marker. |
| Rule | [doctor](../../crates/core/src/doctor.rs) | A closed library check with a stable code, severity and suggested action. |
| Selection | [set](../../crates/core/src/set.rs) | A chosen candidate key or an explicit unresolved entry. |
| Sequence | Product | The order reported by a source. Order alone cannot establish how two recordings were mixed. |
| Session | [session](../../crates/core/src/session.rs) | An ordered DJ timeline that contributes to personal history only when explicitly saved. |
| SessionEvent | [session](../../crates/core/src/session.rs) | A recording and its metadata together, or an unknown position. |
| SessionId | [session](../../crates/core/src/session.rs) | Local numeric identifier of a DJ session. |
| SessionStep | [session](../../crates/core/src/session.rs) | One confirmed recording or unknown position, with its time and optional deck. |
| Set | Product | An ordered selection of music, planned or performed. |
| SetDocument | [set](../../crates/core/src/set.rs) | The versioned description of a set and its sources. |
| SetId | [session](../../crates/core/src/session.rs) | Local numeric identifier of a stored set, distinct from its portable UUID. |
| SetOrigin | [set](../../crates/core/src/set.rs) | Whether a set documents your own performance or external history. |
| Source | [set](../../crates/core/src/set.rs) | A referenced location that supplies information about a set. |
| SourceKind | [set](../../crates/core/src/set.rs) | The category of a source document or recording. |
| Subgraph | [graph](../../crates/core/src/graph.rs) | A query result containing a focus track, recordings and directed links. |
| Suggestion | [graph](../../crates/core/src/graph.rs) | A possible next recording backed by observations. Showing it adds no plays or endorsements. |
| Taste | [taste](../../crates/core/src/taste.rs) | Artist blocks, recording ratings and directed preferences used to personalize queries. |
| Track | [track](../../crates/core/src/track.rs) | A particular recording or edit with its credited artists and identifiers. |
| Transition | Product | A DJ’s move between recordings. The technique requires evidence beyond track order. |
| TransitionPreference | [taste](../../crates/core/src/taste.rs) | A DJ's judgment and optional note for one direction between two recordings. |
| TransitionStats | [graph](../../crates/core/src/graph.rs) | Historical evidence for a directed pair before ranking or taste filters. |

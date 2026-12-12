# Architecture overview

[Charter](../../CHARTER.md) · [Features](../README.md)

Proposed responsibilities. No implementation stack has been selected.

```text
DJ or agent ── terminal ──┐
                          ├── shared operations ── local data
Future Mac app ───────────┘          │
                              source adapters
```

An agent can find a tracklist using tools outside Lattice. It should be able to submit the same ordered entries as a local importer. Lattice owns the meaning of those entries once they arrive.

| Decision | Owner |
| --- | --- |
| What did the source report, and in what order? | Set import |
| Which recording does an entry refer to? | Track identity |
| What did the DJ save about this move? | Transitions |
| Which connections follow from the available evidence? | Graph |

Start with one terminal interface that can return human-readable or structured results. Keep matching and graph rules out of the interface. A separate agent protocol or native client should be able to reuse the same operations.

## Questions for the first design

- What identifies a repeated import when a publisher edits the tracklist?
- How can a correction replace a match while retaining the original claim?
- Which local storage options make those changes atomic and easy to inspect?

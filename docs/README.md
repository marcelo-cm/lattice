# Lattice documentation

[Project overview](../README.md) · [Contributing](../CONTRIBUTING.md)

## Product

| Question | Read |
| --- | --- |
| What should a DJ be able to do? | [Vision](product/VISION.md) |
| What gets lost in a set list? | [Problem](product/PROBLEM.md) |
| What do we mean by a transition? | [Glossary](product/GLOSSARY.md) |
| What comes first? | [Roadmap](product/ROADMAP.md) |

## Features

Follow one set through the proposed system.

1. [Set import](features/set-import/README.md) preserves the order, gaps and source of each entry.
2. [Track identity](features/track-identity/README.md) determines which recording an entry refers to.
3. [Transitions](features/transitions/README.md) describe a move between recordings.
4. [Graph](features/graph/README.md) connects the evidence across sets so a DJ can explore possible routes.
5. [Doctor](features/doctor/README.md) checks library integrity and flags possible identity conflicts for review.
6. [Sessions](features/sessions/README.md) log confirmed plays and optionally save them to personal history.

## Engineering

Start with [Serato feasibility and the performance Mac checks](integrations/serato/README.md) for the live MVP.

Read the [recording identity proposal](architecture/data-model.md), its [research](architecture/data-research.md) and the [optional Spotify setup](integrations/spotify/README.md).

The [charter](../CHARTER.md) describes how to judge an implementation. The [enforcement audit](architecture/enforcement.md) identifies where guidance still depends on contributors remembering it. The [architecture overview](architecture/README.md) describes the Rust workspace and SQLite storage. Recognition providers remain open.

Keep feature work in `docs/features/<feature>/`. Add integration research under `docs/integrations/<source>/` and interface contracts under `docs/interfaces/<interface>/` as those efforts begin.

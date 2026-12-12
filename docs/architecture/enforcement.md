# Enforcement audit

The [charter](../../CHARTER.md) explains the principles. This map shows where the repository enforces them and where judgment still matters.

## Before publication

Run `just setup` once per clone. [Git hooks](../../.githooks/) provide local feedback and can be bypassed. [CI](../../.github/workflows/ci.yml) runs after a push.

- **Privacy.** [The scanner](../../tools/privacy.py) reads staged blobs, including files with partially staged edits. It flags audio extensions and selected signatures, SQLite headers, standalone set documents even when renamed, home paths, private key headers and some GitHub and AWS key patterns. Use synthetic examples in Markdown. CI scans the final index. Neither check can recognize every secret, personal anecdote or private link.
- **Commit vocabulary.** The hook and CI use the [same glossary](../commit-glossary.tsv). CI checks every new subject on push.

## Shared verification

[just check](../../justfile) runs the following alongside Rust formatting, Clippy, dependency checks and workspace tests.

| Guarantee | Mechanism | Limit |
| --- | --- | --- |
| Ownership stays explicit | [Policy](../../tools/policy.py) checks declared dependencies, explicit module paths and public core terms. CLI and storage roots participate. A negative example rejects direct CLI use of `EdgeWeight` in startup code. | Roots can dispatch across their modules. Review still needs to catch duplicated business logic. |
| A feature is discoverable | The same policy requires a README linked from the [index](../README.md) for each feature directory and checks local Markdown file links. | External URLs, heading fragments and example quality need review. |
| Replay works for humans and agents | The [replay scenario](../../tools/replay.py) expands the documented set into three synthetic tracks in a temporary database. It compares track order through seek, next and restart in piped JSON and terminal output and checks source keys. | Root help is checked against the roadmap. Other nested commands do not have this scenario coverage. |
| The MIDI helper speaks the expected format | On macOS the [observer test](../../crates/cli/src/session/midi.rs) runs the [Swift demo](../../tools/rev1-midi.swift), decodes events and verifies play and fader state. | Controller timing, device discovery and deck behavior still require hardware. |

## Where judgment belongs

A glossary check can catch an undocumented public core type. It cannot decide whether a new concept deserves to exist. A matching rule can flag similar credits. It cannot prove two remixes are interchangeable. Keep those decisions reviewable and preserve the evidence behind them.

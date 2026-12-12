# Working on Lattice

Work directly on `main`. Do not create branches or pull requests. Follow the [commit rules](CONTRIBUTING.md#commit-format) and check CI after pushing.

Read the [charter](CHARTER.md), [documentation index](docs/README.md) and the affected feature's README. Check the [glossary](docs/product/GLOSSARY.md) before adding a term.

- Distinguish proposals from implemented behavior. The Rust workspace pins its toolchain in `rust-toolchain.toml`.
- Keep a change within the feature that owns the decision. Link to shared rules instead of copying them.
- Start new feature work with the DJ's problem and an example. Add research, solution, design and delivery documents as decisions are made.
- Keep terminal operations usable by a person and an agent. Preserve source references, unknown entries and correction history.
- Follow the [contribution guide](CONTRIBUTING.md) for public examples. Never commit a personal music library or session export.

When handing off, state what changed, what you verified and which choices remain open.

# Contributing to Lattice

Start with the [roadmap](docs/product/ROADMAP.md) and [feature index](docs/README.md). Follow the [CLI quickstart](README.md#try-the-cli) to build from source.

The workspace defines shared lint rules in `Cargo.toml`. [CI](.github/workflows/ci.yml) checks formatting, runs Clippy, builds the workspace, runs tests and checks the CLI help output on macOS.

## Propose a change

1. Describe a situation a DJ encounters and what they need to do.
2. Find the feature that owns the behavior. For a new feature, start with a short README in `docs/features/<feature>/` and link it from the index.
3. Include an example that shows how we could tell whether the change worked. Mark assumptions and open decisions.
4. Open a focused pull request. Explain what changes and what stays the same.

Use synthetic examples. Keep personal listening history, private links, local file paths, audio files and credentials out of public issues and commits.

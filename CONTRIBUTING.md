# Contributing to Lattice

Start with the [roadmap](docs/product/ROADMAP.md) and [feature index](docs/README.md). Follow the [CLI quickstart](README.md#try-the-cli) to build from source.

The workspace defines shared lint rules in `Cargo.toml`. [CI](.github/workflows/ci.yml) checks formatting, runs Clippy, builds the workspace, runs tests and checks the CLI help output on macOS.

## Propose a change

1. Describe a situation a DJ encounters and what they need to do.
2. Find the feature that owns the behavior. For a new feature, start with a short README in `docs/features/<feature>/` and link it from the index.
3. Include an example that shows how we could tell whether the change worked. Mark assumptions and open decisions.
4. Open an issue with the example or a proposed patch. This repository accepts changes directly on `main`. Pull requests and additional repository branches are disabled.

Use synthetic examples. Keep personal listening history, private links, local file paths, audio files and credentials out of public issues and commits.

## Maintainer workflow

Enable immediate commit feedback once per clone with `git config --local core.hooksPath .githooks`. This replaces the active hook path for this clone, so check for existing hooks first.

The hook blocks invalid subjects locally. CI applies the same check to every new commit after a push. A clone without the hook can still push an invalid subject.

1. Start on `main` and run `git pull --ff-only`.
2. Commit one focused change. Push with `git push origin main`.
3. Check [CI](https://github.com/marcelo-cm/lattice/actions/workflows/ci.yml). Fix failures on `main` with a follow-up commit.

## Commit format

Choose a type and optional scope from the [commit glossary](docs/commit-glossary.tsv). Use `type: summary` or `type(scope): summary`. Describe the change with a verb. Add an optional body after a blank line.

```text
feat(cli): import a set from JSON
fix(core): preserve gaps between unidentified tracks
docs: explain the local setup
```

Put `!` before the colon for a breaking change. Use `git revert --edit` to give a revert a matching title.

The hook and CI read the same tab-separated glossary. To introduce a term, add one row with its kind, lowercase name and meaning.

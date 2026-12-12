# Contributing to Lattice

Start with the [roadmap](docs/product/ROADMAP.md) and [feature index](docs/README.md). Follow the [CLI quickstart](README.md#try-the-cli) to build from source.

Install Rust through rustup with a stable toolchain. On macOS, run `brew install just uv`, then `just setup` once per clone. Setup installs missing Cargo tools and enables the commit hook. The CLI itself still builds with Cargo alone.

| Command | Purpose |
| --- | --- |
| `just check` | Run the same policy, lint, dependency, test, build and help checks as [CI](.github/workflows/ci.yml). |
| `just fix` | Refresh the glossary and format Rust. |
| `just deps` | Find unused dependencies and check RustSec advisories and package sources. |
| `just test` | Run workspace tests. |
| `just policy` | Check indexed files for private data, Cargo boundaries, Rust imports, public terms, generated docs, local links, feature registration and commit examples. |

Update [policy.toml](tools/policy.toml) when introducing a direct dependency, core module or public domain type. Use explicit `crate::module::Item` paths. Define each public type in its leading Rust doc comment. Product concepts without a Rust type live in the policy file. Run `just glossary` after a change and commit the generated Markdown. Keep the shipped command table in the roadmap aligned with CLI help. Lint exceptions require an explanation using `reason`.

## Propose a change

1. Describe a situation a DJ encounters and what they need to do.
2. Find the feature that owns the behavior. For a new feature, start with a short README in `docs/features/<feature>/` and link it from the index.
3. Include an example that shows how we could tell whether the change worked. Mark assumptions and open decisions.
4. Open an issue with the example or a proposed patch. This repository accepts changes directly on `main`. Pull requests and additional repository branches are disabled.

Use synthetic examples. Keep personal listening history, private links, local file paths, audio files and credentials out of public issues and commits.

## Maintainer workflow

Enable immediate commit feedback once per clone with `git config --local core.hooksPath .githooks`. This replaces the active hook path for this clone, so check for existing hooks first.

The pre-commit hook screens staged files for audio, SQLite databases, raw set documents, home paths and common credential patterns. Use synthetic examples in Markdown. Review staged data yourself for private context and secrets the detector may miss. The commit-msg hook checks subjects.

CI checks the final snapshot for privacy and each new commit subject after publication. Enable both hooks locally. See the [enforcement audit](docs/architecture/enforcement.md) for coverage and limits.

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

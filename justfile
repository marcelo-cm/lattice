default:
    @just --list

# Install missing developer tools and activate this clone's commit hook.
setup:
    #!/bin/sh
    set -eu
    rustup show active-toolchain
    command -v uv >/dev/null || { echo 'Install uv first (brew install uv)' >&2; exit 1; }
    for tool in cargo-deny cargo-machete; do
        command -v "$tool" >/dev/null || cargo +stable install --locked "$tool"
    done
    hooks=$(git config --get core.hooksPath || true)
    case "$hooks" in
        ""|.githooks) git config --local core.hooksPath .githooks ;;
        *) echo "Existing hooks at $hooks. Chain both hooks in .githooks." >&2; exit 1 ;;
    esac

# Run the same checks as CI.
check: policy lint deps test
    cargo build --workspace --locked
    uv run tools/policy.py --commands
    uv run --no-project tools/replay.py

policy:
    uv run --no-project tools/privacy.py
    uv run tools/policy.py
    sh tools/commit-examples.sh

lint:
    cargo fmt --all -- --check
    cargo clippy --workspace --all-targets --locked -- -D warnings

deps:
    cargo machete
    cargo deny check advisories sources

test:
    cargo test --workspace --locked

glossary:
    uv run tools/policy.py --write

fix: glossary
    cargo fmt --all

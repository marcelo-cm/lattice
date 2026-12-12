# Lattice

A local-first DJ tool for exploring how tracks connect across sets.

> What have other DJs played after this remix that I haven't tried yet?

Lattice starts with the transitions you remember, the sets you've played, and the mixes you want to learn from. The goal is to ask that question from a terminal or through an AI agent and get back a short list of tracks, each with a reason and a way to hear the original moment.

**Status — local track graph.** The CLI validates and saves [set documents](docs/features/set-import/README.md) in SQLite. Search selected tracks and [explore what came before or after them](docs/features/graph/README.md).

## Try the CLI

Install [rustup](https://rustup.rs/), then run this from the repository root. The repository pins the Rust toolchain.

```sh
cargo run --locked --bin lattice -- sets schema
cargo run --locked --bin lattice -- sets validate set.json
cargo run --locked --bin lattice -- sets import set.json
cargo run --locked --bin lattice -- sets list
cargo run --locked --bin lattice -- doctor
cargo run --locked --bin lattice -- sets inspect 1
cargo run --locked --bin lattice -- tracks search
cargo run --locked --bin lattice -- graph "Track A" --depth 2
cargo run --locked --bin lattice -- next "Track A"
cargo run --locked --bin lattice -- sets export 1 --output transfer.json
```

To [move a set between Macs](docs/features/set-import/README.md#move-a-set-to-another-mac), copy the exported file and import it on the other machine. Use the portable UUID to refer to the same set on both Macs.

## How it works in a set

Imagine you find a recording where a DJ follows the A. G. Cook remix of *Von dutch* with *Rush*. You give your agent the link. It finds a timestamped tracklist and adds the sequence to your graph.

```text
                                ┌── Rush          Listed in another set · 15:10
Von dutch (A. G. Cook remix) ───┤
                                └── Vroom Vroom   Played in two of your sets
```

You listen back, try *Rush* yourself and save a note — “Wait eight bars before swapping the bass.” Next time, you can find your note and the recording that inspired it. The graph keeps those sources separate.

## Where to start

- **DJs** — Read the [vision](docs/product/VISION.md) and [first workflow](docs/features/set-import/README.md).
- **Developers** — Explore the [documentation](docs/README.md) and [contribution guide](CONTRIBUTING.md).
- **Coding agents** — Start with [AGENTS.md](AGENTS.md).

We're starting with a headless tool. A native Mac companion for use alongside Serato comes later. See the [roadmap](docs/product/ROADMAP.md).

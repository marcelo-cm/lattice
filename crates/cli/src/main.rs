mod config;
mod doctor;
mod entries;
mod graph;
mod identity;
mod next;
mod serato;
mod session;
mod taste;
mod track;

use std::{env, fs, io::Write, path::PathBuf, process::ExitCode};

use anyhow::{Context, Result, ensure};
use clap::{Parser, Subcommand};
use lattice_core::graph::Direction;
use lattice_core::set::SetDocument;
use lattice_storage::{Import, Library};
use serde_json::json;

/// Explore how tracks connect across DJ sets.
#[derive(Parser)]
#[command(name = "lattice", version)]
enum Cli {
    /// Sync read-only Serato metadata and choose recordings for recommendations.
    #[command(subcommand)]
    Serato(serato::Command),
    /// Replay a set or log a manual DJ session.
    Session(session::Args),
    /// Inspect, resolve and undo individual set entries.
    #[command(subcommand)]
    Entries(entries::Command),
    /// Review and undo local performer aliases and recording decisions.
    #[command(subcommand)]
    Identity(identity::Command),
    /// Audit the full library without modifying it.
    Doctor(doctor::Query),
    /// Show a track and nearby connections in both directions.
    Graph(graph::Query),
    /// Find a shortest path following observed transitions in playback order.
    Path(graph::PathQuery),
    /// Suggest tracks observed immediately after this recording.
    Next(next::Query),
    /// Manage local artist blocks and recording preferences.
    #[command(subcommand)]
    Taste(taste::Command),
    /// Work with DJ set documents.
    #[command(subcommand)]
    Sets(Sets),
    /// Find selected recordings in saved sets.
    #[command(subcommand)]
    Tracks(Tracks),
    /// Explore observed moves and manage directional preferences.
    #[command(subcommand)]
    Transitions(Transitions),
}

#[derive(Subcommand)]
enum Tracks {
    /// Search titles, artists and versions. Omit the query to list all tracks.
    Search {
        #[arg(default_value = "")]
        query: String,
    },
}

#[derive(Subcommand)]
enum Transitions {
    /// What followed this track?
    From { track_id: String },
    /// What preceded this track?
    To { track_id: String },
    /// Prioritize an observed move.
    Like { from: String, to: String },
    /// Hide this direction from personal results.
    Dislike { from: String, to: String },
    /// Save a reminder without changing the rating.
    Note {
        from: String,
        to: String,
        text: String,
    },
    /// Remove both rating and note for this direction.
    Clear { from: String, to: String },
    /// Explain this move's personal score.
    Check { from: String, to: String },
}

impl Transitions {
    fn preference(&self, library: &Library) -> Result<String> {
        use lattice_core::taste::Rating;

        let (start, end) = match self {
            Self::Like { from, to }
            | Self::Dislike { from, to }
            | Self::Note { from, to, .. }
            | Self::Clear { from, to }
            | Self::Check { from, to } => (from, to),
            Self::From { .. } | Self::To { .. } => anyhow::bail!("expected a pair"),
        };
        let graph = library.graph()?;
        let from = track::resolve(&graph, start, "transitions")?;
        let to = track::resolve(&graph, end, "transitions")?;
        let edge = graph
            .transitions(&from.id, Direction::From)
            .context("missing starting track")?
            .into_iter()
            .find(|edge| edge.to.id == to.id)
            .context("no observation in this direction")?;
        let pair = (&from.id, &to.id);
        match self {
            Self::Like { .. } => library.rate_move(pair.0, pair.1, Rating::Like)?,
            Self::Dislike { .. } => library.rate_move(pair.0, pair.1, Rating::Dislike)?,
            Self::Note { text, .. } => library.note_move(pair.0, pair.1, text)?,
            Self::Clear { .. } => library.clear_move(pair.0, pair.1)?,
            Self::Check { .. } | Self::From { .. } | Self::To { .. } => {}
        }
        let taste = config::Config::load()?.personal_taste(library)?;
        let eligible = from.id != to.id
            && taste.allows(from)
            && taste.allows(to)
            && taste.allows_move(pair.0, pair.1);
        Ok(serde_json::to_string_pretty(&json!({
            "from": from, "to": to, "count": edge.count,
            "stats": edge.stats,
            "preference": taste.preference(pair.0, pair.1),
            "eligible": eligible,
            "weight": eligible.then(|| edge.weight(&taste)),
        }))?)
    }
}

#[derive(Subcommand)]
enum Sets {
    /// Print the JSON Schema for a set.
    Schema,
    /// Check a set without importing it.
    Validate { file: PathBuf },
    /// Save a validated set to the local library.
    Import { file: PathBuf },
    /// List saved sets as JSON.
    List,
    /// Print a saved set by local ID or portable UUID.
    Inspect { id: String },
    /// Write an importable set to a new file by local ID or portable UUID.
    Export {
        id: String,
        #[arg(long)]
        output: PathBuf,
    },
}

fn app_dir() -> Result<PathBuf> {
    let home = env::home_dir().context("cannot locate home directory")?;
    Ok(home.join("Library/Application Support/Lattice"))
}

fn library_path() -> Result<PathBuf> {
    if let Some(path) = env::var_os("LATTICE_DB") {
        ensure!(!path.is_empty(), "LATTICE_DB requires a file path");
        Ok(PathBuf::from(path))
    } else {
        Ok(app_dir()?.join("library.sqlite3"))
    }
}

fn library() -> Result<Library> {
    let path = library_path()?;
    if env::var_os("LATTICE_DB").is_none() {
        let dir = app_dir()?;
        fs::create_dir_all(&dir).with_context(|| format!("cannot create {}", dir.display()))?;
    }
    Library::open(&path).with_context(|| format!("cannot open {}", path.display()))
}

fn run(command: Cli) -> Result<(String, ExitCode)> {
    let output = match command {
        Cli::Serato(command) => command.run(library),
        Cli::Session(command) if command.uses_snapshot() => {
            let path = library_path()?;
            command.run(&mut Library::snapshot(&path)?, &path)
        }
        Cli::Session(command) => command.run(&mut library()?, &library_path()?),
        Cli::Entries(command) => command.run(&library_path()?),
        Cli::Identity(command) => command.run(&library_path()?),
        Cli::Doctor(query) => return query.run(&library_path()?),
        Cli::Graph(query) => query.render(&library()?),
        Cli::Path(query) => query.render(&library()?),
        Cli::Next(query) => query.render(&library()?),
        Cli::Taste(command) => command.run(&library()?, config::Config::load()?.favorite_djs),
        Cli::Sets(sets) => run_sets(sets),
        Cli::Tracks(Tracks::Search { query }) => {
            let graph = library()?.graph()?;
            Ok(serde_json::to_string_pretty(&graph.search(&query))?)
        }
        Cli::Transitions(command) => {
            let (id, direction) = match command {
                Transitions::From { track_id } => (track_id, Direction::From),
                Transitions::To { track_id } => (track_id, Direction::To),
                other => return Ok((other.preference(&library()?)?, ExitCode::SUCCESS)),
            };
            let graph = library()?.graph()?;
            let edges = graph
                .transitions(&id, direction)
                .with_context(|| format!("unknown track {id}. Run lattice tracks search"))?;
            Ok(serde_json::to_string_pretty(&edges)?)
        }
    }?;
    Ok((output, ExitCode::SUCCESS))
}

fn run_sets(command: Sets) -> Result<String> {
    match command {
        Sets::Schema => Ok(SetDocument::schema()?),
        Sets::Validate { file } => {
            let input = fs::read_to_string(&file).with_context(|| file.display().to_string())?;
            let set = SetDocument::parse(&input)
                .map_err(anyhow::Error::msg)
                .with_context(|| file.display().to_string())?;
            Ok(format!(
                "Valid set: {} ({} entries)",
                set.title,
                set.entries.len()
            ))
        }
        Sets::Import { file } => {
            let input = fs::read_to_string(&file).with_context(|| file.display().to_string())?;
            let (id, portable_id, status) = match library()?.import(&input)? {
                Import::Added(id, uuid) => (id, uuid, "imported"),
                Import::Existing(id, uuid) => (id, uuid, "unchanged"),
            };
            Ok(json!({ "id": id, "portable_id": portable_id, "status": status }).to_string())
        }
        Sets::List => {
            let sets: Vec<_> = library()?
                .list()?
                .into_iter()
                .map(|set| {
                    json!({
                        "id": set.id,
                        "portable_id": set.portable_id,
                        "title": set.title,
                        "entry_count": set.entries,
                        "source_url": set.source_url,
                    })
                })
                .collect();
            Ok(serde_json::to_string_pretty(&sets)?)
        }
        Sets::Inspect { id } => library()?.inspect(&id),
        Sets::Export { id, output } => {
            let document = library()?.inspect(&id)?;
            let mut file = fs::File::create_new(&output)
                .with_context(|| format!("cannot create {}", output.display()))?;
            file.write_all(document.as_bytes())?;
            file.sync_all()?;
            Ok(json!({ "output": output }).to_string())
        }
    }
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok((output, status)) => {
            if !output.is_empty() {
                println!("{output}");
            }
            status
        }
        Err(error) => {
            eprintln!("{error:#}");
            ExitCode::FAILURE
        }
    }
}

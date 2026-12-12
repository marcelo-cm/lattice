use std::{env, fs, path::PathBuf, process::ExitCode};

use anyhow::{Context, Result, ensure};
use clap::{Parser, Subcommand};
use lattice_core::set::SetDocument;
use lattice_storage::{Import, Library};
use serde_json::json;

/// Explore how tracks connect across DJ sets.
#[derive(Parser)]
#[command(name = "lattice", version)]
enum Cli {
    /// Work with DJ set documents.
    #[command(subcommand)]
    Sets(Sets),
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
    /// Print the original JSON for a saved set.
    Inspect { id: i64 },
}

fn library() -> Result<Library> {
    let path = if let Some(path) = env::var_os("LATTICE_DB") {
        ensure!(!path.is_empty(), "LATTICE_DB requires a file path");
        PathBuf::from(path)
    } else {
        let home = env::home_dir().context("set LATTICE_DB to a database path")?;
        let dir = home.join("Library/Application Support/Lattice");
        fs::create_dir_all(&dir).with_context(|| format!("cannot create {}", dir.display()))?;
        dir.join("library.sqlite3")
    };
    Library::open(&path).with_context(|| format!("cannot open {}", path.display()))
}

fn run(command: Sets) -> Result<String> {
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
            let (id, status) = match library()?.import(&input)? {
                Import::Added(id) => (id, "imported"),
                Import::Existing(id) => (id, "unchanged"),
            };
            Ok(json!({ "id": id, "status": status }).to_string())
        }
        Sets::List => {
            let sets: Vec<_> = library()?
                .list()?
                .into_iter()
                .map(|set| {
                    json!({
                        "id": set.id,
                        "title": set.title,
                        "entry_count": set.entries,
                        "source_url": set.source_url,
                    })
                })
                .collect();
            Ok(serde_json::to_string_pretty(&sets)?)
        }
        Sets::Inspect { id } => library()?.inspect(id),
    }
}

fn main() -> ExitCode {
    let Cli::Sets(command) = Cli::parse();
    match run(command) {
        Ok(output) => {
            println!("{output}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error:#}");
            ExitCode::FAILURE
        }
    }
}

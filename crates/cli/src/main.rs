use std::{fs, path::PathBuf, process::ExitCode};

use clap::{Parser, Subcommand};
use lattice_core::set::SetDocument;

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
}

fn main() -> ExitCode {
    let Cli::Sets(command) = Cli::parse();
    let result = match command {
        Sets::Schema => SetDocument::schema().map_err(|e| e.to_string()),
        Sets::Validate { file } => fs::read_to_string(&file)
            .map_err(|e| e.to_string())
            .and_then(|input| SetDocument::parse(&input))
            .map(|set| format!("Valid set: {} ({} entries)", set.title, set.entries.len()))
            .map_err(|e| format!("{}: {e}", file.display())),
    };
    match result {
        Ok(output) => {
            println!("{output}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

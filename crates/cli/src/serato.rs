use std::{env, path::PathBuf};

use anyhow::{Context, Result};
use clap::Subcommand;
use lattice_storage::Library;

#[derive(Subcommand)]
pub enum Command {
    /// Replace cached metadata from the local master database or a snapshot.
    Sync { path: Option<PathBuf> },
    /// Show coverage and the last successful sync time.
    Status,
    /// Find synced asset IDs by title or artist.
    Search { query: String },
    /// List static crates by ID and size.
    Crates,
    /// Admit one asset without claiming a performance.
    Add { id: i64 },
    /// Admit a selected static crate without inferring sequence evidence.
    ImportCrate { id: i64 },
}

impl Command {
    pub fn run(self, library: &mut Library) -> Result<String> {
        let value = match self {
            Self::Sync { path } => {
                let path = match path {
                    Some(path) => path,
                    None => env::home_dir()
                        .context("cannot locate home directory")?
                        .join("Library/Application Support/Serato/Library/master.sqlite"),
                };
                library.sync_serato(&path)?
            }
            Self::Status => library.serato_status()?,
            Self::Search { query } => library.serato_search(&query)?,
            Self::Crates => library.serato_crates()?,
            Self::Add { id } => library.add_asset(id)?,
            Self::ImportCrate { id } => library.import_crate(id)?,
        };
        Ok(serde_json::to_string_pretty(&value)?)
    }
}

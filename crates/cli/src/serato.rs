pub(crate) mod review;

use std::{env, path::PathBuf};

use anyhow::{Context, Result};
use clap::Subcommand;
use lattice_storage::Library;

#[derive(Subcommand)]
pub enum Command {
    /// List Serato sessions or preview a completed session without saving.
    History { id: Option<i64> },
    /// Print a practice set between two played entry IDs without saving it.
    Practice { session: i64, first: i64, last: i64 },
    /// Review a practice JSON file and keep selected transitions.
    Review { file: PathBuf },
    /// Import one completed performance as personal history.
    ImportHistory { id: i64 },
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

pub(crate) fn master_path() -> Result<PathBuf> {
    if let Some(path) = env::var_os("LATTICE_SERATO_DB") {
        anyhow::ensure!(!path.is_empty(), "LATTICE_SERATO_DB requires a file path");
        return Ok(PathBuf::from(path));
    }
    Ok(env::home_dir()
        .context("cannot locate home directory")?
        .join("Library/Application Support/Serato/Library/master.sqlite"))
}

impl Command {
    pub fn run(self, open: impl FnOnce() -> Result<Library>) -> Result<String> {
        let value = match self {
            Self::Review { file } => return review::run(&mut open()?, &file),
            Self::Sync { path } => {
                let path = match path {
                    Some(path) => path,
                    None => master_path()?,
                };
                open()?.sync_serato(&path)?
            }
            Self::History { id } => Library::serato_history(&master_path()?, id)?,
            Self::Practice {
                session,
                first,
                last,
            } => Library::serato_practice(&master_path()?, session, first, last)?,
            Self::ImportHistory { id } => {
                use lattice_storage::Import;
                let (status, set, uuid) = match open()?.import_history(&master_path()?, id)? {
                    Import::Added(set, uuid) => ("imported", set, uuid),
                    Import::Existing(set, uuid) => ("unchanged", set, uuid),
                };
                serde_json::json!({"status":status,"id":set,"portable_id":uuid})
            }
            Self::Status => open()?.serato_status()?,
            Self::Search { query } => open()?.serato_search(&query)?,
            Self::Crates => open()?.serato_crates()?,
            Self::Add { id } => open()?.add_asset(id)?,
            Self::ImportCrate { id } => open()?.import_crate(id)?,
        };
        Ok(serde_json::to_string_pretty(&value)?)
    }
}

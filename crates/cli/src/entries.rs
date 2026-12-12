use std::path::Path;

use anyhow::Result;
use clap::Subcommand;
use lattice_storage::Library;

#[derive(Subcommand)]
pub enum Command {
    /// List entries with candidate counts and selected neighbors.
    List {
        #[arg(long)]
        unresolved: bool,
    },
    /// Show local choices, source evidence, neighbors and decision history.
    Inspect { set: i64, entry: String },
    /// Fill a gap with an existing candidate key from this entry.
    Resolve {
        set: i64,
        entry: String,
        candidate: String,
        #[arg(long)]
        reason: String,
    },
    /// Reopen a gap by entry decision ID.
    Undo { id: i64 },
}

impl Command {
    pub fn run(self, path: &Path) -> Result<String> {
        let result = match self {
            Self::List { unresolved } => Library::snapshot(path)?.entries(unresolved)?,
            Self::Inspect { set, entry } => Library::snapshot(path)?.inspect_entry(set, &entry)?,
            Self::Resolve {
                set,
                entry,
                candidate,
                reason,
            } => Library::open(path)?.resolve_entry(set, &entry, &candidate, &reason)?,
            Self::Undo { id } => Library::open(path)?.undo_entry(id)?,
        };
        Ok(serde_json::to_string_pretty(&result)?)
    }
}

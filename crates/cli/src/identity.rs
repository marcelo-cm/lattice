use std::path::Path;

use anyhow::Result;
use clap::Subcommand;
use lattice_storage::Library;
use serde_json::json;

mod enrichment;

#[derive(Subcommand)]
pub enum Command {
    /// Rank possible duplicate recordings locally without changing the library.
    Candidates,
    /// Look up local pairs on MusicBrainz without changing the library.
    Enrich {
        /// Include Spotify catalog references using macOS Keychain.
        #[arg(long)]
        spotify: bool,
    },
    /// Normalize a set performer spelling in derived results.
    Alias {
        source: String,
        keep: String,
        #[arg(long)]
        reason: String,
    },
    /// Mark two recording UUIDs as distinct.
    Reject {
        first: String,
        second: String,
        #[arg(long)]
        reason: String,
    },
    /// Inspect the full graph impact without changing the library.
    Preview { source: String, keep: String },
    /// Redirect the first recording UUID to the second.
    Merge {
        source: String,
        keep: String,
        #[arg(long)]
        reason: String,
    },
    /// List active and undone decisions.
    History,
    /// Retire a decision by its numeric ID.
    Undo {
        id: i64,
        #[arg(long, default_value = "Undone by operator")]
        reason: String,
    },
}

impl Command {
    pub fn run(self, path: &Path) -> Result<String> {
        let mut library = match self {
            Self::Candidates | Self::Enrich { .. } | Self::Preview { .. } | Self::History => {
                Library::snapshot(path)?
            }
            _ => Library::open(path)?,
        };
        let result = match self {
            Self::Candidates => library.identity_candidates()?,
            Self::Enrich { spotify } => {
                enrichment::report(library.identity_candidates()?, spotify)?
            }
            Self::Alias {
                source,
                keep,
                reason,
            } => json!({"decision_id":library.alias(&source,&keep,&reason)?}),
            Self::Reject {
                first,
                second,
                reason,
            } => json!({"decision_id":library.reject(&first,&second,&reason)?}),
            Self::Preview { source, keep } => library.preview_merge(&source, &keep)?,
            Self::Merge {
                source,
                keep,
                reason,
            } => library.merge(&source, &keep, &reason)?,
            Self::History => json!(library.identity_history()?),
            Self::Undo { id, reason } => {
                library.undo_identity(id, &reason)?;
                json!({"undone":id})
            }
        };
        Ok(serde_json::to_string_pretty(&result)?)
    }
}

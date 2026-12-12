use anyhow::Result;
use clap::Subcommand;
use lattice_core::taste::Rating;
use lattice_storage::Library;
use serde_json::json;

use crate::track::resolve;

#[derive(Subcommand)]
pub enum Command {
    /// Show artist blocks, recording ratings and transition preferences.
    List,
    /// Block an exact artist credit, including future imports.
    BlockArtist { artist: String },
    /// Remove an artist block.
    UnblockArtist { artist: String },
    /// Mark a recording as liked by title or ID.
    Like { track: String },
    /// Exclude a recording from personal views.
    Dislike { track: String },
    /// Remove a recording rating.
    Clear { track: String },
    /// Explain whether a recording passes your preferences.
    Check { track: String },
}

impl Command {
    pub fn run(self, library: &Library, favorite_djs: Vec<String>) -> Result<String> {
        match self {
            Self::List => {}
            Self::BlockArtist { artist } => library.set_artist_block(&artist, true)?,
            Self::UnblockArtist { artist } => library.set_artist_block(&artist, false)?,
            Self::Like { track } => rate(library, &track, Some(Rating::Like))?,
            Self::Dislike { track } => rate(library, &track, Some(Rating::Dislike))?,
            Self::Clear { track } => rate(library, &track, None)?,
            Self::Check { track } => {
                let graph = library.graph()?;
                let node = resolve(&graph, &track, "taste check")?;
                let taste = library.taste()?;
                let result = json!({
                    "track": node,
                    "allowed": taste.allows(node),
                    "blocked_artists": taste.blocked_credits(node),
                    "rating": taste.ratings.get(&node.id)
                });
                return Ok(serde_json::to_string_pretty(&result)?);
            }
        }
        let mut taste = library.taste()?;
        taste.favorite_djs = favorite_djs;
        Ok(serde_json::to_string_pretty(&taste)?)
    }
}

fn rate(library: &Library, track: &str, rating: Option<Rating>) -> Result<()> {
    let graph = library.graph()?;
    let node = resolve(&graph, track, "taste")?;
    library.rate(&node.id, rating)
}

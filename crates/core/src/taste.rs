//! Personal preferences are independent of observations.
use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::track::{Node, normalize};

/// A personal like or dislike for a recording.
#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Rating {
    /// Favor this recording in suggestions.
    Like,
    /// Exclude this recording from personal results.
    Dislike,
}

/// Artist blocks and recording ratings used to personalize queries.
#[derive(Default, Serialize)]
pub struct Taste {
    /// Normalized artist credits excluded from personal results.
    pub blocked_artists: BTreeSet<String>,
    /// Preferences keyed by recording UUID.
    pub ratings: BTreeMap<String, Rating>,
}

/// Normalize case and repeated whitespace in an artist credit.
pub fn artist_key(name: &str) -> String {
    normalize(name)
}

impl Taste {
    /// Return the original primary and featured credits that trigger blocks.
    pub fn blocked_credits<'a>(&self, node: &'a Node) -> Vec<&'a str> {
        node.track
            .artists
            .iter()
            .chain(&node.track.featured_artists)
            .filter(|name| self.blocked_artists.contains(&artist_key(name)))
            .map(String::as_str)
            .collect()
    }

    /// Check recording dislikes and all artist blocks.
    pub fn allows(&self, node: &Node) -> bool {
        !matches!(self.ratings.get(&node.id), Some(Rating::Dislike))
            && self.blocked_credits(node).is_empty()
    }
}

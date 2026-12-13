//! Personal preferences are independent of observations.
use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::track::{Node, normalize};

/// A personal like or dislike for a recording or a directed move.
#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Rating {
    /// Favor this choice in suggestions.
    Like,
    /// Exclude this choice from personal results.
    Dislike,
}

/// A DJ's judgment and optional note for one direction between two recordings.
#[derive(Default, Serialize)]
pub struct TransitionPreference {
    /// A note alone does not imply a rating.
    pub rating: Option<Rating>,
    /// Practice reminder for this move.
    pub note: Option<String>,
}

/// Ranking points for an observed pair. These are not probabilities.
#[derive(Serialize)]
pub struct EdgeWeight {
    /// Observations contribute up to five points.
    pub evidence: usize,
    /// One bonus when a favorite DJ performed the move.
    pub favorite_dj_bonus: usize,
    /// Bonus for liking the destination recording.
    pub track_bonus: usize,
    /// Bonus for liking this particular direction.
    pub transition_bonus: usize,
    /// Sum of all contributions.
    pub total: usize,
}

/// Artist blocks, recording ratings and directed preferences used to personalize queries.
#[derive(Default, Serialize)]
pub struct Taste {
    /// Set performer names from personal configuration.
    pub favorite_djs: Vec<String>,
    /// Normalized artist credits excluded from personal results.
    pub blocked_artists: BTreeSet<String>,
    /// Preferences keyed by recording UUID.
    pub ratings: BTreeMap<String, Rating>,
    /// Source recording UUID, then destination recording UUID.
    pub transitions: BTreeMap<String, BTreeMap<String, TransitionPreference>>,
}

/// Normalize case and repeated whitespace in an artist credit.
pub fn artist_key(name: &str) -> String {
    normalize(name)
}

impl Taste {
    /// Return feedback on exactly this direction.
    pub fn preference(&self, from: &str, to: &str) -> Option<&TransitionPreference> {
        self.transitions.get(from)?.get(to)
    }

    /// A disliked move excludes only this edge.
    pub fn allows_move(&self, from: &str, to: &str) -> bool {
        let rating = self.preference(from, to).and_then(|p| p.rating);
        !matches!(rating, Some(Rating::Dislike))
    }

    /// Match a credited set performer against the configured favorite DJs.
    pub fn favors_performer(&self, credit: &str) -> bool {
        let credit = artist_key(credit);
        self.favorite_djs.iter().any(|name| {
            let name = artist_key(name);
            !name.is_empty()
                && (name == credit
                    || credit
                        .strip_prefix('@')
                        .is_some_and(|handle| handle == name.replace(' ', "")))
        })
    }

    pub(crate) fn weight(&self, from: &str, to: &str, count: usize, favorite: bool) -> EdgeWeight {
        let evidence = count.min(5);
        let favorite_dj_bonus = usize::from(favorite) * 8;
        let rating = self.preference(from, to).and_then(|p| p.rating);
        let track_bonus = usize::from(matches!(self.ratings.get(to), Some(Rating::Like))) * 5;
        let transition_bonus = usize::from(matches!(rating, Some(Rating::Like))) * 10;
        EdgeWeight {
            evidence,
            favorite_dj_bonus,
            track_bonus,
            transition_bonus,
            total: evidence + favorite_dj_bonus + track_bonus + transition_bonus,
        }
    }

    /// Return the original primary and featured credits that trigger blocks.
    pub fn blocked_credits<'a>(&self, node: &'a Node) -> Vec<&'a str> {
        node.track
            .artists
            .iter()
            .chain(&node.track.featured_artists)
            .chain(&node.merged_credits)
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

//! Personal preferences are independent of observations.
use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::graph::{Node, normalize};

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Rating {
    Like,
    Dislike,
}

#[derive(Default, Serialize)]
pub struct Taste {
    pub blocked_artists: BTreeSet<String>,
    pub ratings: BTreeMap<String, Rating>,
}

pub fn artist_key(name: &str) -> String {
    normalize(name)
}

impl Taste {
    pub fn blocked_credits<'a>(&self, node: &'a Node) -> Vec<&'a str> {
        node.track
            .artists
            .iter()
            .chain(&node.track.featured_artists)
            .filter(|name| self.blocked_artists.contains(&artist_key(name)))
            .map(String::as_str)
            .collect()
    }

    pub fn allows(&self, node: &Node) -> bool {
        !matches!(self.ratings.get(&node.id), Some(Rating::Dislike))
            && self.blocked_credits(node).is_empty()
    }
}

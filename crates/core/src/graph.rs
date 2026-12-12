//! Directed sequences derived from the selected entries in imported sets.

use std::collections::BTreeMap;

use serde::Serialize;
use uuid::Uuid;

use crate::set::{Selection, SetDocument, Track, portable_set_id};

#[derive(Default)]
pub struct Graph {
    tracks: BTreeMap<String, Node>,
    edges: BTreeMap<(String, String), Vec<Observation>>,
}

#[derive(Serialize)]
pub struct Node {
    pub id: String,
    #[serde(flatten)]
    pub track: Track,
    pub occurrences: usize,
}

#[derive(Clone, Serialize)]
pub struct Position {
    pub entry_key: String,
    pub marker_ms: Option<u64>,
}

#[derive(Serialize)]
pub struct Observation {
    pub set_id: String,
    pub set_title: String,
    pub source_url: String,
    pub from: Position,
    pub to: Position,
}

#[derive(Serialize)]
pub struct Transition<'a> {
    pub from: &'a Node,
    pub to: &'a Node,
    pub count: usize,
    pub observations: &'a [Observation],
}

pub enum Direction {
    From,
    To,
}

fn normalize(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn track_id(track: &Track, set_id: &str, entry_key: &str) -> serde_json::Result<String> {
    let artists: Vec<_> = track.artists.iter().map(|a| normalize(a)).collect();
    let featured: Vec<_> = track
        .featured_artists
        .iter()
        .map(|a| normalize(a))
        .collect();
    let title = normalize(&track.title);
    // A bare title cannot establish that two sets used the same recording.
    let incomplete = title.is_empty() || artists.iter().all(String::is_empty);
    let identity = serde_json::to_vec(&(
        "lattice:track:v1",
        title,
        artists,
        featured,
        track.version.as_deref().map(normalize),
        &track.external_ids,
        incomplete.then_some((set_id, entry_key)),
    ))?;
    Ok(Uuid::new_v5(&Uuid::NAMESPACE_URL, &identity).to_string())
}

impl Graph {
    pub fn add_set(&mut self, set: SetDocument) -> Result<(), String> {
        let source = set
            .sources
            .get(&set.primary_source)
            .ok_or("missing primary source")?;
        let set_id = portable_set_id(&source.url);
        let mut previous: Option<(String, Position)> = None;
        for mut entry in set.entries {
            let Selection::Candidate(key) = entry.selected else {
                previous = None;
                continue;
            };
            let Some(track) = entry.candidates.remove(&key) else {
                previous = None;
                continue;
            };
            let id = track_id(&track, &set_id, &entry.key).map_err(|e| e.to_string())?;
            let node = self.tracks.entry(id.clone()).or_insert_with(|| Node {
                id: id.clone(),
                track,
                occurrences: 0,
            });
            node.occurrences += 1;
            let position = Position {
                entry_key: entry.key,
                marker_ms: entry.marker_ms,
            };
            if let Some((from_id, from)) = previous {
                let observations = self.edges.entry((from_id, id.clone())).or_default();
                observations.push(Observation {
                    set_id: set_id.clone(),
                    set_title: set.title.clone(),
                    source_url: source.url.clone(),
                    from,
                    to: position.clone(),
                });
            }
            previous = Some((id, position));
        }
        Ok(())
    }

    pub fn search(&self, query: &str) -> Vec<&Node> {
        let query = normalize(query);
        self.tracks
            .values()
            .filter(|node| {
                let track = &node.track;
                track
                    .artists
                    .iter()
                    .chain(&track.featured_artists)
                    .chain(&track.version)
                    .chain([&track.title])
                    .any(|value| normalize(value).contains(&query))
            })
            .collect()
    }

    pub fn transitions(&self, id: &str, direction: Direction) -> Option<Vec<Transition<'_>>> {
        self.tracks.get(id)?;
        let mut results = Vec::new();
        for ((from, to), observations) in &self.edges {
            let endpoint = match direction {
                Direction::From => from,
                Direction::To => to,
            };
            if endpoint == id {
                results.push(Transition {
                    from: &self.tracks[from],
                    to: &self.tracks[to],
                    count: observations.len(),
                    observations,
                });
            }
        }
        results.sort_by_key(|edge| std::cmp::Reverse(edge.count));
        Some(results)
    }
}

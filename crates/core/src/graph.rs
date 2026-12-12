//! Directed sequences derived from the selected entries in imported sets.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::Serialize;
use uuid::Uuid;

use crate::set::{Selection, SetDocument, Track, portable_set_id};
use crate::taste::{Rating, Taste};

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

#[derive(Serialize)]
pub struct Suggestion<'a> {
    pub track: &'a Node,
    pub liked: bool,
    pub count: usize,
    pub observations: &'a [Observation],
}

#[derive(Serialize)]
pub struct Subgraph<'a> {
    pub center: &'a str,
    pub nodes: Vec<&'a Node>,
    pub edges: Vec<Link<'a>>,
}

#[derive(Serialize)]
pub struct Link<'a> {
    pub from: &'a str,
    pub to: &'a str,
    pub observations: &'a [Observation],
}

pub(crate) fn normalize(text: &str) -> String {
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
    /// Remove excluded recordings and incident edges without joining their neighbors.
    pub fn apply_taste(&mut self, taste: &Taste) {
        self.tracks.retain(|_, node| taste.allows(node));
        let tracks = &self.tracks;
        self.edges
            .retain(|(a, b), _| tracks.contains_key(a) && tracks.contains_key(b));
    }

    /// Fewest observed transitions in playback order. UUID order breaks ties.
    pub fn shortest_path(&self, from: &str, to: &str) -> Option<Subgraph<'_>> {
        let start = self.tracks.get(from)?.id.as_str();
        let end = self.tracks.get(to)?.id.as_str();
        let mut outgoing = BTreeMap::<_, Vec<_>>::new();
        for ((a, b), observations) in &self.edges {
            outgoing.entry(a.as_str()).or_default().push(Link {
                from: a,
                to: b,
                observations,
            });
        }

        let mut previous = BTreeMap::new();
        let mut queue = VecDeque::from([start]);
        while let Some(id) = queue.pop_front() {
            if id == end {
                break;
            }
            for edge in outgoing.remove(id).unwrap_or_default() {
                if edge.to != start && !previous.contains_key(edge.to) {
                    queue.push_back(edge.to);
                    previous.insert(edge.to, edge);
                }
            }
        }

        let mut nodes = vec![&self.tracks[end]];
        let mut edges = Vec::new();
        let mut current = end;
        while current != start {
            let edge = previous.remove(current)?;
            current = edge.from;
            nodes.push(&self.tracks[current]);
            edges.push(edge);
        }
        nodes.reverse();
        edges.reverse();
        Some(Subgraph {
            center: start,
            nodes,
            edges,
        })
    }

    pub fn neighborhood(&self, id: &str, depth: usize) -> Option<Subgraph<'_>> {
        let center = self.tracks.get(id)?.id.as_str();
        let mut neighbors: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (from, to) in self.edges.keys() {
            neighbors.entry(from).or_default().push(to);
            neighbors.entry(to).or_default().push(from);
        }

        let mut seen = BTreeSet::from([center]);
        let mut queue = VecDeque::from([(center, 0)]);
        let mut nodes = Vec::new();
        while let Some((key, distance)) = queue.pop_front() {
            nodes.push(&self.tracks[key]);
            if distance < depth
                && let Some(adjacent) = neighbors.get(key)
            {
                for &next in adjacent {
                    if seen.insert(next) {
                        queue.push_back((next, distance + 1));
                    }
                }
            }
        }

        // Distance uses both directions. Display every original edge inside the radius.
        let mut edges = Vec::new();
        for ((from, to), observations) in &self.edges {
            if seen.contains(from.as_str()) && seen.contains(to.as_str()) {
                edges.push(Link {
                    from,
                    to,
                    observations,
                });
            }
        }
        Some(Subgraph {
            center,
            nodes,
            edges,
        })
    }

    pub fn resolve(&self, query: &str) -> Vec<&Node> {
        if let Some(node) = self.tracks.get(query) {
            return vec![node];
        }
        let matches = self.search(query);
        let title = normalize(query);
        let exact: Vec<_> = matches
            .iter()
            .copied()
            .filter(|node| normalize(&node.track.title) == title)
            .collect();
        if exact.is_empty() { matches } else { exact }
    }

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

    /// Prefer liked recordings, preserving count and UUID order within each group.
    pub fn suggestions(&self, id: &str, taste: &Taste) -> Option<Vec<Suggestion<'_>>> {
        let mut choices = Vec::new();
        for edge in self.transitions(id, Direction::From)? {
            if edge.to.id != id && taste.allows(edge.to) {
                choices.push(Suggestion {
                    track: edge.to,
                    liked: matches!(taste.ratings.get(&edge.to.id), Some(Rating::Like)),
                    count: edge.count,
                    observations: edge.observations,
                });
            }
        }
        choices.sort_by_key(|choice| !choice.liked);
        Some(choices)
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

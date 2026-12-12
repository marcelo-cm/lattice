//! Directed sequences derived from the selected entries in imported sets.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use jiff::{Timestamp, civil::Date, tz::TimeZone};
use serde::Serialize;

use crate::set::{Selection, SetDocument, SetOrigin, portable_set_id};
use crate::taste::{EdgeWeight, Taste};
pub use crate::track::Node;
use crate::track::{Availability, Track, normalize};

mod compatibility;

/// Tracks and the directed sequences supported by imported evidence.
#[derive(Default)]
pub struct Graph {
    redirects: BTreeMap<String, String>,
    tracks: BTreeMap<String, Node>,
    edges: BTreeMap<(String, String), Vec<Observation>>,
    // Keep denominators from the full history even when filtering a personal view.
    followups: BTreeMap<String, Followups>,
}

#[derive(Default)]
struct Followups {
    personal: usize,
    imported: usize,
}

/// An entry key and optional listening marker in one set.
#[derive(Clone, Serialize)]
pub struct Position {
    /// Key within the source set.
    pub entry_key: String,
    /// Optional listening marker on this source in milliseconds.
    pub marker_ms: Option<u64>,
}

/// One source reporting two adjacent selected entries in playback order.
#[derive(Serialize)]
pub struct Observation {
    #[serde(skip)]
    source_position: usize,
    /// Attribution supplied by the set.
    pub origin: SetOrigin,
    /// Credited set performers, independent of the recording artists.
    pub set_artists: Vec<String>,
    /// Original performance date or timestamp, if reported.
    pub performed_at: Option<String>,
    /// Portable set UUID.
    pub set_id: String,
    /// Title supplied by the set document.
    pub set_title: String,
    /// Primary source URL.
    pub source_url: String,
    /// Earlier endpoint.
    pub from: Position,
    /// Later endpoint.
    pub to: Position,
}

/// Frequency of a directed pair within one origin's history.
#[derive(Default, Serialize)]
pub struct OriginStats {
    /// Times this pair occurred.
    pub count: usize,
    /// Times the starting recording had any known successor in this origin.
    pub followups: usize,
    /// Fraction of those follow-ups taken by this pair, absent without history.
    pub rate: Option<f64>,
    /// Latest known performance calendar date in the source's local time.
    pub latest_date: Option<String>,
}

/// Historical evidence for a directed pair before ranking or taste filters.
#[derive(Default, Serialize)]
pub struct TransitionStats {
    /// Your own performances.
    pub personal: OriginStats,
    /// External sets.
    pub imported: OriginStats,
    /// Number of unique source set UUIDs.
    pub distinct_sets: usize,
    /// Number of distinct nonempty performer credits across the sets.
    pub distinct_credits: usize,
}

pub(crate) fn performance_date(raw: &str) -> Option<Date> {
    let raw = raw.trim();
    raw.parse::<Date>()
        .or_else(|_| {
            // Civil dates reject the UTC designator on timestamps.
            raw.parse::<Timestamp>()
                .map(|time| time.to_zoned(TimeZone::UTC).date())
        })
        .ok()
}

impl TransitionStats {
    fn derive(observations: &[Observation], totals: &Followups) -> Self {
        let mut stats = Self::default();
        let mut sets = BTreeSet::new();
        let mut credits = BTreeSet::new();
        for source in observations {
            sets.insert(&source.set_id);
            credits.extend(
                source
                    .set_artists
                    .iter()
                    .map(|name| normalize(name))
                    .filter(|name| !name.is_empty()),
            );
            let group = match source.origin {
                SetOrigin::Personal => &mut stats.personal,
                SetOrigin::Imported => &mut stats.imported,
            };
            group.count += 1;
            if let Some(day) = source.performed_at.as_deref().and_then(performance_date) {
                group.latest_date = group.latest_date.take().max(Some(day.to_string()));
            }
        }
        stats.distinct_sets = sets.len();
        stats.distinct_credits = credits.len();
        for (group, total) in [
            (&mut stats.personal, totals.personal),
            (&mut stats.imported, totals.imported),
        ] {
            group.followups = total;
            group.rate = (total > 0).then(|| group.count as f64 / total as f64);
        }
        stats
    }
}

/// A directed recording pair with all observations of that order. The CLI exposes these through transitions.
#[derive(Serialize)]
pub struct ObservedSequence<'a> {
    /// Evidence split by set origin.
    pub stats: TransitionStats,
    /// Earlier endpoint.
    pub from: &'a Node,
    /// Later endpoint.
    pub to: &'a Node,
    /// Number of observations.
    pub count: usize,
    /// Source records supporting this pair.
    pub observations: &'a [Observation],
}

impl ObservedSequence<'_> {
    /// Score this direction once using only performers in its supporting sets.
    pub fn weight(&self, taste: &Taste) -> EdgeWeight {
        let favorite = !taste.favorite_djs.is_empty()
            && self
                .observations
                .iter()
                .flat_map(|source| &source.set_artists)
                .any(|credit| taste.favors_performer(credit));
        taste.weight(&self.from.id, &self.to.id, self.count, favorite)
    }
}

/// The endpoint used to look up incoming or outgoing sequences.
pub enum Direction {
    /// Look for successors.
    From,
    /// Look for predecessors.
    To,
}

/// A possible next recording backed by observations. Showing it adds no plays or endorsements.
#[derive(Serialize)]
pub struct Suggestion<'a> {
    /// Evidence split by set origin.
    pub stats: TransitionStats,
    /// Recording metadata.
    pub track: &'a Node,
    /// Whether the destination recording itself is liked.
    pub liked: bool,
    /// Ranking points and their individual contributions.
    pub weight: EdgeWeight,
    /// Personal reminder for this direction, when supplied.
    pub note: Option<String>,
    /// Number of observations.
    pub count: usize,
    /// Source records supporting this pair.
    pub observations: &'a [Observation],
}

/// The harmonic relationship between two recordings on the Camelot wheel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyRelation {
    /// Identical tonic and mode.
    Same,
    /// Relative major and minor.
    Relative,
    /// Neighboring wheel numbers in the same mode.
    Adjacent,
}

/// A tempo and key match offered separately from observed sequences.
#[derive(Serialize)]
pub struct Compatibility<'a> {
    /// Eligible recording with no observed move from the current track.
    pub track: &'a Node,
    /// Candidate tempo in beats per minute.
    pub bpm: f64,
    /// Candidate tempo minus the current tempo.
    pub bpm_delta: f64,
    /// Candidate key as supplied by the catalog.
    pub key: &'a str,
    /// Relationship to the current recording's key.
    pub relation: KeyRelation,
    /// Availability of the selected asset.
    pub availability: Availability,
}

/// A query result containing a focus track, recordings and directed links.
#[derive(Serialize)]
pub struct Subgraph<'a> {
    /// Focus recording ID.
    pub center: &'a str,
    /// Recordings in the result.
    pub nodes: Vec<&'a Node>,
    /// Observed pairs in the result.
    pub edges: Vec<Link<'a>>,
}

/// A directed pair of track IDs and its observations.
#[derive(Serialize)]
pub struct Link<'a> {
    /// Earlier endpoint.
    pub from: &'a str,
    /// Later endpoint.
    pub to: &'a str,
    /// Source records supporting this pair.
    pub observations: &'a [Observation],
}

impl Graph {
    fn canonical<'a>(&'a self, id: &'a str) -> &'a str {
        self.redirects.get(id).map_or(id, String::as_str)
    }

    /// Project a flat set of redirects onto a newly loaded graph, preserving every observation.
    pub fn redirect(&mut self, redirects: BTreeMap<String, String>) -> Result<(), String> {
        if redirects.is_empty() {
            return Ok(());
        }
        if !self.redirects.is_empty()
            || redirects.iter().any(|(a, b)| {
                !self.tracks.contains_key(a)
                    || !self.tracks.contains_key(b)
                    || redirects.contains_key(b)
            })
        {
            return Err("invalid recording redirect or chain".into());
        }
        for (from, to) in &redirects {
            let source = self.tracks.remove(from).ok_or("missing merge source")?;
            let target = self.tracks.get_mut(to).ok_or("missing merge target")?;
            target.occurrences += source.occurrences;
            target.merged_credits.extend(source.track.artists);
            target.merged_credits.extend(source.track.featured_artists);
            if let Some(counts) = self.followups.remove(from) {
                let total = self.followups.entry(to.clone()).or_default();
                total.personal += counts.personal;
                total.imported += counts.imported;
            }
        }
        self.redirects = redirects;
        for ((a, b), observations) in std::mem::take(&mut self.edges) {
            let key = (self.canonical(&a).into(), self.canonical(&b).into());
            self.edges.entry(key).or_default().extend(observations);
        }
        for observations in self.edges.values_mut() {
            observations.sort_by(|a, b| {
                (&a.set_id, a.source_position).cmp(&(&b.set_id, b.source_position))
            });
        }
        Ok(())
    }

    /// Compare full-history shortest distances between endpoints outside the merge.
    pub fn merge_impact(&self, from: &str, to: &str) -> Result<serde_json::Value, String> {
        use serde_json::json;
        let source = self
            .tracks
            .get(from)
            .ok_or("expected an active source UUID")?;
        let target = self
            .tracks
            .get(to)
            .ok_or("expected an active target UUID")?;
        let mut before = BTreeMap::<_, BTreeSet<_>>::new();
        let mut after = BTreeMap::<_, BTreeSet<_>>::new();
        let mut affected = Vec::new();
        for ((a, b), observations) in &self.edges {
            before.entry(a.as_str()).or_default().insert(b.as_str());
            let x = if a == from { to } else { a.as_str() };
            let y = if b == from { to } else { b.as_str() };
            after.entry(x).or_default().insert(y);
            if a == from || b == from || a == to || b == to {
                affected.push(json!({"from":a,"to":b,"observations":observations.len()}));
            }
        }
        let mut shortened = 0;
        let mut gained = 0;
        let mut examples = Vec::new();
        for &start in before.keys().filter(|&&s| s != from && s != to) {
            let old = distances(&before, start);
            if !old.contains_key(from) && !old.contains_key(to) {
                continue;
            }
            for (end, hops) in distances(&after, start) {
                if end == to || end == start {
                    continue;
                }
                match old.get(end) {
                    None => gained += 1,
                    Some(&n) if n > hops => shortened += 1,
                    _ => continue,
                }
                examples.push((hops, start, end, old.get(end).copied()));
                examples.sort_unstable();
                examples.truncate(5);
            }
        }
        let paths: Vec<_> = examples
            .into_iter()
            .map(|(hops, start, end, prior)| {
                json!({
                    "from":self.tracks[start],"to":self.tracks[end],"before":prior,"after":hops
                })
            })
            .collect();
        Ok(json!({
            "source":source,"keep":target,"affected_edges":affected,
            "recordings":{"before":self.tracks.len(),"after":self.tracks.len()-1},
            "pairs":{"before":self.edges.len(),"after":after.values().map(BTreeSet::len).sum::<usize>()},
            "shortened":shortened,"newly_reachable":gained,"examples":paths
        }))
    }

    /// Remove excluded recordings and incident edges without joining their neighbors.
    pub fn apply_taste(&mut self, taste: &Taste) {
        self.tracks.retain(|_, node| taste.allows(node));
        let tracks = &self.tracks;
        self.edges.retain(|(a, b), _| {
            tracks.contains_key(a) && tracks.contains_key(b) && taste.allows_move(a, b)
        });
    }

    /// Fewest observed transitions in playback order. UUID order breaks ties.
    pub fn shortest_path(&self, from: &str, to: &str) -> Option<Subgraph<'_>> {
        let (from, to) = (self.canonical(from), self.canonical(to));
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

    /// Collect nearby recordings in either direction while retaining edge direction.
    pub fn neighborhood(&self, id: &str, depth: usize) -> Option<Subgraph<'_>> {
        let id = self.canonical(id);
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

    /// Match by UUID, exact title or search text in that order.
    pub fn resolve(&self, query: &str) -> Vec<&Node> {
        let query = self.canonical(query);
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

    /// Include an eligible recording without fabricating a play or an observation.
    pub fn add_standalone(&mut self, id: String, track: Track) {
        self.insert_recording(id, track);
    }

    fn insert_recording(&mut self, id: String, track: Track) -> &mut Node {
        self.tracks.entry(id.clone()).or_insert_with(|| Node {
            merged_credits: Vec::new(),
            id,
            track,
            occurrences: 0,
        })
    }

    /// Add selected entries using the library's (entry, candidate) recording bindings.
    pub fn add_set(
        &mut self,
        set: SetDocument,
        bindings: BTreeMap<(String, String), String>,
    ) -> Result<(), String> {
        self.add_entries(set, bindings, true)
    }

    /// Retain catalog identities for redirects and taste without counting the replayed set.
    pub fn add_catalog(
        &mut self,
        set: SetDocument,
        bindings: BTreeMap<(String, String), String>,
    ) -> Result<(), String> {
        self.add_entries(set, bindings, false)
    }

    fn add_entries(
        &mut self,
        set: SetDocument,
        mut bindings: BTreeMap<(String, String), String>,
        include_evidence: bool,
    ) -> Result<(), String> {
        let source = set
            .sources
            .get(&set.primary_source)
            .ok_or("missing primary source")?;
        let set_id = portable_set_id(&source.url);
        let mut previous: Option<(String, Position)> = None;
        for (source_position, mut entry) in set.entries.into_iter().enumerate() {
            let Selection::Candidate(key) = entry.selected else {
                previous = None;
                continue;
            };
            let track = entry
                .candidates
                .remove(&key)
                .ok_or("missing selected candidate")?;
            let id = bindings.remove(&(entry.key.clone(), key)).ok_or_else(|| {
                format!(
                    "missing recording binding for set {set_id}, entry {}",
                    entry.key
                )
            })?;
            let node = self.insert_recording(id.clone(), track);
            if !include_evidence {
                continue;
            }
            node.occurrences += 1;
            let position = Position {
                entry_key: entry.key,
                marker_ms: entry.marker_ms,
            };
            if let Some((from_id, from)) = previous {
                let totals = self.followups.entry(from_id.clone()).or_default();
                match set.origin {
                    SetOrigin::Personal => totals.personal += 1,
                    SetOrigin::Imported => totals.imported += 1,
                }
                let observations = self.edges.entry((from_id, id.clone())).or_default();
                observations.push(Observation {
                    source_position,
                    origin: set.origin,
                    set_artists: set.artists.clone(),
                    performed_at: set.performed_at.clone(),
                    set_id: set_id.clone(),
                    set_title: set.title.clone(),
                    source_url: source.url.clone(),
                    from,
                    to: position.clone(),
                });
            }
            previous = Some((id, position));
        }
        if !bindings.is_empty() {
            return Err(format!("unexpected recording bindings for set {set_id}"));
        }
        Ok(())
    }

    /// Match recording titles, versions and credits.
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

    fn allows_destination(id: &str, candidate: &Node, taste: &Taste) -> bool {
        candidate.id != id && taste.allows(candidate) && taste.allows_move(id, &candidate.id)
    }

    /// Rank eligible observed moves by weight, then observation count and UUID.
    pub fn suggestions(&self, id: &str, taste: &Taste) -> Option<Vec<Suggestion<'_>>> {
        let id = self.canonical(id);
        let mut choices = Vec::new();
        if !taste.allows(self.tracks.get(id)?) {
            return Some(choices);
        }
        for edge in self.transitions(id, Direction::From)? {
            let to = &edge.to.id;
            if !Self::allows_destination(id, edge.to, taste) {
                continue;
            }
            let weight = edge.weight(taste);
            choices.push(Suggestion {
                stats: edge.stats,
                track: edge.to,
                liked: weight.track_bonus > 0,
                weight,
                note: taste.preference(id, to).and_then(|p| p.note.clone()),
                count: edge.count,
                observations: edge.observations,
            });
        }
        choices.sort_by_key(|choice| std::cmp::Reverse(choice.weight.total));
        Some(choices)
    }

    /// Rank the usual eligible moves, excluding played recordings and applying optional inventory.
    pub fn session_suggestions<'a>(
        &self,
        current: &str,
        played: impl Iterator<Item = &'a str>,
        taste: &Taste,
        available: Option<&BTreeSet<String>>,
    ) -> Vec<Suggestion<'_>> {
        self.session_choices(current, played, taste, available, None, false)
            .0
    }

    /// Resolve an inventory UUID through recording merges, rejecting unknown IDs.
    pub fn recording_id(&self, id: &str) -> Option<&str> {
        self.tracks
            .get(self.canonical(id))
            .map(|node| node.id.as_str())
    }

    /// Group observations by directed pair in descending frequency order.
    pub fn transitions(&self, id: &str, direction: Direction) -> Option<Vec<ObservedSequence<'_>>> {
        let id = self.canonical(id);
        self.tracks.get(id)?;
        let mut results = Vec::new();
        // Outgoing pairs are contiguous. A full audit visits every source recording.
        let lower = match direction {
            Direction::From => std::ops::Bound::Included((id.to_owned(), String::new())),
            Direction::To => std::ops::Bound::Unbounded,
        };
        for ((from, to), observations) in self.edges.range((lower, std::ops::Bound::Unbounded)) {
            let endpoint = match direction {
                Direction::From if from != id => break,
                Direction::From => from,
                Direction::To => to,
            };
            if endpoint == id {
                results.push(ObservedSequence {
                    stats: TransitionStats::derive(observations, &self.followups[from]),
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

fn distances<'a>(
    edges: &BTreeMap<&'a str, BTreeSet<&'a str>>,
    start: &'a str,
) -> BTreeMap<&'a str, usize> {
    let mut hops = BTreeMap::from([(start, 0)]);
    let mut queue = VecDeque::from([start]);
    while let Some(node) = queue.pop_front() {
        let next = hops[node] + 1;
        if let Some(children) = edges.get(node) {
            for &child in children {
                if let std::collections::btree_map::Entry::Vacant(slot) = hops.entry(child) {
                    slot.insert(next);
                    queue.push_back(child);
                }
            }
        }
    }
    hops
}

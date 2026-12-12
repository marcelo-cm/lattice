//! Read-only evidence and consistency checks for a complete library.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::graph::{Direction, Graph, performance_date};
use crate::set::{Selection, SetDocument, SetOrigin, portable_set_id};
use crate::track::normalize;

/// A closed library check with a stable code, severity and suggested action.
pub enum Rule {
    /// Storage or migration failure.
    Storage,
    /// Session timeline or published history disagrees with its evidence.
    Session,
    /// Broken source document or identity.
    Source,
    /// Broken recording reference.
    Binding,
    /// Observations disagree with the source or frequencies.
    Graph,
    /// Similar performer spellings.
    Alias,
    /// Several recording IDs with similar credits.
    Duplicate,
    /// A supplied date cannot be used for recency.
    Date,
    /// A selected recording lacks identifying metadata.
    Incomplete,
}

impl Rule {
    fn definition(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Storage => (
                "DB001",
                "error",
                "Check the library and restore a verified backup if damaged.",
            ),
            Self::Session => (
                "SES001",
                "error",
                "Compare the session log and saved personal set with a verified backup.",
            ),
            Self::Source => (
                "SET001",
                "error",
                "Compare the stored set with its original source.",
            ),
            Self::Binding => (
                "REC001",
                "error",
                "Inspect recording bindings and preference targets.",
            ),
            Self::Graph => (
                "GRF001",
                "error",
                "Compare the derived graph with the ordered entries.",
            ),
            Self::Alias => (
                "ART001",
                "warning",
                "Verify that these set credits name the same performer.",
            ),
            Self::Duplicate => (
                "REC002",
                "warning",
                "Compare credits and edits before linking these recordings.",
            ),
            Self::Date => (
                "SET002",
                "warning",
                "Verify the performance date against the source.",
            ),
            Self::Incomplete => (
                "REC003",
                "warning",
                "Check the selected title and artist against the listing.",
            ),
        }
    }
}

/// A diagnostic with evidence references and a suggested next action.
#[derive(Serialize)]
pub struct Finding {
    /// Stable rule identifier.
    pub code: &'static str,
    /// Error for violated invariants or warning for human review.
    pub severity: &'static str,
    /// Evidence specific to this finding.
    pub detail: String,
    /// Related recording or source IDs.
    pub ids: Vec<String>,
    /// How to investigate.
    pub action: &'static str,
}

/// Counts across the unfiltered library, including gaps in source metadata.
#[derive(Default, Serialize)]
pub struct Coverage {
    /// Validated documents.
    pub sets: usize,
    /// Documents with usable performance dates.
    pub dated_sets: usize,
    /// All positions.
    pub entries: usize,
    /// Positions with a chosen candidate.
    pub selected: usize,
    /// Selected positions with an explicit edit label.
    pub versioned: usize,
    /// Selected positions with provider identifiers.
    pub identified_externally: usize,
    /// Unique recording IDs.
    pub recordings: usize,
    /// Unique directed pairs.
    pub pairs: usize,
    /// Observed adjacent selected positions.
    pub observations: usize,
}

type Endpoint = (String, String, Option<u64>);

/// A library inspection with coverage and actionable diagnostics.
#[derive(Default, Serialize)]
pub struct Audit {
    /// Inspected SQLite version before any in-memory upgrade.
    pub source_version: Option<i64>,
    /// Whether graph verification ran to completion.
    pub complete: bool,
    /// Full library totals.
    pub coverage: Coverage,
    /// Diagnostics in reproducible order.
    pub findings: Vec<Finding>,
    #[serde(skip)]
    artists: BTreeMap<String, BTreeMap<String, BTreeSet<String>>>,
    #[serde(skip)]
    expected: BTreeSet<(String, Endpoint, Endpoint, bool)>,
}

impl Audit {
    /// Attach one diagnostic to the report.
    pub fn flag(&mut self, rule: Rule, detail: String, ids: Vec<String>) {
        let (code, severity, action) = rule.definition();
        self.findings.push(Finding {
            code,
            severity,
            detail,
            ids,
            action,
        });
    }

    /// Number of failed invariants.
    pub fn errors(&self) -> usize {
        self.findings
            .iter()
            .filter(|f| f.severity == "error")
            .count()
    }

    /// Collect source evidence independently of graph traversal.
    pub fn inspect_set(
        &mut self,
        id: &str,
        url: &str,
        set: &SetDocument,
        bindings: &BTreeMap<String, String>,
    ) {
        self.coverage.sets += 1;
        if portable_set_id(url) != id
            || set.sources[&set.primary_source].url.trim() != url.trim()
            || url.trim().is_empty()
            || set.title.trim().is_empty()
        {
            self.flag(
                Rule::Source,
                format!("Inconsistent set identity or blank title in {id}"),
                vec![id.into()],
            );
        }
        if let Some(date) = &set.performed_at {
            if performance_date(date).is_some() {
                self.coverage.dated_sets += 1;
            } else {
                self.flag(
                    Rule::Date,
                    format!("{} · {date}", set.title),
                    vec![id.into()],
                );
            }
        }
        for name in &set.artists {
            let key = normalize(name).trim_start_matches('@').replace(' ', "");
            if !key.is_empty() {
                self.artists
                    .entry(key)
                    .or_default()
                    .entry(normalize(name))
                    .or_default()
                    .insert(id.into());
            }
        }
        let mut previous = None;
        for entry in &set.entries {
            self.coverage.entries += 1;
            let Selection::Candidate(key) = &entry.selected else {
                previous = None;
                continue;
            };
            let track = &entry.candidates[key];
            self.coverage.selected += 1;
            self.coverage.versioned +=
                usize::from(track.version.as_ref().is_some_and(|s| !s.trim().is_empty()));
            self.coverage.identified_externally += usize::from(
                track
                    .external_ids
                    .iter()
                    .any(|(p, v)| !p.trim().is_empty() && !v.trim().is_empty()),
            );
            if track.needs_source_key() {
                self.flag(
                    Rule::Incomplete,
                    format!("{} · entry {}", set.title, entry.key),
                    vec![id.into()],
                );
            }
            let Some(recording) = bindings.get(&entry.key) else {
                self.flag(
                    Rule::Binding,
                    format!("{} · missing binding for {}", set.title, entry.key),
                    vec![id.into()],
                );
                previous = None;
                continue;
            };
            let current = (recording.clone(), entry.key.clone(), entry.marker_ms);
            if let Some(from) = previous {
                self.expected.insert((
                    id.into(),
                    from,
                    current.clone(),
                    matches!(set.origin, SetOrigin::Personal),
                ));
            }
            previous = Some(current);
        }
    }

    /// Verify exact source adjacency, origin statistics and likely identity collisions.
    pub fn inspect_graph(&mut self, graph: &Graph, rejected: &BTreeSet<(String, String)>) {
        for names in std::mem::take(&mut self.artists)
            .into_values()
            .filter(|n| n.len() > 1)
        {
            let detail = names.keys().cloned().collect::<Vec<_>>().join(" / ");
            let ids = names.into_values().flatten().collect();
            self.flag(Rule::Alias, detail, ids);
        }
        let nodes = graph.search("");
        self.coverage.recordings = nodes.len();
        let mut groups = BTreeMap::<_, Vec<_>>::new();
        for node in nodes {
            let t = &node.track;
            let title = normalize(&t.title);
            let artist = t.artists.first().map(|s| normalize(s)).unwrap_or_default();
            if !artist.is_empty() && !title.is_empty() {
                let version = t.version.as_deref().map(normalize).unwrap_or_default();
                let guests: Vec<_> = t
                    .featured_artists
                    .iter()
                    .map(|name| normalize(name))
                    .collect();
                groups
                    .entry((title, artist, version, guests))
                    .or_default()
                    .push(node);
            }
            let edges = graph
                .transitions(&node.id, Direction::From)
                .unwrap_or_default();
            self.coverage.pairs += edges.len();
            let mut totals = [0, 0];
            for edge in &edges {
                self.coverage.observations += edge.count;
                for ob in edge.observations {
                    let personal = matches!(ob.origin, SetOrigin::Personal);
                    totals[usize::from(personal)] += 1;
                    let from = (
                        node.id.clone(),
                        ob.from.entry_key.clone(),
                        ob.from.marker_ms,
                    );
                    let to = (edge.to.id.clone(), ob.to.entry_key.clone(), ob.to.marker_ms);
                    if !self
                        .expected
                        .remove(&(ob.set_id.clone(), from, to, personal))
                    {
                        self.flag(
                            Rule::Graph,
                            format!(
                                "Unexpected sequence {} → {}",
                                ob.from.entry_key, ob.to.entry_key
                            ),
                            vec![ob.set_id.clone()],
                        );
                    }
                }
            }
            for edge in edges {
                let personal = edge
                    .observations
                    .iter()
                    .filter(|o| matches!(o.origin, SetOrigin::Personal))
                    .count();
                let counts = [edge.observations.len() - personal, personal];
                for (index, stats) in [&edge.stats.imported, &edge.stats.personal]
                    .into_iter()
                    .enumerate()
                {
                    let total = totals[index];
                    let rate = (total > 0).then(|| counts[index] as f64 / total as f64);
                    if stats.followups != total
                        || stats.count != counts[index]
                        || stats.rate != rate
                        || edge.count != edge.observations.len()
                    {
                        self.flag(
                            Rule::Graph,
                            "Inconsistent transition frequencies".into(),
                            vec![node.id.clone(), edge.to.id.clone()],
                        );
                    }
                }
            }
        }
        for (id, from, to, _) in std::mem::take(&mut self.expected) {
            self.flag(
                Rule::Graph,
                format!("Missing sequence {} → {}", from.1, to.1),
                vec![id],
            );
        }
        for matches in groups.into_values().filter(|g| g.len() > 1) {
            for (index, first) in matches.iter().enumerate() {
                for second in &matches[index + 1..] {
                    let pair = if first.id < second.id {
                        (first.id.clone(), second.id.clone())
                    } else {
                        (second.id.clone(), first.id.clone())
                    };
                    if rejected.contains(&pair) {
                        continue;
                    }
                    let matches = [first, second];
                    let labels = matches
                        .iter()
                        .map(|n| {
                            let t = &n.track;
                            let mut credits = t.artists.join(", ");
                            if !t.featured_artists.is_empty() {
                                credits.push_str(" ft. ");
                                credits.push_str(&t.featured_artists.join(", "));
                            }
                            let version = t
                                .version
                                .as_ref()
                                .map(|v| format!(" ({v})"))
                                .unwrap_or_default();
                            format!("{}{version} — {credits}", t.title)
                        })
                        .collect::<Vec<_>>();
                    self.flag(
                        Rule::Duplicate,
                        labels.join(" / "),
                        matches.iter().map(|n| n.id.clone()).collect(),
                    );
                }
            }
        }
        self.complete = true;
    }
}

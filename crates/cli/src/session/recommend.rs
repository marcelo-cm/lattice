use std::collections::BTreeSet;

use anyhow::{Context, Result, ensure};
use lattice_core::graph::{Graph, Suggestion};
use lattice_core::session::{SessionEvent, SetId};
use lattice_core::taste::Taste;
use lattice_storage::Library;
use serde::Serialize;
use serde_json::json;

use crate::config::Config;
use crate::track::{label, track_label};

pub(super) struct Engine {
    graph: Graph,
    taste: Taste,
    personal: bool,
    available: Option<BTreeSet<String>>,
}

#[derive(Serialize)]
pub(super) struct Results<'a> {
    pub(super) personal: bool,
    pub(super) availability: &'static str,
    pub(super) suggestions: Vec<Suggestion<'a>>,
}

impl Engine {
    pub(super) fn load(library: &Library, exclude: Option<SetId>) -> Result<Self> {
        let config = Config::load()?;
        let graph = match exclude {
            Some(id) => library.replay_graph(id)?,
            None => library.graph()?,
        };
        let taste = if config.personal {
            library.taste()?
        } else {
            Taste::default()
        };
        let available = config
            .available_recordings
            .map(|ids| {
                ids.into_iter()
                    .map(|id| {
                        graph.recording_id(&id).map(str::to_owned).with_context(|| {
                            format!(
                                "unknown available_recordings ID {id}. Run lattice tracks search"
                            )
                        })
                    })
                    .collect::<Result<BTreeSet<_>>>()
            })
            .transpose()?;
        Ok(Self {
            graph,
            taste,
            personal: config.personal,
            available,
        })
    }

    pub(super) fn rank<'a>(
        &self,
        mut history: impl DoubleEndedIterator<Item = &'a SessionEvent>,
    ) -> Results<'_> {
        let current = history.next_back().and_then(SessionEvent::play);
        let suggestions = current.map_or_else(Vec::new, |(id, _)| {
            let played = history.filter_map(|event| event.play().map(|(rid, _)| rid.0.as_str()));
            self.graph
                .session_suggestions(&id.0, played, &self.taste, self.available.as_ref())
        });
        Results {
            personal: self.personal,
            availability: if self.available.is_some() {
                "listed"
            } else {
                "unknown"
            },
            suggestions,
        }
    }
}

impl Results<'_> {
    pub(super) fn terminal(&self, known: bool) -> String {
        if !known {
            return "  No current recording.".into();
        }
        if self.suggestions.is_empty() {
            return "  No eligible observed follow-up.".into();
        }
        let mut lines = vec![format!("  Next · availability {}", self.availability)];
        for suggestion in &self.suggestions {
            lines.push(format!(
                "  → {} · {} personal · {} imported",
                label(suggestion.track),
                suggestion.stats.personal.count,
                suggestion.stats.imported.count
            ));
        }
        lines.join("\n")
    }
}

pub(super) fn manual(library: &Library, terminal: bool) -> Result<String> {
    let session = library.session_status(None)?;
    ensure!(
        session.ended_at.is_none(),
        "no active session. Run lattice session start"
    );
    let engine = Engine::load(library, None)?;
    let results = engine.rank(session.steps.iter().map(|s| &s.event));
    let (current, _) = session.focus();
    if terminal {
        let next = results.terminal(current.is_some());
        return Ok(match current.and_then(|s| s.event.play()) {
            Some((_, track)) => format!("◉ {}\n{next}", track_label(track)),
            None => next,
        });
    }
    let mut output = json!(results);
    output["session_id"] = json!(session.id);
    output["current"] = json!(current);
    Ok(serde_json::to_string_pretty(&output)?)
}

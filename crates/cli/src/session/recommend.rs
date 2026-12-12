use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use lattice_core::graph::{Compatibility, Graph, KeyRelation, Suggestion};
use lattice_core::session::{SessionEvent, SetId};
use lattice_core::taste::Taste;
use lattice_core::track::{Asset, Availability};
use lattice_storage::{Library, SeratoFrame};
use serde::Serialize;
use serde_json::json;

use crate::config::Config;
use crate::track::{label, track_label};

pub(super) struct Engine {
    graph: Graph,
    taste: Taste,
    personal: bool,
    available: Option<BTreeSet<String>>,
    inventory: Option<BTreeMap<String, Asset>>,
    allow_streaming: bool,
    live_asset: Option<(String, Asset)>,
}

#[derive(Serialize)]
pub(super) struct Results<'a> {
    pub(super) personal: bool,
    pub(super) availability: &'static str,
    pub(super) suggestions: Vec<Suggestion<'a>>,
    pub(super) compatible: Vec<Compatibility<'a>>,
    #[serde(skip)]
    inventory: Option<&'a BTreeMap<String, Asset>>,
}

impl Engine {
    pub(super) fn load(library: &Library, exclude: Option<SetId>) -> Result<Self> {
        let config = Config::load()?;
        let graph = match exclude {
            Some(id) => library.replay_graph(id)?,
            None => library.graph()?,
        };
        let taste = if config.personal {
            config.personal_taste(library)?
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
            inventory: library.inventory()?,
            allow_streaming: config.allow_streaming,
            live_asset: None,
        })
    }

    pub(super) fn observe(&mut self, frame: Option<&SeratoFrame>) {
        if let Some((old, _)) = self.live_asset.take()
            && let Some(inventory) = &mut self.inventory
        {
            inventory.remove(&old);
        }
        let Some(frame) = frame else { return };
        let Some((id, track)) = frame.events.last().and_then(SessionEvent::play) else {
            return;
        };
        let Some(asset) = &frame.current_asset else {
            return;
        };
        if self.metadata(&id.0).is_some() {
            return;
        }
        // Only the current source gets a temporary inventory entry. It cannot
        // become a future destination merely because it appeared in practice.
        self.graph.add_standalone(id.0.clone(), track.clone());
        if let Some(inventory) = &mut self.inventory {
            inventory.insert(id.0.clone(), asset.clone());
        }
        self.live_asset = Some((id.0.clone(), asset.clone()));
    }

    pub(super) fn metadata(&self, id: &str) -> Option<&Asset> {
        if let Some((current, asset)) = &self.live_asset
            && current == id
        {
            return Some(asset);
        }
        self.inventory.as_ref()?.get(self.graph.recording_id(id)?)
    }

    pub(super) fn rank<'a>(
        &self,
        mut history: impl DoubleEndedIterator<Item = &'a SessionEvent>,
    ) -> Results<'_> {
        let current = history.next_back().and_then(SessionEvent::play);
        let (suggestions, compatible) = current.map_or_else(Default::default, |(id, _)| {
            let played = history.filter_map(|event| event.play().map(|(rid, _)| rid.0.as_str()));
            self.graph.session_choices(
                &id.0,
                played,
                &self.taste,
                self.available.as_ref(),
                self.inventory.as_ref(),
                self.allow_streaming,
            )
        });
        Results {
            personal: self.personal,
            availability: match &self.inventory {
                Some(_) if self.allow_streaming => "local_or_streaming",
                Some(_) => "local",
                None if self.available.is_some() => "listed",
                None => "unknown",
            },
            suggestions,
            compatible,
            inventory: self.inventory.as_ref(),
        }
    }
}

impl Results<'_> {
    pub(super) fn terminal(&self, known: bool) -> String {
        if !known {
            return "  No current recording.".into();
        }
        let mut lines = Vec::new();
        if self.suggestions.is_empty() {
            lines.push("  No eligible observed follow-up.".into());
        } else {
            lines.push(format!(
                "  Observed · {}",
                self.availability.replace('_', " ")
            ));
        }
        for suggestion in &self.suggestions {
            let asset = self
                .inventory
                .and_then(|assets| assets.get(&suggestion.track.id));
            lines.push(format!(
                "  → {} · {} personal · {} imported{}{}",
                label(suggestion.track),
                suggestion.stats.personal.count,
                suggestion.stats.imported.count,
                stream_label(asset.map(|a| a.availability)),
                if suggestion.weight.favorite_dj_bonus > 0 {
                    " · favorite DJ"
                } else {
                    ""
                }
            ));
        }
        if !self.compatible.is_empty() {
            lines.push("  Compatible · tempo and key".into());
        }
        for choice in &self.compatible {
            let relation = match choice.relation {
                KeyRelation::Same => "same",
                KeyRelation::Relative => "relative",
                KeyRelation::Adjacent => "adjacent",
            };
            lines.push(format!(
                "  → {} · {:.1} BPM ({:+.1}) · {} {relation}{}",
                label(choice.track),
                choice.bpm,
                choice.bpm_delta,
                choice.key.replace(char::is_control, " "),
                stream_label(Some(choice.availability))
            ));
        }
        lines.join("\n")
    }
}

fn stream_label(availability: Option<Availability>) -> &'static str {
    if availability == Some(Availability::Streaming) {
        " · stream unverified"
    } else {
        ""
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
    output["current_asset"] = json!(
        current
            .and_then(|s| s.event.play())
            .and_then(|(id, _)| engine.metadata(&id.0))
    );
    Ok(serde_json::to_string_pretty(&output)?)
}

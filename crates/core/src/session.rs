//! Manual session context and conversion to a personal tracklist.

use serde::Serialize;
use serde_json::{Value, json};

use crate::track::Track;

/// One confirmed recording or unknown position, with its time and optional deck.
#[derive(Serialize)]
pub struct SessionStep {
    /// Stable order even for two confirmations in the same millisecond.
    pub id: i64,
    /// UTC confirmation time, independent of audio cue positions.
    pub confirmed_at: String,
    /// Deck label when known. Starting a new deck does not stop another.
    pub deck: Option<u8>,
    /// Library UUID at confirmation time, absent for a gap.
    pub recording_id: Option<String>,
    /// Frozen recording metadata so later identity changes cannot rewrite this log.
    pub track: Option<Track>,
}

/// An ordered DJ timeline that contributes to personal history only when explicitly saved.
#[derive(Serialize)]
pub struct Session {
    /// Local session number.
    pub id: i64,
    /// Stable source URL for portable personal set exports.
    pub source_url: String,
    /// UTC time at start.
    pub started_at: String,
    /// UTC time at close, absent while active.
    pub ended_at: Option<String>,
    /// Local set number for a session published to personal history.
    pub set_id: Option<i64>,
    /// Confirmations in order, omitting undone steps.
    pub steps: Vec<SessionStep>,
}

impl Session {
    /// Known plays, including repeats.
    pub fn play_count(&self) -> usize {
        self.steps.iter().filter(|s| s.track.is_some()).count()
    }

    /// Adjacent confirmed pairs. A gap breaks the sequence on both sides.
    pub fn transition_count(&self) -> usize {
        self.steps
            .windows(2)
            .filter(|w| w.iter().all(|s| s.track.is_some()))
            .count()
    }

    /// Latest known focus and its direct predecessor. Never reach across a gap.
    pub fn focus(&self) -> (Option<&SessionStep>, Option<&SessionStep>) {
        let mut recent = self.steps.iter().rev();
        let current = recent.next().filter(|s| s.track.is_some());
        let previous = current.and_then(|_| recent.next().filter(|s| s.track.is_some()));
        (current, previous)
    }

    /// Build v1 input for the same validator and identity matching used by imports.
    pub fn personal_document(&self) -> Value {
        let entries: Vec<_> = self.steps.iter().map(|step| {
            let mut entry = json!({
                "key":format!("step-{}",step.id),
                "candidates":{}, "selected":null,
                "evidence":[{"type":"tracklist","source":"manual","at_ms":null,
                    "text":step.confirmed_at,"note":step.deck.map(|deck|format!("Deck {deck}"))}]
            });
            if let Some(track) = &step.track {
                entry["selected"]=json!("played");
                entry["candidates"]["played"]=json!(track);
                entry["evidence"][0]["candidate"]=json!("played");
            }
            entry
        }).collect();
        json!({
            "schema_version":1, "title":format!("Session {}",self.id),
            "origin":"personal","performed_at":self.started_at,
            "primary_source":"manual","sources":{"manual":{"type":"tracklist","url":self.source_url}},
            "entries":entries
        })
    }
}

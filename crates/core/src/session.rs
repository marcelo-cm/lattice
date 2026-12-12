//! Manual session context and conversion to a personal tracklist.

use serde::{Serialize, Serializer};
use serde_json::{Value, json};

use crate::track::{RecordingId, Track};

/// Local numeric identifier of a DJ session.
#[derive(Clone, Copy, Serialize)]
pub struct SessionId(pub i64);

/// Local numeric identifier of a stored set, distinct from its portable UUID.
#[derive(Clone, Copy, Serialize)]
pub struct SetId(pub i64);

/// A confirmed recording and frozen metadata together, or an unknown position.
pub enum SessionEvent {
    /// A recording explicitly confirmed by the DJ.
    Play(RecordingId, Track),
    /// An unknown position that interrupts the sequence.
    Gap,
}

impl SessionEvent {
    /// Return both parts of a play together.
    pub fn play(&self) -> Option<(&RecordingId, &Track)> {
        match self {
            Self::Play(id, track) => Some((id, track)),
            Self::Gap => None,
        }
    }
}

// Preserve the existing flat CLI fields, including explicit nulls for a gap.
impl Serialize for SessionEvent {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let (recording_id, track) = self.play().unzip();
        json!({"recording_id": recording_id, "track": track}).serialize(serializer)
    }
}

/// One confirmed recording or unknown position, with its time and optional deck.
#[derive(Serialize)]
pub struct SessionStep {
    /// Stable order even for two confirmations in the same millisecond.
    pub id: i64,
    /// UTC confirmation time, independent of audio cue positions.
    pub confirmed_at: String,
    /// Deck label when known. Starting a new deck does not stop another.
    pub deck: Option<u8>,
    /// Confirmed play or gap.
    #[serde(flatten)]
    pub event: SessionEvent,
}

impl SessionStep {
    /// Stable entry key for this position within the saved personal set.
    pub fn entry_key(&self) -> String {
        format!("step-{}", self.id)
    }
}

/// An ordered DJ timeline that contributes to personal history only when explicitly saved.
#[derive(Serialize)]
pub struct Session {
    /// Local session number.
    pub id: SessionId,
    /// Stable source URL for portable personal set exports.
    pub source_url: String,
    /// UTC time at start.
    pub started_at: String,
    /// UTC time at close, absent while active.
    pub ended_at: Option<String>,
    /// Local set number for a session published to personal history.
    pub set_id: Option<SetId>,
    /// Confirmations in order, omitting undone steps.
    pub steps: Vec<SessionStep>,
}

impl Session {
    /// Known plays, including repeats.
    pub fn play_count(&self) -> usize {
        self.steps
            .iter()
            .filter(|s| s.event.play().is_some())
            .count()
    }

    /// Adjacent confirmed pairs. A gap breaks the sequence on both sides.
    pub fn observation_count(&self) -> usize {
        self.steps
            .windows(2)
            .filter(|w| w.iter().all(|s| s.event.play().is_some()))
            .count()
    }

    /// Latest known focus and its direct predecessor. Never reach across a gap.
    pub fn focus(&self) -> (Option<&SessionStep>, Option<&SessionStep>) {
        let mut recent = self.steps.iter().rev();
        let current = recent.next().filter(|s| s.event.play().is_some());
        let previous = current.and_then(|_| recent.next().filter(|s| s.event.play().is_some()));
        (current, previous)
    }

    /// Build v1 input for the same document validator used by imports.
    pub fn personal_document(&self) -> Value {
        let entries: Vec<_> = self.steps.iter().map(|step| {
            let mut entry = json!({
                "key":step.entry_key(),
                "candidates":{}, "selected":null,
                "evidence":[{"type":"tracklist","source":"manual","at_ms":null,
                    "text":step.confirmed_at,"note":step.deck.map(|deck|format!("Deck {deck}"))}]
            });
            if let Some((_, track)) = step.event.play() {
                entry["selected"]=json!("played");
                entry["candidates"]["played"]=json!(track);
                entry["evidence"][0]["candidate"]=json!("played");
            }
            entry
        }).collect();
        json!({
            "schema_version":1, "title":format!("Session {}",self.id.0),
            "origin":"personal","performed_at":self.started_at,
            "primary_source":"manual","sources":{"manual":{"type":"tracklist","url":self.source_url}},
            "entries":entries
        })
    }
}

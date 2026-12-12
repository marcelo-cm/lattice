//! Shared timeline context for manual sessions and read-only replay.

use serde::{Serialize, Serializer};
use serde_json::{Value, json};

use crate::track::{RecordingId, Track};

/// Local numeric identifier of a DJ session.
#[derive(Clone, Copy, Serialize)]
pub struct SessionId(pub i64);

/// Local numeric identifier of a stored set, distinct from its portable UUID.
#[derive(Clone, Copy, Serialize)]
pub struct SetId(pub i64);

/// A recording and its metadata together, or an unknown position.
pub enum SessionEvent {
    /// A confirmed play or a selected recording during replay.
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
        focus(&self.steps, |s| &s.event)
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

fn focus<T>(steps: &[T], event: impl Fn(&T) -> &SessionEvent) -> (Option<&T>, Option<&T>) {
    let mut recent = steps.iter().rev();
    let current = recent.next().filter(|s| event(s).play().is_some());
    let previous = current.and_then(|_| recent.next().filter(|s| event(s).play().is_some()));
    (current, previous)
}

/// One source entry in a replay, preserving its original key and optional listening marker.
#[derive(Serialize)]
pub struct ReplayStep {
    /// Key in the saved source document.
    pub entry_key: String,
    /// Source position in milliseconds when supplied.
    pub marker_ms: Option<u64>,
    /// Recording or gap after applying entry decisions.
    #[serde(flatten)]
    pub event: SessionEvent,
}

/// An in-memory traversal of a saved set. Only uninterrupted steps share context.
pub struct Replay {
    steps: Vec<ReplayStep>,
    start: usize,
    index: usize,
}

impl Replay {
    /// Start at the first entry of a nonempty set.
    pub fn new(steps: Vec<ReplayStep>) -> Option<Self> {
        (!steps.is_empty()).then_some(Self {
            steps,
            start: 0,
            index: 0,
        })
    }

    /// One-based position in the complete set.
    pub fn position(&self) -> usize {
        self.index + 1
    }

    /// Total source positions including gaps.
    pub fn total(&self) -> usize {
        self.steps.len()
    }

    /// Raw entry at the cursor, even at a gap.
    pub fn step(&self) -> &ReplayStep {
        &self.steps[self.index]
    }

    /// Advance one position without wrapping at the end.
    pub fn advance(&mut self) -> bool {
        if self.position() == self.total() {
            return false;
        }
        self.index += 1;
        true
    }

    /// Jump to a one-based position and discard prior context. Invalid positions leave state intact.
    pub fn seek(&mut self, position: usize) -> bool {
        if !(1..=self.total()).contains(&position) {
            return false;
        }
        self.index = position - 1;
        self.start = self.index;
        true
    }

    /// Only entries visited since starting or seeking, including gaps and the current entry.
    pub fn history(&self) -> &[ReplayStep] {
        &self.steps[self.start..=self.index]
    }

    /// Current and previous recordings since the most recent seek or gap.
    pub fn focus(&self) -> (Option<&ReplayStep>, Option<&ReplayStep>) {
        focus(self.history(), |s| &s.event)
    }
}

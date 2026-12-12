//! Recording metadata, graph identity and text normalization.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

mod matching;
pub use matching::{compact, recording_pairs};

/// Permanent library identity captured at confirmation, independent of display metadata.
#[derive(Serialize)]
pub struct RecordingId(pub String);

/// A particular recording or edit with its credited artists and identifiers.
#[derive(Clone, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Track {
    /// Display title.
    pub title: String,
    /// Primary credits in source order.
    #[serde(default)]
    pub artists: Vec<String>,
    /// Featured credits in source order.
    #[serde(default)]
    pub featured_artists: Vec<String>,
    /// Remix or edit label.
    pub version: Option<String>,
    /// External identifiers keyed by provider.
    #[serde(default)]
    pub external_ids: BTreeMap<String, String>,
}

impl Track {
    /// Missing title or primary credit makes the import key specific to a source entry.
    pub fn needs_source_key(&self) -> bool {
        self.title.trim().is_empty() || self.artists.iter().all(|a| a.trim().is_empty())
    }
}

/// One identified recording and its occurrence count in the graph.
#[derive(Serialize)]
pub struct Node {
    /// Additional credits retained for artist blocks after a recording merge.
    #[serde(skip)]
    pub(crate) merged_credits: Vec<String>,
    /// Permanent recording UUID in this library.
    pub id: String,
    /// Recording metadata.
    #[serde(flatten)]
    pub track: Track,
    /// Number of selected appearances.
    pub occurrences: usize,
}

pub(crate) fn normalize(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Allocate a permanent ID independent of the source metadata.
pub fn new_recording_id() -> String {
    Uuid::new_v4().to_string()
}

/// Exact import match key, also the recording UUID used before library version 4.
pub fn match_key_v1(track: &Track, set_id: &str, entry_key: &str) -> serde_json::Result<String> {
    let artists: Vec<_> = track.artists.iter().map(|a| normalize(a)).collect();
    let featured: Vec<_> = track
        .featured_artists
        .iter()
        .map(|a| normalize(a))
        .collect();
    let title = normalize(&track.title);
    // A bare title cannot establish that two sets used the same recording.
    let identity = serde_json::to_vec(&(
        "lattice:track:v1",
        title,
        artists,
        featured,
        track.version.as_deref().map(normalize),
        &track.external_ids,
        track.needs_source_key().then_some((set_id, entry_key)),
    ))?;
    Ok(Uuid::new_v5(&Uuid::NAMESPACE_URL, &identity).to_string())
}

/// What the latest catalog snapshot and a local file check can establish about playback.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Availability {
    /// A readable local file, preferred for offline use.
    Local,
    /// A streaming reference whose playback requires an external service.
    Streaming,
    /// A missing, inaccessible or corrupt asset.
    Missing,
    /// A stale entry or an unrecognized location.
    Unknown,
}

/// Tempo, musical key and availability of one matched source copy.
#[derive(Debug, Clone, Serialize)]
pub struct Asset {
    /// Analyzed tempo, absent if not reported or invalid.
    pub bpm: Option<f64>,
    /// Original musical key in the source notation.
    pub key: Option<String>,
    /// Current evidence of access to this copy.
    pub availability: Availability,
}

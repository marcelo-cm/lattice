//! Versioned JSON input for a DJ set. Keys are local to this document.

use std::collections::{BTreeMap, HashSet};

use schemars::{JsonSchema, schema_for};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub use crate::track::Track;

/// The category of a source document or recording.
#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    /// A YouTube recording.
    Youtube,
    /// A public comment attached to a YouTube video.
    YoutubeComment,
    /// A published or compiled track listing.
    Tracklist,
    /// A historical label readable only through the saved document parser.
    #[serde(other)]
    #[schemars(skip)]
    Legacy,
}

/// The kind of information used to support an entry.
#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceKind {
    /// A published or compiled track listing.
    Tracklist,
    /// A recording credit supplied by a video platform.
    VideoCredit,
    /// Information from a listener comment.
    Comment,
    /// Information from the recording description.
    Description,
    /// A historical label readable only through the saved document parser.
    #[serde(other)]
    #[schemars(skip)]
    Legacy,
}

/// The v1 identity uses the same trimmed URL as duplicate detection.
pub fn portable_set_id(source_url: &str) -> String {
    Uuid::new_v5(&Uuid::NAMESPACE_URL, source_url.trim().as_bytes()).to_string()
}

/// Whether a set documents your own performance or external history.
#[derive(Clone, Copy, Default, Deserialize, JsonSchema, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SetOrigin {
    /// External evidence, including older sets without an origin.
    #[default]
    Imported,
    /// An explicitly identified performance by the library owner.
    Personal,
}

/// The versioned description of a set and its sources.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetDocument {
    /// Set contract version.
    #[schemars(range(min = 1, max = 1))]
    pub schema_version: u32,
    /// Display title.
    pub title: String,
    /// Only mark a set personal when you performed it.
    #[serde(default)]
    pub origin: SetOrigin,
    /// Primary credits in source order.
    #[serde(default)]
    pub artists: Vec<String>,
    /// Reported performance date or time.
    pub performed_at: Option<String>,
    /// Length of the primary recording in milliseconds.
    pub duration_ms: Option<u64>,
    /// Key of the source that identifies this set.
    pub primary_source: String,
    /// Sources indexed by document-local key.
    pub sources: BTreeMap<String, Source>,
    /// Entries in reported order.
    pub entries: Vec<Entry>,
}

/// A referenced location that supplies information about a set.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Source {
    /// Category reported by the importer.
    #[serde(rename = "type")]
    pub kind: SourceKind,
    /// Location of the source.
    pub url: String,
    /// Optional context about the source or claim.
    pub note: Option<String>,
}

/// One position in a set, including an unidentified recording.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    /// Key unique to this set.
    pub key: String,
    /// Listening position in the primary recording, not a confirmed start.
    pub marker_ms: Option<u64>,
    /// Possible recordings keyed within this entry.
    pub candidates: BTreeMap<String, Track>,
    /// A candidate key in this entry or explicit null when unresolved.
    pub selected: Selection,
    /// Source references supporting this entry.
    #[schemars(length(min = 1))]
    pub evidence: Vec<Evidence>,
    /// Remaining uncertainty to investigate.
    pub review: Option<String>,
}

/// A chosen candidate key or an explicit unresolved entry.
#[derive(Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Selection {
    /// The chosen key in this entry.
    Candidate(String),
    /// No candidate has been chosen.
    Unresolved,
}

/// A reference supporting an entry or a particular candidate.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    /// Document-local source key.
    pub source: String,
    /// Category reported by the importer.
    #[serde(rename = "type")]
    pub kind: EvidenceKind,
    /// Time on this source's own timeline, if available.
    pub at_ms: Option<u64>,
    /// Optional candidate key within this entry.
    pub candidate: Option<String>,
    /// Supporting text.
    pub text: Option<String>,
    /// Optional context about the source or claim.
    pub note: Option<String>,
}

impl SetDocument {
    /// Generate the JSON Schema for new set documents.
    pub fn schema() -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(&schema_for!(Self))
    }

    /// Validate a new document including the closed source and evidence vocabularies.
    pub fn parse(input: &str) -> Result<Self, String> {
        let set = Self::parse_saved(input)?;
        for (key, source) in &set.sources {
            if matches!(source.kind, SourceKind::Legacy) {
                return Err(format!("sources.{key}.type: unknown source type"));
            }
        }
        for (i, entry) in set.entries.iter().enumerate() {
            for (j, item) in entry.evidence.iter().enumerate() {
                if matches!(item.kind, EvidenceKind::Legacy) {
                    let field = format!("entries[{i}].evidence[{j}].type");
                    return Err(format!("{field}: unknown evidence type"));
                }
            }
        }
        Ok(set)
    }

    /// Read a stored document while tolerating historical category labels.
    pub fn parse_saved(input: &str) -> Result<Self, String> {
        let mut json = serde_json::Deserializer::from_str(input);
        let set: Self = serde_path_to_error::deserialize(&mut json).map_err(|e| e.to_string())?;
        json.end().map_err(|e| e.to_string())?;
        set.validate()?;
        Ok(set)
    }

    fn validate(&self) -> Result<(), String> {
        if self.schema_version != 1 {
            return Err("schema_version: expected 1".into());
        }
        require_key(&self.sources, &self.primary_source, "primary_source")?;
        let mut keys = HashSet::new();
        for (index, entry) in self.entries.iter().enumerate() {
            let path = format!("entries[{index}]");
            if !keys.insert(&entry.key) {
                return Err(format!("{path}.key: duplicate entry key {:?}", entry.key));
            }
            if let (Some(marker), Some(duration)) = (entry.marker_ms, self.duration_ms)
                && marker >= duration
            {
                return Err(format!(
                    "{path}.marker_ms: expected a value below {duration}"
                ));
            }
            if let Selection::Candidate(key) = &entry.selected {
                require_key(&entry.candidates, key, &format!("{path}.selected"))?;
            }
            if entry.evidence.is_empty() {
                return Err(format!("{path}.evidence: provide at least one observation"));
            }
            for (i, evidence) in entry.evidence.iter().enumerate() {
                let field = format!("{path}.evidence[{i}]");
                require_key(&self.sources, &evidence.source, &format!("{field}.source"))?;
                if let Some(key) = &evidence.candidate {
                    require_key(&entry.candidates, key, &format!("{field}.candidate"))?;
                }
            }
        }
        Ok(())
    }
}

fn require_key<T>(map: &BTreeMap<String, T>, key: &str, path: &str) -> Result<(), String> {
    if map.contains_key(key) {
        return Ok(());
    }
    let choices = map.keys().cloned().collect::<Vec<_>>().join(", ");
    Err(format!(
        "{path}: unknown key {key:?}. Available keys: [{choices}]"
    ))
}

//! Versioned JSON input for a DJ set. Keys are local to this document.

use std::collections::{BTreeMap, HashSet};

use schemars::{JsonSchema, schema_for};
use serde::Deserialize;
use uuid::Uuid;

/// The v1 identity uses the same trimmed URL as duplicate detection.
pub fn portable_set_id(source_url: &str) -> String {
    Uuid::new_v5(&Uuid::NAMESPACE_URL, source_url.trim().as_bytes()).to_string()
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetDocument {
    #[schemars(range(min = 1, max = 1))]
    pub schema_version: u32,
    pub title: String,
    #[serde(default)]
    pub artists: Vec<String>,
    pub performed_at: Option<String>,
    pub duration_ms: Option<u64>,
    pub primary_source: String,
    pub sources: BTreeMap<String, Source>,
    pub entries: Vec<Entry>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Source {
    #[serde(rename = "type")]
    pub kind: String,
    pub url: String,
    pub note: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub key: String,
    /// Listening position in the primary recording, not a confirmed start.
    pub marker_ms: Option<u64>,
    pub candidates: BTreeMap<String, Track>,
    /// A candidate key in this entry or explicit null when unresolved.
    pub selected: Selection,
    #[schemars(length(min = 1))]
    pub evidence: Vec<Evidence>,
    pub review: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Selection {
    Candidate(String),
    Unresolved,
}

#[derive(Deserialize, JsonSchema, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Track {
    pub title: String,
    #[serde(default)]
    pub artists: Vec<String>,
    #[serde(default)]
    pub featured_artists: Vec<String>,
    pub version: Option<String>,
    #[serde(default)]
    pub external_ids: BTreeMap<String, String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub source: String,
    #[serde(rename = "type")]
    pub kind: String,
    /// Time on this source's own timeline, if available.
    pub at_ms: Option<u64>,
    pub candidate: Option<String>,
    pub text: Option<String>,
    pub note: Option<String>,
}

impl SetDocument {
    pub fn schema() -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(&schema_for!(Self))
    }

    pub fn parse(input: &str) -> Result<Self, String> {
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

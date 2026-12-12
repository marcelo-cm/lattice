use std::collections::{BTreeMap, BTreeSet};

use crate::taste::Taste;
use crate::track::{Asset, Availability};

use super::{Compatibility, Graph, KeyRelation, Suggestion};

const TARGET_CHOICES: usize = 3;
const TEMPO_TOLERANCE: f64 = 0.04;

impl Graph {
    /// Keep observed choices first. Fill vacancies from compatible eligible recordings.
    pub fn session_choices<'a, 'b>(
        &'a self,
        current: &str,
        played: impl Iterator<Item = &'b str>,
        taste: &Taste,
        available: Option<&BTreeSet<String>>,
        inventory: Option<&'a BTreeMap<String, Asset>>,
        allow_streaming: bool,
    ) -> (Vec<Suggestion<'a>>, Vec<Compatibility<'a>>) {
        let id = self.canonical(current);
        if !self.tracks.get(id).is_some_and(|node| taste.allows(node)) {
            return (Vec::new(), Vec::new());
        }
        let played: BTreeSet<_> = played.map(|id| self.canonical(id)).collect();
        let eligible = |to: &str| {
            !played.contains(to)
                && available.is_none_or(|ids| ids.contains(to))
                && inventory.is_none_or(|assets| {
                    assets.get(to).is_some_and(|asset| {
                        asset.availability == Availability::Local
                            || (allow_streaming && asset.availability == Availability::Streaming)
                    })
                })
        };
        let mut observed = self.suggestions(id, taste).unwrap_or_default();
        observed.retain(|choice| eligible(&choice.track.id));
        let mut compatible = Vec::new();
        if observed.len() >= TARGET_CHOICES {
            return (observed, compatible);
        }
        let Some(assets) = inventory else {
            return (observed, compatible);
        };
        let Some((bpm, _, key)) = assets.get(id).and_then(musical_data) else {
            return (observed, compatible);
        };
        for (to, asset) in assets {
            let Some(track) = self.tracks.get(to) else {
                continue;
            };
            if !eligible(to)
                || !Self::allows_destination(id, track, taste)
                || observed.iter().any(|s| s.track.id == *to)
            {
                continue;
            }
            let Some((tempo, notation, candidate)) = musical_data(asset) else {
                continue;
            };
            let delta = tempo - bpm;
            if delta.abs() > bpm * TEMPO_TOLERANCE {
                continue;
            }
            let relation = match (key.0.abs_diff(candidate.0), key.1 == candidate.1) {
                (0, true) => KeyRelation::Same,
                (0, false) => KeyRelation::Relative,
                (1 | 11, true) => KeyRelation::Adjacent,
                _ => continue,
            };
            compatible.push(Compatibility {
                track,
                bpm: tempo,
                bpm_delta: delta,
                key: notation,
                relation,
                availability: asset.availability,
            });
        }
        // Stable ordering keeps the canonical recording ID as the final tie-breaker.
        compatible.sort_by(|a, b| {
            (a.availability != Availability::Local, a.relation)
                .cmp(&(b.availability != Availability::Local, b.relation))
                .then_with(|| a.bpm_delta.abs().total_cmp(&b.bpm_delta.abs()))
        });
        compatible.truncate(TARGET_CHOICES - observed.len());
        (observed, compatible)
    }
}

fn musical_data(asset: &Asset) -> Option<(f64, &str, (u8, bool))> {
    let bpm = asset
        .bpm
        .filter(|tempo| tempo.is_finite() && *tempo > 0.0)?;
    let notation = asset.key.as_deref()?.trim();
    Some((bpm, notation, wheel(notation)?))
}

// Wheel number and minor mode. Accept Serato's standard notation and Camelot codes.
fn wheel(input: &str) -> Option<(u8, bool)> {
    let text = input.replace('♯', "#").replace('♭', "b");
    if let Some(number) = text.strip_suffix(['A', 'B', 'a', 'b'])
        && let Ok(value @ 1..=12) = number.parse::<u8>()
    {
        return Some((value, text.ends_with(['A', 'a'])));
    }
    let name = text.strip_suffix('M').unwrap_or(&text).to_ascii_lowercase();
    let minor = name.ends_with('m') || name.ends_with("min") || name.ends_with("minor");
    let root = ["minor", "major", "min", "maj", "m"]
        .iter()
        .find_map(|suffix| name.strip_suffix(suffix))
        .unwrap_or(&name)
        .trim();
    let major_number: u8 = match root {
        "b" | "cb" => 1,
        "f#" | "gb" => 2,
        "c#" | "db" => 3,
        "g#" | "ab" => 4,
        "d#" | "eb" => 5,
        "a#" | "bb" => 6,
        "f" | "e#" => 7,
        "c" | "b#" => 8,
        "g" => 9,
        "d" => 10,
        "a" => 11,
        "e" | "fb" => 12,
        _ => return None,
    };
    let number = if minor {
        (major_number + 8) % 12 + 1
    } else {
        major_number
    };
    Some((number, minor))
}

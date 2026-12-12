use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use crate::track::{Node, normalize};

/// Comparable spelling for local and catalog recording reviews.
pub fn compact(text: &str) -> String {
    normalize(text)
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

fn credits(names: &[String]) -> Vec<String> {
    names.iter().map(|name| compact(name)).collect()
}

/// Rank possible duplicates among active nodes. Scores order review, never change bindings.
pub fn recording_pairs(nodes: &[&Node], rejected: &BTreeSet<(String, String)>) -> Vec<Value> {
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    for &node in nodes {
        let track = &node.track;
        let Some(artist) = track.artists.first() else {
            continue;
        };
        let artist = compact(artist);
        let title = compact(&track.title);
        if artist.is_empty() || title.is_empty() {
            continue;
        }
        let version = track.version.as_deref().map(normalize).unwrap_or_default();
        groups
            .entry((artist, version))
            .or_default()
            .push((node, title));
    }

    let mut ranked = Vec::new();
    for group in groups.values_mut() {
        group.sort_by_key(|(node, _)| &node.id);
        for (index, (a, title)) in group.iter().enumerate() {
            for (b, other) in &group[index + 1..] {
                if rejected.contains(&(a.id.clone(), b.id.clone())) {
                    continue;
                }
                let similarity = strsim::normalized_levenshtein(title, other);
                if similarity < 0.8 {
                    continue;
                }
                let mut cautions = Vec::new();
                if title != other {
                    cautions.push("similar_title");
                }
                if credits(&a.track.artists) != credits(&b.track.artists) {
                    cautions.push("different_artist_credits");
                }
                if credits(&a.track.featured_artists) != credits(&b.track.featured_artists) {
                    cautions.push("different_featured_artists");
                }
                let mut shared = Vec::new();
                let mut differing = Vec::new();
                for (provider, id) in &a.track.external_ids {
                    if let Some(other_id) = b.track.external_ids.get(provider) {
                        if id == other_id {
                            shared.push(provider);
                        } else {
                            differing.push(provider);
                        }
                    }
                }
                let priority = if !differing.is_empty() {
                    cautions.push("different_external_ids");
                    0
                } else if !shared.is_empty() {
                    3
                } else if cautions.is_empty() {
                    2
                } else {
                    1
                };
                let result = json!({
                    "first": a, "second": b, "priority": priority,
                    "title_similarity": similarity, "primary_artist_match": true,
                    "shared_ids": shared, "differing_ids": differing, "cautions": cautions
                });
                ranked.push((priority, similarity, &a.id, &b.id, result));
            }
        }
    }
    ranked.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| b.1.total_cmp(&a.1))
            .then_with(|| (a.2, a.3).cmp(&(b.2, b.3)))
    });
    ranked.into_iter().map(|row| row.4).collect()
}

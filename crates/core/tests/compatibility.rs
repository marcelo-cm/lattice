use std::collections::BTreeMap;

use lattice_core::graph::{Direction, Graph, KeyRelation};
use lattice_core::set::SetDocument;
use lattice_core::taste::{Rating, Taste};
use lattice_core::track::{Asset, Availability, Track};
use serde_json::json;

#[test]
fn compatible_tracks_fill_vacancies_without_changing_observations() -> Result<(), String> {
    let entries = ["now", "observed"].map(|key| {
        json!({
            "key":key, "selected":"song", "candidates":{"song":{"title":key}},
            "evidence":[{"type":"tracklist","source":"list"}]
        })
    });
    let set = SetDocument::parse(
        &json!({
            "schema_version":1,"title":"Practice","primary_source":"list",
            "sources":{"list":{"type":"tracklist","url":"https://example.org/set"}},
            "entries":entries
        })
        .to_string(),
    )?;
    let mut graph = Graph::default();
    let bindings = ["now", "observed"].map(|id| ((id.into(), "song".into()), id.into()));
    graph.add_set(set, BTreeMap::from(bindings))?;
    let mut inventory = BTreeMap::new();
    for (id, bpm, key, availability) in [
        ("now", 125.0, "C#m", Availability::Local),
        ("observed", 125.0, "12A", Availability::Local),
        ("same", 130.0, "D♭ minor", Availability::Local),
        ("relative", 124.0, "E", Availability::Local),
        ("adjacent", 125.0, "1A", Availability::Local),
        ("stream", 125.0, "12A", Availability::Streaming),
        ("blocked", 125.0, "12A", Availability::Local),
        ("fast", 130.1, "12A", Availability::Local),
        ("wrong", 125.0, "5A", Availability::Local),
        ("missing", 125.0, "12A", Availability::Missing),
        ("unknown", 125.0, "?", Availability::Local),
    ] {
        let track: Track = serde_json::from_value(json!({"title":id,"artists":[id]}))
            .map_err(|e| e.to_string())?;
        graph.add_standalone(id.into(), track);
        inventory.insert(
            id.into(),
            Asset {
                bpm: Some(bpm),
                key: Some(key.into()),
                availability,
            },
        );
    }
    let mut taste = Taste::default();
    taste.blocked_artists.insert("blocked".into());
    let (seen, choices) = graph.session_choices(
        "now",
        std::iter::empty(),
        &taste,
        None,
        Some(&inventory),
        false,
    );
    assert_eq!(seen.len(), 1);
    assert_eq!(choices.len(), 2);
    assert_eq!(choices[0].relation, KeyRelation::Same);
    assert_eq!(choices[0].track.id, "same");
    assert_eq!(choices[1].relation, KeyRelation::Relative);
    taste.ratings.insert("relative".into(), Rating::Dislike);
    let (seen, choices) = graph.session_choices(
        "now",
        ["observed", "same"].into_iter(),
        &taste,
        None,
        Some(&inventory),
        true,
    );
    assert!(seen.is_empty());
    assert_eq!(choices.len(), 2);
    assert_eq!(choices[0].relation, KeyRelation::Adjacent);
    assert_eq!(choices[1].track.id, "stream");
    assert_eq!(
        graph
            .transitions("now", Direction::From)
            .ok_or("missing track")?
            .len(),
        1
    );
    Ok(())
}

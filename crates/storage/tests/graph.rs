use std::path::Path;

use anyhow::{Context, Result};
use lattice_core::graph::Direction;
use lattice_core::taste::Rating;
use lattice_storage::Library;
use serde_json::{Value, json};

fn entry(key: &str, title: &str) -> Value {
    json!({
        "key": key,
        "selected": "mix",
        "candidates": {"mix": {"artists": ["Artist"], "title": title}},
        "evidence": [{"type": "tracklist", "source": "list"}]
    })
}

#[test]
fn filling_a_gap_restores_both_neighbors_and_is_reversible() -> Result<()> {
    let mut library = Library::open(Path::new(":memory:"))?;
    let mut gap = entry("b", "B");
    gap["selected"] = Value::Null;
    let raw = json!({
        "schema_version":1,"title":"Practice","primary_source":"list",
        "sources":{"list":{"type":"tracklist","url":"https://example.org/gap"}},
        "entries":[entry("a","A"),gap,entry("c","C")]
    })
    .to_string();
    library.import(&raw)?;
    assert_eq!(library.entries(true)?[0]["selected_neighbors"], 2);
    assert!(library.resolve_entry(1, "b", "unknown", "review").is_err());
    let result = library.resolve_entry(1, "b", "mix", "checked the listing")?;
    assert!(library.resolve_entry(1, "b", "mix", "repeat").is_err());
    assert_eq!(library.inspect("1")?, raw);
    let graph = library.graph()?;
    let id = &graph.resolve("B")[0].id;
    for dir in [Direction::From, Direction::To] {
        assert_eq!(graph.transitions(id, dir).context("missing B")?.len(), 1);
    }
    library.undo_entry(result["decision_id"].as_i64().context("decision ID")?)?;
    assert!(library.graph()?.resolve("B").is_empty());
    let detail = library.inspect_entry(1, "b")?;
    assert!(detail["entry"]["selected"].is_null());
    assert!(detail["history"][0]["undone_at"].is_string());
    Ok(())
}

#[test]
fn preview_merge_and_undo_preserve_evidence_and_preferences() -> Result<()> {
    let mut library = Library::open(Path::new(":memory:"))?;
    for (name, tracks) in [("first", ["A", "X", "C"]), ("second", ["B", "Y", "C"])] {
        let set = json!({
            "schema_version":1,"title":name,"primary_source":"list",
            "sources":{"list":{"type":"tracklist","url":format!("https://example.org/{name}")}},
            "entries": tracks.map(|t|entry(t,t))
        });
        library.import(&set.to_string())?;
    }
    let raw = library.inspect("1")?;
    let graph = library.graph()?;
    let x = &graph.resolve("X")[0].id;
    let y = &graph.resolve("Y")[0].id;
    let c = &graph.resolve("C")[0].id;
    library.note_move(x, c, "loop intro")?;
    library.note_move(y, c, "cut")?;
    assert!(library.merge(x, y, "check").is_err());
    library.clear_move(y, c)?;
    let preview = library.preview_merge(x, y)?;
    assert_eq!(preview["pairs"]["after"], 3);
    assert!(library.identity_history()?.is_empty());
    let result = library.merge(x, y, "same edit")?;
    let merged = library.graph()?;
    assert_eq!(merged.resolve(x)[0].id, *y);
    let edges = merged.transitions(x, Direction::From).context("redirect")?;
    assert_eq!(edges[0].count, 2);
    assert_eq!(edges[0].stats.imported.rate, Some(1.0));
    assert_eq!(
        library
            .taste()?
            .preference(y, c)
            .context("projected")?
            .note
            .as_deref(),
        Some("loop intro")
    );
    assert!(library.merge(y, x, "cycle").is_err());
    library.undo_identity(
        result["decision_id"].as_i64().context("id")?,
        "different ending",
    )?;
    assert_eq!(library.graph()?.search("").len(), 5);
    assert!(library.taste()?.preference(x, c).is_some());
    assert!(library.taste()?.preference(y, c).is_none());
    assert_eq!(library.inspect("1")?, raw);
    Ok(())
}

#[test]
fn repeated_sequences_keep_both_sources_without_crossing_gaps_or_sets() -> Result<()> {
    let mut library = Library::open(Path::new(":memory:"))?;
    let mut gap = entry("gap", "Unconfirmed");
    gap["selected"] = Value::Null;
    let mut remix = entry("remix", "A");
    remix["candidates"]["mix"]["version"] = json!("Club edit");
    let mut set = json!({
        "schema_version": 1,
        "title": "Practice",
        "primary_source": "list",
        "sources": {"list": {"type": "tracklist", "url": "https://example.org/1"}},
        "entries": [entry("a", "A"), entry("b", "B"), gap, remix]
    });
    library.import(&set.to_string())?;
    set["sources"]["list"]["url"] = json!("https://example.org/2");
    set["entries"] = json!([entry("x", " a "), entry("y", "B")]);
    library.import(&set.to_string())?;

    let graph = library.graph()?;
    let tracks = graph.search("");
    assert_eq!(tracks.len(), 3);
    let b = tracks.iter().find(|n| n.track.title == "B").context("B")?;
    let incoming = graph.transitions(&b.id, Direction::To).context("B")?;
    assert_eq!(incoming.len(), 1);
    let edge = &incoming[0];
    let view = graph.neighborhood(&b.id, 1).context("neighborhood")?;
    assert_eq!(view.nodes.len(), 2);
    assert_eq!(view.edges.len(), 1);
    assert_eq!(view.edges[0].from, edge.from.id);
    assert_eq!(view.edges[0].to, b.id);
    assert_eq!(edge.count, 2);
    assert_ne!(edge.observations[0].set_id, edge.observations[1].set_id);
    for track in &tracks {
        let outgoing = graph
            .transitions(&track.id, Direction::From)
            .context("track")?;
        if track.id == edge.from.id {
            assert_eq!(outgoing.len(), 1);
            assert_eq!(outgoing[0].to.id, b.id);
        } else {
            assert!(outgoing.is_empty());
        }
    }
    Ok(())
}

#[test]
fn personal_rates_use_known_followups_and_keep_imported_history_separate() -> Result<()> {
    let mut library = Library::open(Path::new(":memory:"))?;
    let mut set = json!({
        "schema_version": 1,
        "title": "Reference",
        "performed_at": "2025-11-01T01:00:00Z",
        "artists": ["DJ One"],
        "primary_source": "list",
        "sources": {"list": {"type": "tracklist", "url": "https://example.org/set"}},
        "entries": [entry("a", "A"), entry("b", "B")]
    });
    library.import(&set.to_string())?;
    set["origin"] = json!("personal");
    set["artists"] = json!(["DJ Two"]);
    set["performed_at"] = json!("2026-02-01T23:30:00-08:00");
    set["sources"]["list"]["url"] = json!("https://example.org/practice");
    set["entries"] = json!([
        entry("a", "A"),
        entry("b", "B"),
        entry("c", "A"),
        entry("d", "C"),
        entry("e", "A")
    ]);
    library.import(&set.to_string())?;
    let graph = library.graph()?;
    let b = graph.resolve("B")[0];
    let incoming = graph.transitions(&b.id, Direction::To).context("B")?;
    let stats = &incoming[0].stats;
    assert_eq!(stats.distinct_sets, 2);
    assert_eq!(stats.distinct_credits, 2);
    assert_eq!(stats.personal.count, 1);
    assert_eq!(stats.personal.followups, 2);
    assert_eq!(stats.personal.rate, Some(0.5));
    assert_eq!(stats.personal.latest_date.as_deref(), Some("2026-02-01"));
    assert_eq!(stats.imported.rate, Some(1.0));
    assert_eq!(stats.imported.latest_date.as_deref(), Some("2025-11-01"));
    let outgoing = graph.transitions(&b.id, Direction::From).context("B")?;
    assert!(outgoing[0].stats.imported.rate.is_none());
    Ok(())
}

#[test]
fn feedback_ranks_only_the_observed_direction() -> Result<()> {
    let mut library = Library::open(Path::new(":memory:"))?;
    let set = json!({
        "schema_version": 1,
        "title": "Practice",
        "primary_source": "list",
        "sources": {"list": {"type": "tracklist", "url": "https://example.org/set"}},
        "entries": [entry("a", "A"), entry("b", "B"), entry("c", "A"),
                    entry("d", "C"), entry("e", "A"), entry("f", "B")]
    });
    library.import(&set.to_string())?;
    let graph = library.graph()?;
    let a = &graph.resolve("A")[0].id;
    let b = &graph.resolve("B")[0].id;
    let c = &graph.resolve("C")[0].id;
    library.rate(b, Some(Rating::Like))?;
    library.note_move(a, c, "Loop intro")?;
    let choices = graph.suggestions(a, &library.taste()?).context("A")?;
    assert_eq!(choices[0].weight.total, 7);
    assert_eq!(choices[1].weight.total, 1);
    library.rate_move(a, c, Rating::Like)?;
    let choices = graph.suggestions(a, &library.taste()?).context("A")?;
    assert_eq!(choices[0].track.id, *c);
    assert_eq!(choices[0].weight.total, 11);
    assert_eq!(choices[0].note.as_deref(), Some("Loop intro"));
    library.rate_move(a, c, Rating::Dislike)?;
    let taste = library.taste()?;
    assert_eq!(graph.suggestions(a, &taste).context("A")?.len(), 1);
    assert_eq!(graph.suggestions(c, &taste).context("C")?[0].track.id, *a);
    let mut personal = library.graph()?;
    personal.apply_taste(&taste);
    assert!(personal.shortest_path(a, c).is_none());
    assert!(personal.shortest_path(c, a).is_some());
    library.clear_move(a, c)?;
    let choices = graph.suggestions(a, &library.taste()?).context("A")?;
    assert_eq!(choices[1].weight.total, 1);
    assert!(choices[1].note.is_none());
    Ok(())
}

#[test]
fn shortest_path_follows_directed_links_across_sets() -> Result<()> {
    let mut library = Library::open(Path::new(":memory:"))?;
    for (id, titles) in [("1", "ABCD"), ("2", "ACE")] {
        let entries: Vec<_> = titles
            .chars()
            .map(|c| entry(&c.to_string(), &c.to_string()))
            .collect();
        let set = json!({
            "schema_version": 1,
            "title": "Practice",
            "primary_source": "list",
            "sources": {"list": {"type": "tracklist", "url": format!("https://example.org/{id}")}},
            "entries": entries
        });
        library.import(&set.to_string())?;
    }
    let graph = library.graph()?;
    let a = graph.resolve("A")[0];
    let d = graph.resolve("D")[0];
    let path = graph.shortest_path(&a.id, &d.id).context("A to D")?;
    assert_eq!(path.edges.len(), 2);
    assert_eq!(path.nodes[1].track.title, "C");
    let b = graph.resolve("B")[0];
    let c = graph.resolve("C")[0];
    library.rate(&b.id, Some(Rating::Dislike))?;
    let choices = graph.suggestions(&a.id, &library.taste()?).context("A")?;
    assert_eq!(choices.len(), 1);
    assert_eq!(choices[0].track.id, c.id);
    library.rate(&b.id, Some(Rating::Like))?;
    let choices = graph.suggestions(&a.id, &library.taste()?).context("A")?;
    assert_eq!(choices.len(), 2);
    assert!(choices[0].liked);
    assert_eq!(choices[0].track.id, b.id);
    let first = &path.edges[0].observations[0];
    let second = &path.edges[1].observations[0];
    assert_eq!(choices[0].observations[0].set_id, second.set_id);
    assert_eq!(first.source_url, "https://example.org/2");
    assert_eq!(second.source_url, "https://example.org/1");
    assert!(graph.shortest_path(&d.id, &a.id).is_none());
    Ok(())
}

#[test]
fn blocking_a_featured_artist_breaks_paths_even_on_liked_tracks() -> Result<()> {
    let mut library = Library::open(Path::new(":memory:"))?;
    library.set_artist_block("  guest  DJ ", true)?;
    let mut middle = entry("b", "B");
    middle["candidates"]["mix"]["featured_artists"] = json!(["Guest DJ"]);
    let set = json!({
        "schema_version": 1,
        "title": "Practice",
        "primary_source": "list",
        "sources": {"list": {"type": "tracklist", "url": "https://example.org/set"}},
        "entries": [entry("a", "A"), middle, entry("c", "C")]
    });
    library.import(&set.to_string())?;
    let history = library.graph()?;
    let a = &history.resolve("A")[0].id;
    let b = &history.resolve("B")[0].id;
    let c = &history.resolve("C")[0].id;
    library.rate(b, Some(Rating::Like))?;
    let mut personal = library.graph()?;
    personal.apply_taste(&library.taste()?);
    assert!(personal.shortest_path(a, c).is_none());
    assert_eq!(personal.search("").len(), 2);
    assert!(history.shortest_path(a, c).is_some());
    library.set_artist_block("Guest DJ", false)?;
    assert!(library.taste()?.allows(history.resolve("B")[0]));
    Ok(())
}

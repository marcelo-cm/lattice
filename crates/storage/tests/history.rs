use std::path::Path;

use anyhow::{Context, Result};
use lattice_core::session::SetId;
use lattice_core::set::SetDocument;
use lattice_core::track::new_recording_id;
use lattice_storage::{Import, Library, SeratoObserver};
use rusqlite::Connection;
use serde_json::json;

#[test]
fn observe_provisionally_then_import_the_closed_performance_once() -> Result<()> {
    let mut library = Library::open(Path::new(":memory:"))?;
    let entries = ["A", "B"].map(|key| {
        json!({
            "key": key, "selected": "mix",
            "candidates": {"mix": {"title": key, "artists": ["Example DJ", "Guest"]}},
            "evidence": [{"type": "tracklist", "source": "list"}]
        })
    });
    let source = json!({
        "schema_version": 1, "title": "Practice", "primary_source": "list",
        "sources": {"list": {"type": "tracklist", "url": "https://example.org/practice"}},
        "entries": entries
    });
    library.import(&source.to_string())?;
    let path = std::env::temp_dir().join(new_recording_id());
    let db = Connection::open(&path)?;
    db.execute_batch(
        "CREATE VIEW serato_db AS SELECT X'00112233445566778899AABBCCDDEEFF' AS uuid;
         CREATE TABLE history_session(id INTEGER PRIMARY KEY, start_time INTEGER, end_time INTEGER);
         CREATE TABLE history_entry(
             id INTEGER PRIMARY KEY, session_id INTEGER, name TEXT, artist TEXT, remixer TEXT,
             deck TEXT, start_time INTEGER, end_time INTEGER, played INTEGER, needs_processing INTEGER
         );
         INSERT INTO history_session VALUES (7,1700000000,-1);
         INSERT INTO history_entry VALUES
             (1,7,'A','Example DJ, Guest','','1',1700000000,1700000100,1,0),
             (2,7,'Cue','Example DJ','','2',1700000010,1700000020,0,0),
             (3,7,'B','Example DJ, Guest','','2',1700000090,1700000200,1,0),
             (4,7,'','','','1',1700000190,1700000300,1,0),
             (5,7,'A (feat. GUEST)','Example DJ, Guest','','2',1700000290,-1,1,0);",
    )?;
    assert!(library.import_history(&path, 7).is_err());
    for _ in 0..2 {
        let frame = library.observe_serato(&path)?.context("missing frame")?;
        assert_eq!((frame.session_id, frame.entry_id), (7, 5));
        assert_eq!(frame.events.len(), 4);
        assert!(frame.events[2].play().is_none());
        assert_eq!(
            frame.events[3].play().context("missing repeat")?.1.title,
            "A"
        );
    }
    assert_eq!(library.list()?.len(), 1);
    // Deck 1 was loaded first, then became audible after deck 2.
    let mut watcher = SeratoObserver::default();
    db.execute_batch(
        "UPDATE history_entry SET played=0,end_time=-1 WHERE id=1;
         UPDATE history_entry SET played=0 WHERE id IN (3,4);",
    )?;
    let mut first = watcher.poll(&library, &path)?.context("deck 2")?;
    first.focus_deck("1");
    assert_eq!(watcher.decks()[0].as_deref(), Some("A"));
    assert_eq!(first.events.len(), 1);
    assert_eq!(first.entry_id, 5);
    let draft = Library::serato_practice(&path, 7, 5, 5)?;
    assert_eq!(draft["entries"][0]["key"], "history-5");
    assert_eq!(library.list()?.len(), 1);
    assert!(Library::serato_practice(&path, 7, 1, 5).is_err());
    db.execute("UPDATE history_entry SET played=1 WHERE id=1", [])?;
    let mut next = watcher.poll(&library, &path)?.context("deck 1")?;
    assert_eq!(next.entry_id, 1);
    assert_eq!(next.events.len(), 2);
    let capture = next.practice(&path, first.entry_id)?;
    assert_eq!(capture["entries"][0]["key"], "history-5");
    assert_eq!(capture["entries"][1]["key"], "history-1");
    assert_eq!(library.list()?.len(), 1);
    db.execute(
        "UPDATE history_entry SET end_time=1700000390 WHERE id=5",
        [],
    )?;
    next.focus_deck("2");
    assert_eq!(next.entry_id, 5);
    assert_eq!(next.deck, "2");
    assert_eq!(next.events[1].play().context("focused play")?.1.title, "A");
    let mut remaining = watcher
        .poll(&library, &path)?
        .context("deck 1 still open")?;
    remaining.focus_deck("2");
    assert_eq!(remaining.entry_id, 1);
    db.execute_batch(
        "UPDATE history_entry SET end_time=1700000100 WHERE id=1;
         UPDATE history_entry SET played=1 WHERE id IN (3,4);
         UPDATE history_entry SET end_time=-1 WHERE id=5;",
    )?;
    for title in [
        "A (feat. Other)",
        "A (feat. Guest) [Remix]",
        "A (feat. Example DJ)",
    ] {
        db.execute("UPDATE history_entry SET name=?1 WHERE id=5", [title])?;
        let frame = library.observe_serato(&path)?.context("missing frame")?;
        assert_eq!(frame.title, title);
        assert!(frame.events[3].play().is_none());
    }
    db.execute_batch(
        "ALTER TABLE history_entry ADD COLUMN asset_id INTEGER;
         ALTER TABLE history_entry ADD COLUMN portable_id TEXT;
         UPDATE history_entry SET name='New featuring guest',asset_id=42,
            portable_id='streaming://new',needs_processing=1 WHERE id=5;
         CREATE TABLE asset AS SELECT asset_id AS id,portable_id,name,artist,remixer,
            125.0 AS bpm,'Cm' AS key,'audio' AS type,0 AS is_missing,0 AS is_corrupt,
            0 AS is_stale FROM history_entry WHERE id=5;",
    )?;
    let live = library.observe_serato(&path)?.context("linked asset")?;
    let (id, track) = live.events[3].play().context("temporary play")?;
    assert!(id.0.starts_with("serato:"));
    assert_eq!(track.title, "New");
    assert_eq!(track.featured_artists, ["Guest"]);
    db.execute("UPDATE asset SET portable_id='streaming://other'", [])?;
    let missing = library.observe_serato(&path)?.context("changed asset")?;
    assert!(missing.events[3].play().is_none());
    db.execute_batch(
        "UPDATE history_entry SET name='A (feat. Guest)',needs_processing=0,end_time=1700000400 WHERE id=5;
         UPDATE history_session SET end_time=1700000400 WHERE id=7;",
    )?;
    drop(db);
    let Import::Added(id, _) = library.import_history(&path, 7)? else {
        anyhow::bail!("expected a new performance");
    };
    let mut replay = library.replay(SetId(id))?;
    assert_eq!(replay.total(), 4);
    assert!(replay.seek(3));
    assert!(replay.focus().0.is_none());
    assert!(replay.advance());
    assert!(replay.focus().1.is_none());
    assert!(matches!(library.import_history(&path, 7)?, Import::Existing(same, _) if same == id));
    assert_eq!(library.list()?.len(), 2);
    let draft = Library::serato_practice(&path, 7, 1, 5)?.to_string();
    let mut practice = Library::open(Path::new(":memory:"))?;
    assert!(practice.keep_practice(&draft, &[0, 1].into()).is_err());
    assert!(practice.list()?.is_empty());
    assert_eq!(practice.keep_practice(&draft, &[0].into())?, 1);
    assert_eq!(practice.keep_practice(&draft, &[0].into())?, 0);
    assert!(practice.import(&draft).is_err());
    assert!(practice.import_history(&path, 7).is_err());
    assert_eq!(library.keep_practice(&draft, &[0].into())?, 0);
    assert!(library.import(&draft).is_err());
    assert_eq!(practice.list()?.len(), 1);
    // Resolve a gap after saving the source. Review must follow its binding and undo.
    let mut corrected = Library::open(Path::new(":memory:"))?;
    let mut incomplete = Library::serato_history(&path, Some(7))?;
    incomplete["entries"][1]["selected"] = serde_json::Value::Null;
    let Import::Added(set_id, _) = corrected.import(&incomplete.to_string())? else {
        anyhow::bail!("expected a new history");
    };
    let review = SetDocument::parse(&draft).map_err(anyhow::Error::msg)?;
    assert!(!corrected.practice_groups(&review)?[0].saved);
    let decision = corrected.resolve_entry(set_id, "history-3", "played", "verified")?;
    assert!(corrected.practice_groups(&review)?[0].saved);
    corrected.undo_entry(decision["decision_id"].as_i64().context("decision ID")?)?;
    assert!(!corrected.practice_groups(&review)?[0].saved);
    let mut repeated: serde_json::Value = serde_json::from_str(&draft)?;
    let original = repeated["entries"].take();
    let mut a = original[0].clone();
    let mut b = original[1].clone();
    a["key"] = json!("history-8");
    b["key"] = json!("history-9");
    repeated["entries"] = json!([a, b]);
    assert_eq!(
        practice.keep_practice(&repeated.to_string(), &[0].into())?,
        0
    );
    repeated["sources"]["serato"]["url"] = json!("serato://example/history/8/practice/1-9");
    repeated["entries"] = json!([original[0], original[1], a, b]);
    assert!(practice.import(&repeated.to_string()).is_err());
    assert_eq!(
        practice.keep_practice(&repeated.to_string(), &[0, 1, 2].into())?,
        2
    );
    std::fs::remove_file(path)?;
    Ok(())
}

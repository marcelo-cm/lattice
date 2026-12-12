use std::path::Path;

use anyhow::{Context, Result};
use lattice_core::session::SetId;
use lattice_core::track::new_recording_id;
use lattice_storage::{Import, Library};
use rusqlite::Connection;
use serde_json::json;

#[test]
fn observe_provisionally_then_import_the_closed_performance_once() -> Result<()> {
    let mut library = Library::open(Path::new(":memory:"))?;
    let entries = ["A", "B"].map(|key| {
        json!({
            "key": key, "selected": "mix",
            "candidates": {"mix": {"title": key, "artists": ["Example DJ"]}},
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
             (1,7,'A','Example DJ','','1',1700000000,1700000100,1,0),
             (2,7,'Cue','Example DJ','','2',1700000010,1700000020,0,0),
             (3,7,'B','Example DJ','','2',1700000090,1700000200,1,0),
             (4,7,'','','','1',1700000190,1700000300,1,0),
             (5,7,'A','Example DJ','','2',1700000290,-1,1,0);",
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
    db.execute_batch(
        "UPDATE history_entry SET end_time=1700000400 WHERE id=5;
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
    std::fs::remove_file(path)?;
    Ok(())
}

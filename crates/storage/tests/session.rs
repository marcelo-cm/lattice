use anyhow::{Context, Result};
use lattice_core::graph::Direction;
use lattice_storage::Library;
use serde_json::json;

#[test]
fn only_personal_close_contributes_confirmed_neighbors() -> Result<()> {
    let path = std::env::temp_dir().join(lattice_core::track::new_recording_id());
    let mut library = Library::open(&path)?;
    let entries = ["A", "B"].map(|key| {
        json!({
            "key": key, "selected": "mix",
            "candidates": {"mix": {"title": key, "artists": []}},
            "evidence": [{"type": "tracklist", "source": "list"}]
        })
    });
    let raw = json!({
        "schema_version":1,"title":"Source","primary_source":"list",
        "sources":{"list":{"type":"tracklist","url":"https://example.org/set"}},
        "entries": entries
    });
    library.import(&raw.to_string())?;
    let graph = library.graph()?;
    let a = graph.resolve("A")[0];
    let b = graph.resolve("B")[0];

    library.start_session()?;
    assert!(library.start_session().is_err());
    library.advance_session(Some(a), Some(1))?;
    library.advance_session(Some(b), Some(2))?;
    assert!(library.end_session(false)?.set_id.is_none());
    assert_eq!(library.list()?.len(), 1);

    library.start_session()?;
    library.advance_session(Some(a), None)?;
    library.advance_session(None, None)?;
    library.advance_session(Some(b), None)?;
    let open = library.session_status(None)?;
    assert_eq!(open.observation_count(), 0);
    assert!(open.focus().1.is_none());
    library.undo_session_step()?;
    library.advance_session(Some(a), None)?;
    library.advance_session(Some(b), None)?;
    let closed = library.end_session(true)?;
    assert_eq!((closed.play_count(), closed.observation_count()), (3, 1));
    let mut replay = library.replay(closed.set_id.context("missing personal set")?)?;
    assert_eq!(replay.total(), 4);
    assert!(replay.advance());
    assert!(replay.focus().0.is_none());
    assert!(replay.advance());
    assert!(replay.focus().1.is_none());
    assert!(replay.advance());
    assert!(replay.focus().1.is_some());
    assert!(!replay.advance());
    assert!(replay.seek(4));
    assert!(replay.focus().1.is_none());
    assert!(!replay.seek(0));
    assert_eq!(replay.position(), 4);
    assert!(replay.seek(1));
    assert_eq!(replay.position(), 1);
    assert!(library.end_session(true).is_err());
    assert_eq!(library.list()?.len(), 2);
    let graph = library.graph()?;
    let moves = graph
        .transitions(&a.id, Direction::From)
        .context("missing track")?;
    assert_eq!(moves.len(), 1);
    assert_eq!(moves[0].stats.personal.count, 1);
    assert_eq!(moves[0].stats.imported.count, 1);
    assert_eq!(graph.search("").len(), 2);
    assert_eq!(Library::doctor(&path).errors(), 0);
    drop(library);
    let db = rusqlite::Connection::open(&path)?;
    db.execute_batch(
        "DROP TABLE catalog_members;
         DROP TABLE catalog_crates;
         DROP TABLE catalog_assets;
         DROP TABLE catalog_sync;
         DROP TABLE pool_tracks;
         CREATE TABLE legacy AS SELECT * FROM session_steps;
         DROP TABLE session_steps;
         ALTER TABLE legacy RENAME TO session_steps;
         PRAGMA user_version=7;",
    )?;
    drop(db);
    let migrated = Library::open(&path)?;
    assert_eq!(migrated.session_status(None)?.play_count(), 3);
    assert_eq!(Library::doctor(&path).errors(), 0);
    let db = rusqlite::Connection::open(&path)?;
    db.execute(
        "UPDATE session_steps SET undone_at=NULL WHERE undone_at IS NOT NULL",
        [],
    )?;
    drop(db);
    let audit = Library::doctor(&path);
    assert!(
        audit
            .findings
            .iter()
            .any(|finding| finding.code == "SES001")
    );
    drop(migrated);
    std::fs::remove_file(path)?;
    Ok(())
}

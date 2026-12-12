use std::path::Path;

use anyhow::Result;
use lattice_core::track::new_recording_id;
use lattice_storage::{Import, Library};
use rusqlite::Connection;
use serde_json::json;

#[test]
fn migration_freezes_old_ids_and_new_imports_reuse_bindings() -> Result<()> {
    let path = std::env::temp_dir().join(format!("{}.sqlite3", new_recording_id()));
    let mut set = json!({
        "schema_version": 1, "title": "Practice", "primary_source": "list",
        "sources": {"list": {"type": "tracklist", "url": "https://example.org/one"}},
        "entries": [{
            "key": "intro", "selected": "mix",
            "candidates": {"mix": {"title": "Pulse", "artists": ["DJ"]}},
            "evidence": [{"source": "list", "type": "tracklist"}]
        }]
    });
    let db = Connection::open(&path)?;
    db.execute_batch(
        "CREATE TABLE sets (id INTEGER PRIMARY KEY, source_url TEXT UNIQUE, document TEXT, portable_id TEXT UNIQUE);
         CREATE TABLE track_ratings (track_id TEXT PRIMARY KEY, liked INTEGER);
         CREATE TABLE blocked_artists (name TEXT PRIMARY KEY);
         CREATE TABLE transition_preferences (from_id TEXT, to_id TEXT, liked INTEGER, note TEXT);",
    )?;
    db.execute(
        "INSERT INTO sets VALUES (1, 'https://example.org/one', ?1, ?2)",
        [
            set.to_string(),
            lattice_core::set::portable_set_id("https://example.org/one"),
        ],
    )?;
    db.execute_batch("PRAGMA user_version = 3; INSERT INTO track_ratings VALUES ('missing', 1);")?;
    assert!(Library::open(&path).is_err());
    let version: i64 = db.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    assert_eq!(version, 3);
    let expected = lattice_core::track::match_key_v1(
        &serde_json::from_value(set["entries"][0]["candidates"]["mix"].clone())?,
        &lattice_core::set::portable_set_id("https://example.org/one"),
        "intro",
    )?;
    db.execute("UPDATE track_ratings SET track_id = ?1", [&expected])?;
    let mut library = Library::open(&path)?;
    let original = library.graph()?.resolve("Pulse")[0].id.clone();
    assert_eq!(original, expected);
    assert!(library.taste()?.ratings.contains_key(&original));
    set["sources"]["list"]["url"] = json!("https://example.org/two");
    library.import(&set.to_string())?;
    assert_eq!(library.graph()?.resolve("Pulse")[0].occurrences, 2);
    set["sources"]["list"]["url"] = json!("https://example.org/three");
    set["entries"][0]["candidates"]["mix"]["title"] = json!("Echo");
    library.import(&set.to_string())?;
    let fresh = library.graph()?.resolve("Echo")[0].id.clone();
    assert_eq!(fresh.as_bytes()[14], b'4');
    assert!(
        library
            .rate("missing", Some(lattice_core::taste::Rating::Like))
            .is_err()
    );
    drop(library);
    // Simulate a changed matching rule without altering any source documents.
    db.execute(
        "UPDATE recordings SET match_key_v1 = 'changed' WHERE id = ?1",
        [&fresh],
    )?;
    let reopened = Library::open(&path)?;
    assert_eq!(reopened.graph()?.resolve("Echo")[0].id, fresh);
    assert_eq!(reopened.graph()?.resolve("Pulse")[0].id, original);
    drop(reopened);
    drop(db);
    std::fs::remove_file(path)?;
    Ok(())
}

#[test]
fn repeated_import_preserves_the_first_document() -> Result<()> {
    let mut library = Library::open(Path::new(":memory:"))?;
    let mut set = json!({
        "schema_version": 1,
        "title": "Practice",
        "primary_source": "list",
        "sources": {"list": {"type": "tracklist", "url": "https://example.org/set"}},
        "entries": [{
            "key": "gap",
            "candidates": {},
            "selected": null,
            "evidence": [{"source": "list", "type": "tracklist"}]
        }]
    });
    let original = serde_json::to_string_pretty(&set)?;
    let Import::Added(id, uuid) = library.import(&original)? else {
        anyhow::bail!("first import should create a set");
    };
    assert_eq!(uuid, "053db0a0-099a-5ea0-9185-97699b6f3a41");
    let repeated = library.import(&set.to_string())?;
    assert!(matches!(repeated, Import::Existing(saved, key) if saved == id && key == uuid));

    set["title"] = json!("Revision");
    assert!(library.import(&set.to_string()).is_err());
    assert_eq!(library.list()?.len(), 1);
    assert_eq!(library.inspect(&id.to_string())?, original);
    assert_eq!(library.inspect(&uuid)?, original);
    Ok(())
}

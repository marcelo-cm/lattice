use std::path::Path;

use anyhow::{Context, Result};
use lattice_core::track::{Availability, new_recording_id};
use lattice_storage::Library;
use rusqlite::Connection;

#[test]
fn sync_enriches_only_selected_or_confirmed_recordings() -> Result<()> {
    let dir = std::env::temp_dir().join(new_recording_id());
    std::fs::create_dir(&dir)?;
    let source = dir.join("master.sqlite");
    let file = dir.join("intro.mp3");
    std::fs::write(&file, b"synthetic local file")?;
    let db = Connection::open(&source)?;
    db.execute_batch(
        "CREATE TABLE location(id INTEGER PRIMARY KEY, path TEXT);
         INSERT INTO location VALUES (1,NULL),(2,NULL);
         CREATE TABLE asset(
             id INTEGER PRIMARY KEY, location_id INTEGER, portable_id TEXT, name TEXT,
             artist TEXT DEFAULT 'Example DJ', remixer TEXT DEFAULT '', type TEXT DEFAULT 'audio',
             bpm REAL DEFAULT 124, key TEXT DEFAULT 'Am', is_missing INTEGER DEFAULT 0,
             is_stale INTEGER DEFAULT 0, is_corrupt INTEGER DEFAULT 0
         );
         INSERT INTO asset(id,location_id,portable_id,name) VALUES
             (1,2,'streaming://spotify/intro','Intro'),
             (2,2,'streaming://spotify/outro','Outro');
         CREATE TABLE container(id INTEGER PRIMARY KEY, name TEXT, type INTEGER);
         CREATE TABLE location_container(id INTEGER PRIMARY KEY, container_id INTEGER);
         CREATE TABLE container_asset(location_container_id INTEGER, asset_id INTEGER);
         INSERT INTO container VALUES (10,'Practice',1);
         INSERT INTO location_container VALUES (20,10);
         INSERT INTO container_asset VALUES (20,3);",
    )?;
    db.execute(
        "INSERT INTO asset(id,location_id,portable_id,name) VALUES (3,1,?1,'Intro')",
        [file.to_string_lossy().trim_start_matches('/')],
    )?;
    drop(db);
    let original = std::fs::read(&source)?;
    let mut library = Library::open(Path::new(":memory:"))?;
    library.sync_serato(&source)?;
    assert!(library.inventory()?.context("missing snapshot")?.is_empty());
    library.import_crate(10)?;
    let graph = library.graph()?;
    let intro = &graph.resolve("Intro")[0].id;
    let inventory = library.inventory()?.context("missing inventory")?;
    assert_eq!(inventory.len(), 1);
    assert_eq!(inventory[intro].availability, Availability::Local);
    assert_eq!(inventory[intro].bpm, Some(124.0));
    assert_eq!(inventory[intro].key.as_deref(), Some("Am"));
    assert!(graph.resolve("Outro").is_empty());

    library.start_session()?;
    library.play_asset(2, None)?;
    library.sync_serato(&source)?;
    let graph = library.graph()?;
    let outro = &graph.resolve("Outro")[0].id;
    let inventory = library.inventory()?.context("missing inventory")?;
    assert_eq!(inventory.len(), 2);
    assert_eq!(inventory[outro].availability, Availability::Streaming);
    assert_eq!(library.session_status(None)?.play_count(), 1);
    assert!(library.list()?.is_empty());

    library.undo_session_step()?;
    assert!(
        !library
            .inventory()?
            .context("missing snapshot")?
            .contains_key(outro)
    );
    library.play_asset(2, None)?;
    library.end_session(false)?;
    assert!(library.graph()?.resolve("Outro").is_empty());
    assert!(
        !library
            .inventory()?
            .context("missing inventory")?
            .contains_key(outro)
    );
    library.add_asset(2)?;
    assert!(
        library
            .inventory()?
            .context("missing snapshot")?
            .contains_key(outro)
    );
    std::fs::remove_file(file)?;
    let offline = library.inventory()?.context("missing inventory")?;
    assert_ne!(offline[intro].availability, Availability::Local);
    assert_eq!(std::fs::read(&source)?, original);
    std::fs::remove_file(source)?;
    std::fs::remove_dir(dir)?;
    Ok(())
}

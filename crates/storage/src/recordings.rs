use anyhow::{Context, Result, ensure};
use lattice_core::set::{Selection, SetDocument, portable_set_id};
use lattice_core::track::{match_key_v1, new_recording_id};
use rusqlite::{Connection, OptionalExtension, params};

pub(super) fn canonical(db: &Connection, key: &str) -> Result<Option<String>> {
    Ok(db
        .prepare_cached(
            "SELECT t.canonical FROM recordings r JOIN recording_targets t ON t.id=r.id
         WHERE r.match_key_v1=?1",
        )?
        .query_row([key], |row| row.get(0))
        .optional()?)
}

pub(super) fn migrate_v4(tx: &Connection) -> Result<()> {
    tx.execute_batch(
        "CREATE TABLE recordings (
             id TEXT PRIMARY KEY,
             match_key_v1 TEXT NOT NULL UNIQUE
         ) STRICT;
         CREATE TABLE entry_bindings (
             set_id INTEGER NOT NULL REFERENCES sets(id),
             entry_key TEXT NOT NULL,
             candidate_key TEXT NOT NULL,
             recording_id TEXT NOT NULL REFERENCES recordings(id),
             PRIMARY KEY (set_id, entry_key)
         ) STRICT;
         CREATE INDEX bindings_by_recording ON entry_bindings(recording_id);",
    )?;
    {
        let mut query = tx.prepare("SELECT id, portable_id, source_url, document FROM sets")?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            let id: i64 = row.get(0)?;
            let portable: String = row.get(1)?;
            let url: String = row.get(2)?;
            let input: String = row.get(3)?;
            let set = SetDocument::parse_saved(&input)
                .map_err(anyhow::Error::msg)
                .with_context(|| format!("cannot migrate set {id}"))?;
            let source = set
                .sources
                .get(&set.primary_source)
                .context("missing primary source")?;
            ensure!(
                source.url.trim() == url.trim() && portable_set_id(&url) == portable,
                "inconsistent source identity for set {id}"
            );
            bind(tx, id, &portable, &set, str::to_owned)?;
        }
    }
    let orphan = tx
        .query_row(
            "SELECT track_id FROM track_ratings
         UNION SELECT from_id FROM transition_preferences
         UNION SELECT to_id FROM transition_preferences
         EXCEPT SELECT id FROM recordings LIMIT 1",
            [],
            |row| row.get::<_, String>(0),
        )
        .optional()?;
    if let Some(id) = orphan {
        anyhow::bail!("preference references unknown recording {id}. Migration cancelled.");
    }
    tx.execute_batch(
        "ALTER TABLE track_ratings RENAME TO old_ratings;
         CREATE TABLE track_ratings (
             track_id TEXT PRIMARY KEY REFERENCES recordings(id),
             liked INTEGER NOT NULL CHECK (liked IN (0, 1))
         ) STRICT;
         INSERT INTO track_ratings SELECT track_id, liked FROM old_ratings;
         DROP TABLE old_ratings;
         ALTER TABLE transition_preferences RENAME TO old_preferences;
         CREATE TABLE transition_preferences (
             from_id TEXT NOT NULL REFERENCES recordings(id),
             to_id TEXT NOT NULL REFERENCES recordings(id),
             liked INTEGER CHECK (liked IN (0, 1)),
             note TEXT,
             PRIMARY KEY (from_id, to_id)
         ) STRICT;
         INSERT INTO transition_preferences SELECT from_id, to_id, liked, note FROM old_preferences;
         DROP TABLE old_preferences;",
    )?;
    let integrity: String = tx.query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
    ensure!(
        integrity == "ok",
        "library integrity check failed: {integrity}"
    );
    ensure!(
        !tx.prepare("PRAGMA foreign_key_check")?.exists([])?,
        "invalid library references"
    );
    tx.pragma_update(None, "user_version", 4)?;
    Ok(())
}

pub(super) fn bind_new_set(
    tx: &Connection,
    id: i64,
    portable: &str,
    set: &SetDocument,
) -> Result<()> {
    bind(tx, id, portable, set, |_| new_recording_id())
}

fn bind(
    tx: &Connection,
    id: i64,
    portable: &str,
    set: &SetDocument,
    allocate: impl Fn(&str) -> String,
) -> Result<()> {
    let mut lookup = tx.prepare("SELECT id FROM recordings WHERE match_key_v1 = ?1")?;
    let mut insert = tx.prepare("INSERT INTO recordings (id, match_key_v1) VALUES (?1, ?2)")?;
    let mut attach = tx.prepare(
        "INSERT INTO entry_bindings (set_id, entry_key, candidate_key, recording_id)
         VALUES (?1, ?2, ?3, ?4)",
    )?;
    for entry in &set.entries {
        let Selection::Candidate(key) = &entry.selected else {
            continue;
        };
        let track = entry
            .candidates
            .get(key)
            .context("missing selected candidate")?;
        let hint = match_key_v1(track, portable, &entry.key)?;
        let recording = match lookup
            .query_row([&hint], |row| row.get::<_, String>(0))
            .optional()?
        {
            Some(existing) => existing,
            None => {
                let fresh = allocate(&hint);
                insert.execute(params![fresh, hint])?;
                fresh
            }
        };
        attach.execute(params![id, entry.key, key, recording])?;
    }
    Ok(())
}

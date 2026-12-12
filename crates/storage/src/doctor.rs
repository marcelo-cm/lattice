use std::path::Path;

use anyhow::{Context, Result, ensure};
use lattice_core::doctor::{Audit, Rule};
use lattice_core::set::SetDocument;
use lattice_core::track::match_key_v1;
use rusqlite::backup::{Backup, StepResult};
use rusqlite::{Connection, OpenFlags};

use crate::Library;
use crate::identity;
use crate::session;

impl Library {
    /// Audit a read-only SQLite snapshot. Pending migrations run only on the copy.
    pub fn doctor(path: &Path) -> Audit {
        let mut audit = Audit::default();
        if let Err(error) = inspect(path, &mut audit) {
            audit.flag(Rule::Storage, format!("{error:#}"), vec![]);
        }
        audit
    }
}

impl Library {
    /// Open an isolated copy for read-only inspection, including pending migrations.
    pub fn snapshot(path: &Path) -> Result<Self> {
        snapshot(path, &mut Audit::default())
    }
}

fn snapshot(path: &Path, audit: &mut Audit) -> Result<Library> {
    let source = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .with_context(|| format!("cannot read {}", path.display()))?;
    let mut db = Connection::open_in_memory()?;
    ensure!(
        matches!(Backup::new(&source, &mut db)?.step(-1)?, StepResult::Done),
        "library busy, retry the audit"
    );
    audit.source_version = Some(db.pragma_query_value(None, "user_version", |r| r.get(0))?);
    ensure!(
        db.prepare("SELECT 1 FROM sqlite_schema WHERE type='table' AND name='sets'")?
            .exists([])?,
        "missing sets table"
    );
    let status: String = db.query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
    ensure!(status == "ok", "SQLite integrity check failed: {status}");
    Library::initialize(db)
}

fn inspect_session(db: &Connection, id: i64) -> Result<()> {
    let timeline = session::load(db, id)?;
    let invalid = db
        .prepare(
            "SELECT 1 FROM sessions s LEFT JOIN session_steps p ON p.session_id=s.id
         WHERE s.id=?1 AND (
            julianday(s.started_at) IS NULL
            OR (s.ended_at IS NOT NULL AND (julianday(s.ended_at) IS NULL
                OR julianday(s.ended_at)<julianday(s.started_at)))
            OR (p.id IS NOT NULL AND (julianday(p.confirmed_at) IS NULL
                OR julianday(p.confirmed_at)<julianday(s.started_at)
                OR julianday(p.confirmed_at)>julianday(s.ended_at)))
            OR (p.undone_at IS NOT NULL AND (unixepoch(p.undone_at) IS NULL
                OR unixepoch(p.undone_at)<unixepoch(p.confirmed_at)
                OR unixepoch(p.undone_at)>unixepoch(s.ended_at))))",
        )?
        .exists([id])?;
    ensure!(!invalid, "invalid start, confirmation, undo or close time");
    let Some(set) = timeline.set_id else {
        ensure!(
            !db.prepare("SELECT 1 FROM sets WHERE source_url=?1")?
                .exists([&timeline.source_url])?,
            "unlinked set for an active or practice session"
        );
        return Ok(());
    };
    ensure!(
        timeline.ended_at.is_some() && timeline.play_count() > 0,
        "invalid personal close"
    );
    let saved: String = db.query_row("SELECT document FROM sets WHERE id=?1", [set.0], |r| {
        r.get(0)
    })?;
    ensure!(
        serde_json::from_str::<serde_json::Value>(&saved)? == timeline.personal_document(),
        "set {} disagrees with the confirmed timeline",
        set.0
    );
    session::verify_bindings(db, &timeline, set)
}

fn inspect(path: &Path, audit: &mut Audit) -> Result<()> {
    let library = snapshot(path, audit)?;
    let db = &library.0;
    let aliases = identity::aliases(db)?;
    let redirects = identity::redirects(db)?;
    let rejected = identity::rejections(db)?;
    if let Err(error) = crate::practice::validate(db) {
        audit.flag(Rule::Graph, error.to_string(), vec![]);
    }
    let mut assets = db.prepare(
        "SELECT 'asset ' || id, track, match_key FROM catalog_assets
         UNION ALL SELECT 'pool recording ' || p.recording_id, p.track, r.match_key_v1
         FROM pool_tracks p JOIN recordings r ON r.id=p.recording_id",
    )?;
    let mut catalog = assets.query([])?;
    while let Some(row) = catalog.next()? {
        let track = serde_json::from_str::<lattice_core::track::Track>(&row.get::<_, String>(1)?);
        let valid = match track {
            Ok(track) => {
                let key = (!track.needs_source_key())
                    .then(|| match_key_v1(&track, "", ""))
                    .transpose()?;
                key == row.get::<_, Option<String>>(2)?
            }
            Err(_) => false,
        };
        if !valid {
            let id: String = row.get(0)?;
            audit.flag(
                Rule::Binding,
                format!("Invalid Serato recording key for {id}"),
                vec![id],
            );
        }
    }
    let mut check = db.prepare("PRAGMA foreign_key_check")?;
    let mut rows = check.query([])?;
    while let Some(row) = rows.next()? {
        let table: String = row.get(0)?;
        let key: i64 = row.get(1)?;
        let parent: String = row.get(2)?;
        audit.flag(
            Rule::Binding,
            format!("{table} row {key} references missing {parent}"),
            vec![],
        );
    }
    let mut sessions = db.prepare("SELECT id FROM sessions ORDER BY id")?;
    for id in sessions.query_map([], |row| row.get::<_, i64>(0))? {
        let id = id?;
        if let Err(error) = inspect_session(db, id) {
            audit.flag(
                Rule::Session,
                format!("Session {id} · {error:#}"),
                vec![id.to_string()],
            );
        }
    }
    let mut orphans = db.prepare(
        "SELECT id FROM recordings WHERE NOT EXISTS
        (SELECT 1 FROM entry_bindings WHERE recording_id = recordings.id)
        AND NOT EXISTS (SELECT 1 FROM pool_tracks WHERE recording_id = recordings.id) ORDER BY id",
    )?;
    for id in orphans.query_map([], |row| row.get::<_, String>(0))? {
        let id = id?;
        audit.flag(Rule::Binding, format!("Unbound recording {id}"), vec![id]);
    }
    let mut bindings = db.prepare(
        "SELECT b.entry_key, b.recording_id, r.match_key_v1
        FROM entry_bindings b JOIN recordings r ON r.id=b.recording_id WHERE b.set_id=?1",
    )?;
    let mut sets = db.prepare(
        "SELECT id,portable_id,source_url,document,
                EXISTS(SELECT 1 FROM sessions WHERE set_id=sets.id)
         FROM sets ORDER BY portable_id",
    )?;
    let mut rows = sets.query([])?;
    while let Some(row) = rows.next()? {
        let id: i64 = row.get(0)?;
        let uuid: String = row.get(1)?;
        let url: String = row.get(2)?;
        let input: String = row.get(3)?;
        let local_session: bool = row.get(4)?;
        match SetDocument::parse_saved(&input) {
            Ok(mut set) => {
                crate::entries::apply(db, id, &mut set)?;
                identity::apply_aliases(&aliases, &mut set);
                let mut ids = std::collections::BTreeMap::new();
                let mut keys = std::collections::BTreeMap::new();
                let mut links = bindings.query([id])?;
                while let Some(link) = links.next()? {
                    let entry: String = link.get(0)?;
                    keys.insert(entry.clone(), link.get::<_, String>(2)?);
                    ids.insert(entry, link.get::<_, String>(1)?);
                }
                for entry in &set.entries {
                    // Bare titles have source-local match keys. A local session already
                    // proved the binding against the original confirmation above.
                    if let lattice_core::set::Selection::Candidate(candidate) = &entry.selected
                        && !(local_session && entry.candidates[candidate].needs_source_key())
                        && let Some(key) = keys.get(&entry.key)
                        && match_key_v1(&entry.candidates[candidate], &uuid, &entry.key)? != *key
                    {
                        audit.flag(
                            Rule::Binding,
                            format!(
                                "Set {id} · entry {} disagrees with its v1 import key",
                                entry.key
                            ),
                            vec![uuid.clone(), ids[&entry.key].clone()],
                        );
                    }
                }
                for id in ids.values_mut() {
                    if let Some(target) = redirects.get(id) {
                        id.clone_from(target);
                    }
                }
                audit.inspect_set(&uuid, &url, &set, &ids);
            }
            Err(reason) => audit.flag(Rule::Source, format!("Set {id} · {reason}"), vec![uuid]),
        }
    }
    if audit.errors() == 0 {
        match library.graph() {
            Ok(graph) => audit.inspect_graph(&graph, &rejected),
            Err(error) => audit.flag(Rule::Binding, format!("{error:#}"), vec![]),
        }
    }
    Ok(())
}

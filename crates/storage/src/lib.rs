//! Local persistence for Lattice.
#![deny(missing_docs)]

mod doctor;
mod entries;
mod history;
mod identity;
mod practice;
mod recordings;
mod serato;
mod session;
mod taste;

pub use history::{SeratoFrame, SeratoObserver};
pub use practice::PracticeGroup;

use std::path::Path;

use anyhow::{Context, Result, anyhow, ensure};
use lattice_core::graph::Graph;
use lattice_core::set::{SetDocument, portable_set_id};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde_json::Value;

/// A local SQLite library of imported sets and personal preferences.
pub struct Library(Connection);

/// A set listing without the full entry documents.
pub struct SetSummary {
    /// Identifier for this object.
    pub id: i64,
    /// Stable set UUID derived from the primary source URL.
    pub portable_id: String,
    /// Display title.
    pub title: String,
    /// Number of entries including unresolved positions.
    pub entries: i64,
    /// Primary source URL.
    pub source_url: String,
}

/// The result of saving a set, with local and portable identifiers.
pub enum Import {
    /// The set was inserted.
    Added(i64, String),
    /// The identical set was already saved.
    Existing(i64, String),
}

impl Library {
    /// Open a library and apply pending schema migrations.
    pub fn open(path: &Path) -> Result<Self> {
        Self::initialize(Connection::open(path)?)
    }

    fn initialize(mut db: Connection) -> Result<Self> {
        db.pragma_update(None, "foreign_keys", true)?;
        let version: i64 = db.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        match version {
            0..=8 => {
                let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
                let current: i64 = tx.query_row("PRAGMA user_version", [], |row| row.get(0))?;
                ensure!(
                    (0..=9).contains(&current),
                    "unsupported library version {current}"
                );
                if current == 0 {
                    ensure!(
                        !tx.prepare(
                            "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='asset'"
                        )?
                        .exists([])?,
                        "refusing to initialize Lattice on a media catalog"
                    );
                    Self::migrate_v1(&tx)?;
                }
                if current < 2 {
                    Self::migrate_v2(&tx)?;
                }
                if current < 3 {
                    Self::migrate_v3(&tx)?;
                }
                if current < 4 {
                    recordings::migrate_v4(&tx)?;
                }
                if current < 5 {
                    identity::migrate(&tx)?;
                }
                if current < 6 {
                    entries::migrate(&tx)?;
                }
                if current < 7 {
                    session::migrate(&tx)?;
                }
                if current < 8 {
                    session::migrate_v8(&tx)?;
                }
                if current < 9 {
                    serato::migrate(&tx)?;
                }
                tx.commit()?;
            }
            9 => {}
            _ => anyhow::bail!("unsupported library version {version}. Update Lattice first."),
        }
        Ok(Self(db))
    }

    fn migrate_v1(tx: &Connection) -> Result<()> {
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS sets (
                id INTEGER PRIMARY KEY,
                source_url TEXT NOT NULL UNIQUE,
                document TEXT NOT NULL CHECK (json_valid(document))
            ) STRICT;
            ALTER TABLE sets ADD COLUMN portable_id TEXT NOT NULL DEFAULT '';",
        )?;
        let mut query = tx.prepare("SELECT id, source_url FROM sets")?;
        let rows = query.query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?;
        for (id, url) in rows.collect::<rusqlite::Result<Vec<_>>>()? {
            tx.execute(
                "UPDATE sets SET portable_id = ?1 WHERE id = ?2",
                params![portable_set_id(&url), id],
            )?;
        }
        tx.execute_batch(
            "CREATE UNIQUE INDEX sets_portable_id ON sets(portable_id);
             CREATE TRIGGER require_portable_id BEFORE INSERT ON sets
             WHEN NEW.portable_id = ''
             BEGIN SELECT RAISE(ABORT, 'Update Lattice before importing sets'); END;
             PRAGMA user_version = 1;",
        )?;
        Ok(())
    }

    /// Save a validated set or recognize an identical previous import.
    pub fn import(&mut self, input: &str) -> Result<Import> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let result = Self::import_in(&tx, input, None)?;
        tx.commit()?;
        Ok(result)
    }

    fn import_in(
        tx: &Connection,
        input: &str,
        timeline: Option<&lattice_core::session::Session>,
    ) -> Result<Import> {
        let set = SetDocument::parse(input).map_err(anyhow::Error::msg)?;
        let source = set
            .sources
            .get(&set.primary_source)
            .context("missing primary source")?;
        let url = source.url.trim();
        ensure!(!url.is_empty(), "primary source URL is empty");
        let portable_id = portable_set_id(url);

        let existing = tx
            .query_row(
                "SELECT id, document FROM sets WHERE source_url = ?1",
                [url],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)),
            )
            .optional()?;
        if let Some((id, saved)) = existing {
            ensure!(
                serde_json::from_str::<Value>(&saved)? == serde_json::from_str::<Value>(input)?,
                "set {id} already uses {url} with different data. Run lattice sets inspect {id} to compare. No changes saved."
            );
            return Ok(Import::Existing(id, portable_id));
        }

        tx.execute(
            "INSERT INTO sets (source_url, document, portable_id) VALUES (?1, ?2, ?3)",
            params![url, input, portable_id],
        )?;
        let id = tx.last_insert_rowid();
        if let Some(session) = timeline {
            session::bind_plays(tx, id, session)?;
        } else {
            recordings::bind_new_set(tx, id, &portable_id, &set)?;
        }
        if url.starts_with("serato://") {
            practice::validate(tx)?;
        }
        Ok(Import::Added(id, portable_id))
    }

    /// List saved sets in local ID order.
    pub fn list(&self) -> Result<Vec<SetSummary>> {
        let mut query = self.0.prepare(
            "SELECT id, json_extract(document, '$.title'),
                    json_array_length(document, '$.entries'), source_url, portable_id
             FROM sets ORDER BY id",
        )?;
        let rows = query.query_map([], |row| {
            Ok(SetSummary {
                id: row.get(0)?,
                title: row.get(1)?,
                entries: row.get(2)?,
                source_url: row.get(3)?,
                portable_id: row.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Derive the graph from the saved set documents.
    pub fn graph(&self) -> Result<Graph> {
        let snapshot = self.0.unchecked_transaction()?;
        Self::load_graph(&snapshot)
    }

    fn load_graph(db: &Connection) -> Result<Graph> {
        Self::build_graph(db, None)
    }

    /// Build suggestions from other sets while retaining all canonical recording identities.
    pub fn replay_graph(&self, excluded: lattice_core::session::SetId) -> Result<Graph> {
        let snapshot = self.0.unchecked_transaction()?;
        Self::build_graph(&snapshot, Some(excluded.0))
    }

    fn build_graph(db: &Connection, excluded: Option<i64>) -> Result<Graph> {
        let mut graph = Graph::default();
        let aliases = identity::aliases(db)?;
        let mut query = db.prepare("SELECT id, document FROM sets ORDER BY portable_id")?;
        let documents = query.query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut bindings = db.prepare(
            "SELECT entry_key, candidate_key, recording_id FROM entry_bindings WHERE set_id = ?1",
        )?;
        for document in documents {
            let (id, input) = document?;
            let mut set = SetDocument::parse_saved(&input).map_err(anyhow::Error::msg)?;
            entries::apply(db, id, &mut set)?;
            identity::apply_aliases(&aliases, &mut set);
            let ids = bindings
                .query_map([id], |row| Ok(((row.get(0)?, row.get(1)?), row.get(2)?)))?
                .collect::<rusqlite::Result<_>>()?;
            if Some(id) == excluded {
                graph.add_catalog(set, ids)
            } else {
                graph.add_set(set, ids)
            }
            .map_err(anyhow::Error::msg)?;
        }
        serato::load_pool(db, &mut graph)?;
        graph
            .redirect(identity::redirects(db)?)
            .map_err(anyhow::Error::msg)?;
        Ok(graph)
    }

    /// Read the original JSON by local ID or portable UUID.
    pub fn inspect(&self, id: &str) -> Result<String> {
        self.0
            .query_row(
                "SELECT document FROM sets WHERE id = ?1 OR portable_id = ?1",
                [id],
                |row| row.get(0),
            )
            .optional()?
            .ok_or_else(|| anyhow!("set {id} not found. Run lattice sets list for available IDs."))
    }
}

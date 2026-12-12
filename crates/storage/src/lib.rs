//! Local persistence for Lattice.

mod taste;

use std::path::Path;

use anyhow::{Context, Result, anyhow, ensure};
use lattice_core::graph::Graph;
use lattice_core::set::{SetDocument, portable_set_id};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde_json::Value;

pub struct Library(Connection);

pub struct SetSummary {
    pub id: i64,
    pub portable_id: String,
    pub title: String,
    pub entries: i64,
    pub source_url: String,
}

pub enum Import {
    Added(i64, String),
    Existing(i64, String),
}

impl Library {
    pub fn open(path: &Path) -> Result<Self> {
        let mut db = Connection::open(path)?;
        let version: i64 = db.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        match version {
            0 | 1 => {
                let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
                let current: i64 = tx.query_row("PRAGMA user_version", [], |row| row.get(0))?;
                if current == 0 {
                    Self::migrate_v1(&tx)?;
                }
                if current < 2 {
                    Self::migrate_v2(&tx)?;
                }
                tx.commit()?;
            }
            2 => {}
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

    pub fn import(&mut self, input: &str) -> Result<Import> {
        let set = SetDocument::parse(input).map_err(anyhow::Error::msg)?;
        let source = set
            .sources
            .get(&set.primary_source)
            .context("missing primary source")?;
        let url = source.url.trim();
        ensure!(!url.is_empty(), "primary source URL is empty");
        let portable_id = portable_set_id(url);

        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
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
        tx.commit()?;
        Ok(Import::Added(id, portable_id))
    }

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

    pub fn graph(&self) -> Result<Graph> {
        let mut graph = Graph::default();
        let mut query = self
            .0
            .prepare("SELECT document FROM sets ORDER BY portable_id")?;
        let documents = query.query_map([], |row| row.get::<_, String>(0))?;
        for document in documents {
            let set = SetDocument::parse(&document?).map_err(anyhow::Error::msg)?;
            graph.add_set(set).map_err(anyhow::Error::msg)?;
        }
        Ok(graph)
    }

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

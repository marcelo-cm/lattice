use anyhow::{Context, Result, ensure};
use lattice_core::session::{Replay, ReplayStep, SessionEvent, SetId};
use lattice_core::set::{Selection, SetDocument};
use lattice_core::track::RecordingId;
use rusqlite::{Connection, TransactionBehavior, params};
use serde_json::{Value, json};

use crate::Library;
use crate::recordings;

pub(super) fn migrate(db: &Connection) -> Result<()> {
    db.execute_batch(
        "CREATE TABLE entry_decisions (
        id INTEGER PRIMARY KEY,
        set_id INTEGER NOT NULL REFERENCES sets(id),
        entry_key TEXT NOT NULL,
        candidate_key TEXT NOT NULL,
        reason TEXT NOT NULL CHECK(length(trim(reason))>0),
        created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
        undone_at TEXT
    ) STRICT;
    CREATE UNIQUE INDEX active_entry ON entry_decisions(set_id,entry_key) WHERE undone_at IS NULL;
    PRAGMA user_version=6;",
    )?;
    Ok(())
}

pub(super) fn apply(db: &Connection, id: i64, set: &mut SetDocument) -> Result<()> {
    let mut query = db.prepare(
        "SELECT entry_key,candidate_key FROM entry_decisions WHERE set_id=?1 AND undone_at IS NULL",
    )?;
    let mut rows = query.query([id])?;
    while let Some(row) = rows.next()? {
        let key: String = row.get(0)?;
        let candidate: String = row.get(1)?;
        let entry = set
            .entries
            .iter_mut()
            .find(|e| e.key == key)
            .context("decision references missing entry")?;
        ensure!(
            matches!(entry.selected, Selection::Unresolved)
                && entry.candidates.contains_key(&candidate),
            "invalid entry decision for {id} {key}"
        );
        entry.selected = Selection::Candidate(candidate);
    }
    Ok(())
}

fn document(db: &Connection, id: i64) -> Result<(String, String)> {
    db.query_row(
        "SELECT portable_id,document FROM sets WHERE id=?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .with_context(|| format!("cannot read set {id}"))
}

fn effective(db: &Connection, id: i64, input: &str) -> Result<Value> {
    let mut set = SetDocument::parse_saved(input).map_err(anyhow::Error::msg)?;
    apply(db, id, &mut set)?;
    let mut doc: Value = serde_json::from_str(input)?;
    for (index, entry) in set.entries.iter().enumerate() {
        if let Selection::Candidate(key) = &entry.selected {
            doc["entries"][index]["selected"] = json!(key);
        }
    }
    Ok(doc)
}

impl Library {
    /// List effective selections and the number of immediately adjacent selected entries.
    pub fn entries(&self, unresolved: bool) -> Result<Value> {
        let mut result = Vec::new();
        for set in self.list()? {
            let (_, input) = document(&self.0, set.id)?;
            let doc = effective(&self.0, set.id, &input)?;
            let entries = doc["entries"].as_array().context("missing entries")?;
            for (i, e) in entries.iter().enumerate() {
                if unresolved && !e["selected"].is_null() {
                    continue;
                }
                let neighbors = [
                    i.checked_sub(1).and_then(|j| entries.get(j)),
                    entries.get(i + 1),
                ]
                .into_iter()
                .flatten()
                .filter(|n| !n["selected"].is_null())
                .count();
                result.push(json!({"set_id":set.id,"title":set.title,"entry":e["key"],"marker_ms":e["marker_ms"],
                    "selected":e["selected"],"candidate_count":e["candidates"].as_object().map(serde_json::Map::len),
                    "selected_neighbors":neighbors}));
            }
        }
        Ok(Value::Array(result))
    }

    /// Read the entry, neighboring positions and all decisions for this occurrence.
    pub fn inspect_entry(&self, id: i64, key: &str) -> Result<Value> {
        let (uuid, input) = document(&self.0, id)?;
        let doc = effective(&self.0, id, &input)?;
        let entries = doc["entries"].as_array().context("missing entries")?;
        let index = entries
            .iter()
            .position(|e| e["key"] == key)
            .context("unknown entry key")?;
        let mut stmt=self.0.prepare("SELECT id,candidate_key,reason,created_at,undone_at FROM entry_decisions WHERE set_id=?1 AND entry_key=?2 ORDER BY id")?;
        let history=stmt.query_map(params![id,key],|r|Ok(json!({
            "decision_id":r.get::<_,i64>(0)?,"candidate":r.get::<_,String>(1)?,"reason":r.get::<_,String>(2)?,
            "created_at":r.get::<_,String>(3)?,"undone_at":r.get::<_,Option<String>>(4)?
        })))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(
            json!({"set_id":id,"portable_id":uuid,"title":doc["title"],"sources":doc["sources"],
            "primary_source":doc["primary_source"],"entry":entries[index],"history":history,
            "previous":index.checked_sub(1).and_then(|i|entries.get(i)),"next":entries.get(index+1)}),
        )
    }

    /// Select one existing candidate in a previously unresolved position.
    pub fn resolve_entry(
        &mut self,
        id: i64,
        key: &str,
        candidate: &str,
        reason: &str,
    ) -> Result<Value> {
        ensure!(
            !reason.trim().is_empty(),
            "provide a reason for the decision"
        );
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (uuid, input) = document(&tx, id)?;
        let mut set = SetDocument::parse_saved(&input).map_err(anyhow::Error::msg)?;
        apply(&tx, id, &mut set)?;
        set.entries.retain(|e| e.key == key);
        let entry = set.entries.first_mut().context("unknown entry key")?;
        ensure!(
            matches!(entry.selected, Selection::Unresolved),
            "entry already selected"
        );
        ensure!(
            entry.candidates.contains_key(candidate),
            "unknown candidate for this entry"
        );
        entry.selected = Selection::Candidate(candidate.into());
        recordings::bind_new_set(&tx, id, &uuid, &set)?;
        tx.execute("INSERT INTO entry_decisions(set_id,entry_key,candidate_key,reason) VALUES (?1,?2,?3,?4)",
            params![id,key,candidate,reason.trim()])?;
        let decision = tx.last_insert_rowid();
        crate::practice::validate(&tx)?;
        Self::load_graph(&tx)?;
        tx.commit()?;
        Ok(json!({"decision_id":decision,"set_id":id,"entry":key,"selected":candidate}))
    }

    /// Retire a selection without deleting dependent preferences or identity decisions.
    pub fn undo_entry(&mut self, decision: i64) -> Result<Value> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (id, key, recording): (i64, String, String) = tx
            .query_row(
                "SELECT d.set_id,d.entry_key,b.recording_id FROM entry_decisions d
            JOIN entry_bindings b USING(set_id,entry_key,candidate_key)
            WHERE d.id=?1 AND d.undone_at IS NULL",
                [decision],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .context("unknown or inactive entry decision")?;
        tx.execute(
            "UPDATE entry_decisions SET undone_at=CURRENT_TIMESTAMP WHERE id=?1",
            [decision],
        )?;
        tx.execute(
            "DELETE FROM entry_bindings WHERE set_id=?1 AND entry_key=?2",
            params![id, key],
        )?;
        if !tx
            .prepare("SELECT 1 FROM entry_bindings WHERE recording_id=?1 UNION ALL SELECT 1 FROM pool_tracks WHERE recording_id=?1")?
            .exists([&recording])?
        {
            ensure!(!tx.prepare("SELECT 1 FROM identity_decisions WHERE kind IN ('merge','reject') AND undone_at IS NULL AND (source=?1 OR target=?1)")?.exists([&recording])?,"undo dependent recording decisions first");
            tx.execute("DELETE FROM recordings WHERE id=?1", [&recording])
                .context(
                    "cannot remove the last occurrence while preferences or session history reference this recording",
                )?;
        }
        Self::load_graph(&tx)?;
        tx.commit()?;
        Ok(json!({"undone":decision,"set_id":id,"entry":key}))
    }
}

impl Library {
    /// Load effective entry decisions and canonical IDs without creating a manual session.
    pub fn replay(&self, id: SetId) -> Result<Replay> {
        let db = self.0.unchecked_transaction()?;
        let (_, input) = document(&db, id.0)?;
        let mut set = SetDocument::parse_saved(&input).map_err(anyhow::Error::msg)?;
        apply(&db, id.0, &mut set)?;
        let mut binding = db.prepare(
            "SELECT t.canonical FROM entry_bindings b JOIN recording_targets t ON t.id=b.recording_id
             WHERE b.set_id=?1 AND b.entry_key=?2 AND b.candidate_key=?3",
        )?;
        let mut steps = Vec::with_capacity(set.entries.len());
        for mut entry in set.entries {
            let event = match entry.selected {
                Selection::Unresolved => SessionEvent::Gap,
                Selection::Candidate(key) => {
                    let recording = binding
                        .query_row(params![id.0, entry.key, key], |r| r.get(0))
                        .with_context(|| format!("missing recording for entry {}", entry.key))?;
                    let track = entry
                        .candidates
                        .remove(&key)
                        .context("missing selected recording")?;
                    SessionEvent::Play(RecordingId(recording), track)
                }
            };
            steps.push(ReplayStep {
                entry_key: entry.key,
                marker_ms: entry.marker_ms,
                event,
            });
        }
        Replay::new(steps).context("cannot replay an empty set")
    }
}

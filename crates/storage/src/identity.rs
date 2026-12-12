use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Result, ensure};
use lattice_core::set::SetDocument;
use lattice_core::taste::artist_key;
use rusqlite::{Connection, TransactionBehavior, params};
use serde_json::{Value, json};

use crate::Library;

pub(super) fn migrate(db: &Connection) -> Result<()> {
    db.execute_batch(
        "CREATE TABLE identity_decisions (
            id INTEGER PRIMARY KEY,
            kind TEXT NOT NULL CHECK(kind IN ('alias','reject','merge')),
            source TEXT NOT NULL,
            target TEXT NOT NULL CHECK(source <> target),
            reason TEXT NOT NULL CHECK(length(trim(reason)) > 0),
            created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
            undone_at TEXT,
            undo_reason TEXT
        ) STRICT;
        CREATE UNIQUE INDEX active_redirect ON identity_decisions(kind,source)
            WHERE undone_at IS NULL AND kind IN ('alias','merge');
        CREATE VIEW recording_targets AS
            SELECT r.id, coalesce(d.target,r.id) AS canonical
            FROM recordings r LEFT JOIN identity_decisions d
            ON d.source=r.id AND d.kind='merge' AND d.undone_at IS NULL;
        CREATE VIEW effective_ratings AS
            SELECT t.canonical, r.* FROM track_ratings r JOIN recording_targets t ON t.id=r.track_id;
        CREATE VIEW effective_moves AS
            SELECT a.canonical AS start, b.canonical AS end_id, p.*
            FROM transition_preferences p JOIN recording_targets a ON a.id=p.from_id
            JOIN recording_targets b ON b.id=p.to_id;
        PRAGMA user_version = 5;"
    )?;
    Ok(())
}

fn active(db: &Connection, kind: &str) -> Result<BTreeMap<String, String>> {
    let mut stmt = db.prepare(
        "SELECT source,target FROM identity_decisions WHERE kind=?1 AND undone_at IS NULL",
    )?;
    Ok(stmt
        .query_map([kind], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?)
}

pub(super) fn aliases(db: &Connection) -> Result<BTreeMap<String, String>> {
    active(db, "alias")
}

pub(super) fn apply_aliases(names: &BTreeMap<String, String>, set: &mut SetDocument) {
    for name in &mut set.artists {
        if let Some(display) = names.get(&artist_key(name)) {
            name.clone_from(display);
        }
    }
}

pub(super) fn redirects(db: &Connection) -> Result<BTreeMap<String, String>> {
    active(db, "merge")
}

pub(super) fn rejections(db: &Connection) -> Result<BTreeSet<(String, String)>> {
    let mut stmt = db.prepare(
        "SELECT min(a.canonical,b.canonical),max(a.canonical,b.canonical)
        FROM identity_decisions d JOIN recording_targets a ON a.id=d.source
        JOIN recording_targets b ON b.id=d.target WHERE d.kind='reject' AND d.undone_at IS NULL",
    )?;
    Ok(stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?)
}

fn record(db: &Connection, kind: &str, source: &str, target: &str, reason: &str) -> Result<i64> {
    ensure!(
        !reason.trim().is_empty(),
        "provide a reason for the decision"
    );
    db.execute(
        "INSERT INTO identity_decisions(kind,source,target,reason) VALUES (?1,?2,?3,?4)",
        params![kind, source, target, reason.trim()],
    )?;
    Ok(db.last_insert_rowid())
}

fn pair(a: &str, b: &str) -> (String, String) {
    (a.min(b).into(), a.max(b).into())
}

fn check_pair(db: &Connection, a: &str, b: &str) -> Result<()> {
    ensure!(a != b, "choose two different recording UUIDs");
    for id in [a, b] {
        ensure!(
            db.prepare("SELECT 1 FROM recording_targets WHERE id=?1 AND canonical=id")?
                .exists([id])?,
            "expected an active recording UUID: {id}"
        );
    }
    ensure!(
        !rejections(db)?.contains(&pair(a, b)),
        "this pair was rejected. Undo that decision first"
    );
    Ok(())
}

impl Library {
    /// Rank active recordings for review with decisions from the same snapshot.
    pub fn identity_candidates(&self) -> Result<Value> {
        let db = self.0.unchecked_transaction()?;
        let graph = Self::load_graph(&db)?;
        let nodes = graph.search("");
        let pairs = lattice_core::track::recording_pairs(&nodes, &rejections(&db)?);
        Ok(json!({"recordings": nodes.len(), "candidates": pairs}))
    }

    /// Confirm a spelling for set performers, keeping the raw listing intact.
    pub fn alias(&mut self, source: &str, target: &str, reason: &str) -> Result<i64> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let key = artist_key(source);
        let dest = artist_key(target);
        ensure!(
            !key.is_empty() && !dest.is_empty() && key != dest,
            "choose two distinct performer names"
        );
        let names = aliases(&tx)?;
        ensure!(
            !names.contains_key(&key)
                && !names.contains_key(&dest)
                && !names.values().any(|name| artist_key(name) == key),
            "alias chain or duplicate. Undo the earlier alias first"
        );
        let mut performers =
            tx.prepare("SELECT j.value FROM sets s, json_each(s.document,'$.artists') j")?;
        let mut rows = performers.query([])?;
        let mut known = false;
        while let Some(row) = rows.next()? {
            if artist_key(&row.get::<_, String>(0)?) == key {
                known = true;
                break;
            }
        }
        drop(rows);
        drop(performers);
        ensure!(known, "unknown set performer {source}");
        let id = record(&tx, "alias", &key, target.trim(), reason)?;
        tx.commit()?;
        Ok(id)
    }

    /// Mark two active recordings as distinct in either order.
    pub fn reject(&mut self, a: &str, b: &str, reason: &str) -> Result<i64> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        check_pair(&tx, a, b)?;
        let (source, target) = pair(a, b);
        let id = record(&tx, "reject", &source, &target, reason)?;
        tx.commit()?;
        Ok(id)
    }

    /// Retire one decision without deleting its history.
    pub fn undo_identity(&self, id: i64, reason: &str) -> Result<()> {
        ensure!(!reason.trim().is_empty(), "provide an undo reason");
        let changed=self.0.execute("UPDATE identity_decisions SET undone_at=CURRENT_TIMESTAMP,undo_reason=?2 WHERE id=?1 AND undone_at IS NULL",params![id,reason.trim()])?;
        ensure!(changed == 1, "no active identity decision {id}");
        Ok(())
    }

    /// All local identity decisions and undo details, in creation order.
    pub fn identity_history(&self) -> Result<Vec<Value>> {
        let mut stmt=self.0.prepare("SELECT id,kind,source,target,reason,created_at,undone_at,undo_reason FROM identity_decisions ORDER BY id")?;
        let rows=stmt.query_map([],|r|Ok(json!({
            "id":r.get::<_,i64>(0)?,"kind":r.get::<_,String>(1)?,
            "source":r.get::<_,String>(2)?,"target":r.get::<_,String>(3)?,
            "reason":r.get::<_,String>(4)?,"created_at":r.get::<_,String>(5)?,
            "undone_at":r.get::<_,Option<String>>(6)?,"undo_reason":r.get::<_,Option<String>>(7)?
        })))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Preview the same transaction as a merge, rolling it back even on success.
    pub fn preview_merge(&mut self, from: &str, to: &str) -> Result<Value> {
        self.merge_transaction(from, to, None)
    }

    /// Keep the second UUID and project the first onto it until undo.
    pub fn merge(&mut self, from: &str, to: &str, reason: &str) -> Result<Value> {
        self.merge_transaction(from, to, Some(reason))
    }

    fn merge_transaction(&mut self, from: &str, to: &str, reason: Option<&str>) -> Result<Value> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        check_pair(&tx, from, to)?;
        ensure!(
            !redirects(&tx)?.values().any(|v| v == from),
            "cannot redirect a merge target. Undo its incoming merges first"
        );
        let graph = Self::load_graph(&tx)?;
        let mut impact = graph.merge_impact(from, to).map_err(anyhow::Error::msg)?;
        let mut sets=tx.prepare("SELECT DISTINCT s.portable_id FROM entry_bindings e JOIN sets s ON s.id=e.set_id
            JOIN recording_targets r ON e.recording_id=r.id WHERE r.canonical IN (?1,?2) ORDER BY s.portable_id")?;
        impact["sets"] = json!(
            sets.query_map([from, to], |r| r.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?
        );
        drop(sets);
        let id = record(&tx, "merge", from, to, reason.unwrap_or("preview"))?;
        let mut conflicts = Vec::new();
        let mut ratings = Vec::new();
        {
            let mut stmt = tx.prepare(
                "SELECT track_id,liked FROM effective_ratings WHERE canonical=?1 ORDER BY track_id",
            )?;
            let mut rows = stmt.query([to])?;
            while let Some(row) = rows.next()? {
                ratings.push(json!({"id":row.get::<_,String>(0)?,"liked":row.get::<_,bool>(1)?}));
            }
        }
        if ratings.len() > 1 {
            conflicts.push("Both recordings have ratings. Clear one before merging.");
        }
        let mut moves = Vec::new();
        let mut seen = BTreeSet::new();
        {
            let mut stmt=tx.prepare("SELECT start,end_id,from_id,to_id,liked,note FROM effective_moves WHERE start=?1 OR end_id=?1 ORDER BY from_id,to_id")?;
            let mut rows = stmt.query([to])?;
            while let Some(row) = rows.next()? {
                let a: String = row.get(0)?;
                let b: String = row.get(1)?;
                if !seen.insert((a, b)) {
                    conflicts.push("Multiple preferences would occupy the same move. Resolve them before merging.");
                }
                moves.push(
                    json!({"from":row.get::<_,String>(2)?,"to":row.get::<_,String>(3)?,
                    "liked":row.get::<_,Option<bool>>(4)?,"note":row.get::<_,Option<String>>(5)?}),
                );
            }
        }
        crate::practice::validate(&tx)?;
        impact["ratings"] = json!(ratings);
        impact["transition_preferences"] = json!(moves);
        impact["conflicts"] = json!(conflicts);
        if reason.is_some() {
            ensure!(conflicts.is_empty(), "{}", conflicts.join(" "));
            impact["decision_id"] = json!(id);
            tx.commit()?;
        } else {
            tx.rollback()?;
        }
        Ok(impact)
    }
}

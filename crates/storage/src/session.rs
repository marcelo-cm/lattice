use anyhow::{Context, Result, ensure};
use lattice_core::session::{Session, SessionEvent, SessionId, SessionStep, SetId};
use lattice_core::track::{Node, RecordingId};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};

use crate::Import;
use crate::Library;

pub(super) fn migrate(db: &Connection) -> Result<()> {
    db.execute_batch(
        "CREATE TABLE sessions (
            id INTEGER PRIMARY KEY,
            source_url TEXT NOT NULL UNIQUE DEFAULT ('lattice://session/' || lower(hex(randomblob(16)))),
            started_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
            ended_at TEXT,
            set_id INTEGER UNIQUE REFERENCES sets(id),
            CHECK(set_id IS NULL OR ended_at IS NOT NULL)
        ) STRICT;
        CREATE UNIQUE INDEX single_live_session ON sessions((1)) WHERE ended_at IS NULL;
        CREATE TABLE session_steps (
            id INTEGER PRIMARY KEY,
            session_id INTEGER NOT NULL REFERENCES sessions(id),
            confirmed_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
            deck INTEGER CHECK(deck BETWEEN 1 AND 255),
            recording_id TEXT,
            track TEXT CHECK(track IS NULL OR json_valid(track)),
            undone_at TEXT,
            CHECK((recording_id IS NULL) = (track IS NULL))
        ) STRICT;
        CREATE INDEX active_steps ON session_steps(session_id,id) WHERE undone_at IS NULL;
        PRAGMA user_version=7;"
    )?;
    Ok(())
}

pub(super) fn migrate_v8(db: &Connection) -> Result<()> {
    db.execute_batch(
        "CREATE TABLE steps_v8 (
            id INTEGER PRIMARY KEY,
            session_id INTEGER NOT NULL REFERENCES sessions(id),
            confirmed_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
            deck INTEGER CHECK(deck BETWEEN 1 AND 255),
            recording_id TEXT REFERENCES recordings(id),
            track TEXT CHECK(track IS NULL OR json_valid(track)),
            undone_at TEXT,
            CHECK((recording_id IS NULL) = (track IS NULL))
        ) STRICT;
        INSERT INTO steps_v8 SELECT id,session_id,confirmed_at,deck,recording_id,track,undone_at
            FROM session_steps;
        DROP TABLE session_steps;
        ALTER TABLE steps_v8 RENAME TO session_steps;
        CREATE INDEX active_steps ON session_steps(session_id,id) WHERE undone_at IS NULL;
        CREATE INDEX steps_by_recording ON session_steps(recording_id);
        PRAGMA user_version=8;",
    )
    .context("cannot migrate session history, check recording references")?;
    Ok(())
}

pub(super) fn bind_plays(db: &Connection, set: i64, session: &Session) -> Result<()> {
    let mut bind = db.prepare(
        "INSERT INTO entry_bindings(set_id,entry_key,candidate_key,recording_id)
         VALUES (?1,?2,'played',?3)",
    )?;
    for step in &session.steps {
        if let Some((recording, _)) = step.event.play() {
            bind.execute(params![set, step.entry_key(), recording.0])?;
        }
    }
    Ok(())
}

fn active(db: &Connection) -> Result<Option<i64>> {
    Ok(db
        .query_row("SELECT id FROM sessions WHERE ended_at IS NULL", [], |r| {
            r.get(0)
        })
        .optional()?)
}

pub(super) fn load(db: &Connection, id: i64) -> Result<Session> {
    let mut session = db
        .query_row(
            "SELECT source_url,started_at,ended_at,set_id FROM sessions WHERE id=?1",
            [id],
            |r| {
                Ok(Session {
                    id: SessionId(id),
                    source_url: r.get(0)?,
                    started_at: r.get(1)?,
                    ended_at: r.get(2)?,
                    set_id: r.get::<_, Option<i64>>(3)?.map(SetId),
                    steps: Vec::new(),
                })
            },
        )
        .with_context(|| format!("cannot read session {id}"))?;
    let mut stmt = db.prepare(
        "SELECT id,confirmed_at,deck,recording_id,track FROM session_steps
         WHERE session_id=?1 AND undone_at IS NULL ORDER BY id",
    )?;
    let mut rows = stmt.query([id])?;
    while let Some(row) = rows.next()? {
        let raw: Option<String> = row.get(4)?;
        session.steps.push(SessionStep {
            id: row.get(0)?,
            confirmed_at: row.get(1)?,
            deck: row.get(2)?,
            event: match (row.get::<_, Option<String>>(3)?, raw) {
                (Some(id), Some(track)) => {
                    SessionEvent::Play(RecordingId(id), serde_json::from_str(&track)?)
                }
                (None, None) => SessionEvent::Gap,
                _ => anyhow::bail!("incomplete session step"),
            },
        });
    }
    Ok(session)
}

/// Verify the raw recording bindings before applying any later identity redirects.
pub(super) fn verify_bindings(db: &Connection, session: &Session, set: SetId) -> Result<()> {
    let mut query = db.prepare(
        "SELECT entry_key, candidate_key, recording_id FROM entry_bindings WHERE set_id=?1",
    )?;
    let mut actual = query.query([set.0])?;
    let mut expected = std::collections::BTreeMap::new();
    for step in &session.steps {
        if let Some((id, _)) = step.event.play() {
            expected.insert(step.entry_key(), id.0.as_str());
        }
    }
    while let Some(row) = actual.next()? {
        let key: String = row.get(0)?;
        let candidate: String = row.get(1)?;
        let id: String = row.get(2)?;
        ensure!(
            candidate == "played" && expected.remove(&key) == Some(id.as_str()),
            "set {} disagrees with confirmed recording at {key}",
            set.0
        );
    }
    ensure!(expected.is_empty(), "set {} lacks confirmed plays", set.0);
    Ok(())
}

impl Library {
    /// Read the latest session or a specific archived timeline.
    pub fn session_status(&self, id: Option<SessionId>) -> Result<Session> {
        let tx = self.0.unchecked_transaction()?;
        let latest = match id {
            Some(id) => id.0,
            None => tx
                .query_row("SELECT max(id) FROM sessions", [], |r| {
                    r.get::<_, Option<i64>>(0)
                })?
                .context("no sessions yet. Run lattice session start")?,
        };
        load(&tx, latest)
    }

    /// Start a durable manual timeline. Only one can be active per library.
    pub fn start_session(&mut self) -> Result<Session> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        ensure!(
            active(&tx)?.is_none(),
            "session already active. Run lattice session status"
        );
        tx.execute("INSERT INTO sessions DEFAULT VALUES", [])?;
        let session = load(&tx, tx.last_insert_rowid())?;
        tx.commit()?;
        Ok(session)
    }

    pub(super) fn edit_session(
        &mut self,
        edit: impl FnOnce(&Connection, i64) -> Result<()>,
    ) -> Result<Session> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let id = active(&tx)?.context("no active session. Run lattice session start")?;
        edit(&tx, id)?;
        let session = load(&tx, id)?;
        tx.commit()?;
        Ok(session)
    }

    /// Confirm a play or record a gap without inferring stops on other decks.
    pub fn advance_session(&mut self, node: Option<&Node>, deck: Option<u8>) -> Result<Session> {
        self.edit_session(|tx, id| {
            let track = node.map(|n| serde_json::to_string(&n.track)).transpose()?;
            tx.execute(
                "INSERT INTO session_steps(session_id,deck,recording_id,track)
                 VALUES (?1,?2,?3,?4)",
                params![id, deck, node.map(|n| &n.id), track],
            )?;
            Ok(())
        })
    }

    /// Retract the latest step but preserve the original confirmation for audit.
    pub fn undo_session_step(&mut self) -> Result<Session> {
        self.edit_session(|tx, id| {
            let changed = tx.execute(
                "UPDATE session_steps SET undone_at=CURRENT_TIMESTAMP
                 WHERE id=(SELECT max(id) FROM session_steps
                           WHERE session_id=?1 AND undone_at IS NULL)",
                [id],
            )?;
            ensure!(changed == 1, "no session step to undo");
            Ok(())
        })
    }

    /// Close the session, optionally importing one personal set in the same transaction.
    pub fn end_session(&mut self, personal: bool) -> Result<Session> {
        self.edit_session(|tx, id| {
            let set_id = if personal {
                let session = load(tx, id)?;
                ensure!(
                    session.play_count() > 0,
                    "no confirmed plays. Use lattice session end --practice"
                );
                let input = session.personal_document().to_string();
                let (Import::Added(set, _) | Import::Existing(set, _)) =
                    Self::import_in(tx, &input, Some(&session))?;
                verify_bindings(tx, &session, SetId(set))?;
                Some(set)
            } else {
                None
            };
            tx.execute(
                "UPDATE sessions SET ended_at=strftime('%Y-%m-%dT%H:%M:%fZ','now'),set_id=?1
                 WHERE id=?2",
                params![set_id, id],
            )?;
            Ok(())
        })
    }
}

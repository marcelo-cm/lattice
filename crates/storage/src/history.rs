//! SQLite history is a provisional signal until the DJ imports a completed session.
use std::path::Path;

use anyhow::{Context, Result, ensure};
use lattice_core::session::SessionEvent;
use lattice_core::set::portable_set_id;
use lattice_core::track::{RecordingId, Track, match_key_v1};
use rusqlite::{Connection, OptionalExtension};
use serde_json::{Value, json};

use crate::Import;
use crate::Library;
use crate::serato::{open_source, source_track};

/// One read-only view of the latest played history entry and its session context.
pub struct SeratoFrame {
    /// Serato session number within this installation.
    pub session_id: i64,
    /// Source entry number, independent of track repeats.
    pub entry_id: i64,
    /// Serato's deck label.
    pub deck: String,
    /// Reported title even when the recording is unresolved.
    pub title: String,
    /// Unix seconds reported for the latest play.
    pub started_at: i64,
    /// Played rows in source order. Unresolved positions break adjacency.
    pub events: Vec<SessionEvent>,
}

struct Play {
    id: i64,
    track: Track,
    deck: String,
    start: i64,
    end: Option<i64>,
    pending: bool,
    tied: bool,
}

fn plays(db: &Connection, session: i64) -> Result<Vec<Play>> {
    let mut query = db.prepare(
        "SELECT id,name,artist,remixer,deck,start_time,end_time,needs_processing,
                count(*) OVER (PARTITION BY start_time)>1
         FROM history_entry WHERE session_id=?1 AND played=1 ORDER BY start_time,id",
    )?;
    let mut rows = query.query([session])?;
    let mut result = Vec::new();
    while let Some(row) = rows.next()? {
        result.push(Play {
            id: row.get(0)?,
            track: source_track(row)?,
            deck: row.get(4)?,
            start: row.get(5)?,
            end: row.get::<_, Option<i64>>(6)?.filter(|v| *v > 0),
            pending: row.get(7)?,
            tied: row.get(8)?,
        });
    }
    Ok(result)
}

fn completed(db: &Connection, session: i64) -> Result<Value> {
    let (start, end, date): (i64, Option<i64>, Option<String>) = db
        .query_row(
            "SELECT start_time,end_time,strftime('%Y-%m-%dT%H:%M:%SZ',start_time,'unixepoch')
         FROM history_session WHERE id=?1",
            [session],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .context("unknown Serato history session")?;
    let end = end
        .filter(|t| *t > 0 && *t >= start)
        .context("Serato session is still open or has invalid times")?;
    let date = date.context("invalid session date")?;
    let source: String = db.query_row("SELECT hex(uuid) FROM serato_db", [], |r| r.get(0))?;
    ensure!(source.len() == 32, "missing Serato database identity");
    let namespace = portable_set_id(&format!("serato://{source}"));
    let entries = plays(db, session)?;
    ensure!(!entries.is_empty(), "no played entries in this session");
    let mut positions = Vec::with_capacity(entries.len());
    for play in entries {
        ensure!(
            !play.pending
                && play.start >= start
                && play.end.is_some_and(|t| t >= play.start && t <= end),
            "entry {} is unfinished or has inconsistent times",
            play.id
        );
        let review = if play.tied {
            Some("Simultaneous starts. Check the play order.")
        } else if play.track.needs_source_key() {
            Some("Missing title or artist.")
        } else {
            None
        };
        let mut entry = json!({
            "key":format!("history-{}",play.id),
            "selected":review.is_none().then_some("played"),
            "candidates": {"played":play.track},
            "review":review,
            "evidence":[{"type":"tracklist","source":"serato","candidate":"played",
                "note":format!("Deck {} · Unix seconds {} to {}",play.deck,play.start,play.end.context("missing end")?)}]
        });
        if play.track.needs_source_key() {
            entry["candidates"] = json!({});
            entry["evidence"][0]["candidate"] = Value::Null;
        }
        positions.push(entry);
    }
    Ok(json!({
        "schema_version":1,"title":format!("Serato · {date}"),"origin":"personal",
        "performed_at":date,"primary_source":"serato",
        "sources":{"serato":{"type":"tracklist","url":format!("serato://{namespace}/history/{session}")}},
        "entries":positions
    }))
}

impl Library {
    /// List session summaries or preview the exact document an import would save.
    pub fn serato_history(path: &Path, id: Option<i64>) -> Result<Value> {
        let mut source = open_source(path)?;
        let db = source.transaction()?;
        if let Some(session) = id {
            return completed(&db, session);
        }
        let mut q = db.prepare(
            "SELECT s.id,s.start_time,s.end_time,count(e.id)
             FROM history_session s LEFT JOIN history_entry e ON e.session_id=s.id AND e.played=1
             GROUP BY s.id ORDER BY s.start_time DESC,s.id DESC",
        )?;
        let rows = q.query_map([], |r| {
            let end = r.get::<_, Option<i64>>(2)?.filter(|v| *v > 0);
            Ok(
                json!({"id":r.get::<_,i64>(0)?,"started_at":r.get::<_,i64>(1)?,
                "ended_at":end,"played":r.get::<_,i64>(3)?}),
            )
        })?;
        Ok(Value::Array(rows.collect::<rusqlite::Result<_>>()?))
    }

    /// Commit one completed performance through the normal immutable source importer.
    pub fn import_history(&mut self, path: &Path, id: i64) -> Result<Import> {
        let document = Self::serato_history(path, Some(id))?;
        self.import(&document.to_string())
    }

    /// Rebuild from the latest session so polling, restarts and late updates never append plays.
    pub fn observe_serato(&self, path: &Path) -> Result<Option<SeratoFrame>> {
        let mut source = open_source(path)?;
        let db = source.transaction()?;
        let latest = db
            .query_row(
                "SELECT id,end_time FROM history_session ORDER BY start_time DESC,id DESC LIMIT 1",
                [],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?)),
            )
            .optional()?;
        let Some((session_id, end)) = latest else {
            return Ok(None);
        };
        if end.is_some_and(|v| v > 0) {
            return Ok(None);
        }
        let entries = plays(&db, session_id)?;
        drop(db);
        let Some(last) = entries.last() else {
            return Ok(None);
        };
        if last.end.is_some() {
            return Ok(None);
        }
        let mut frame = SeratoFrame {
            session_id,
            entry_id: last.id,
            deck: last.deck.clone(),
            started_at: last.start,
            title: last.track.title.clone(),
            events: Vec::with_capacity(entries.len()),
        };
        let mut lookup = self.0.prepare(
            "SELECT t.canonical FROM recordings r JOIN recording_targets t ON t.id=r.id
             WHERE r.match_key_v1=?1",
        )?;
        for play in entries {
            let recording: Option<String> =
                if play.pending || play.tied || play.track.needs_source_key() {
                    None
                } else {
                    let key = match_key_v1(&play.track, "", "")?;
                    lookup.query_row([key], |r| r.get(0)).optional()?
                };
            frame.events.push(match recording {
                Some(id) => SessionEvent::Play(RecordingId(id), play.track),
                None => SessionEvent::Gap,
            });
        }
        Ok(Some(frame))
    }
}

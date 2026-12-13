//! SQLite history is a provisional signal until the DJ imports a completed session.
use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use lattice_core::session::SessionEvent;
use lattice_core::set::portable_set_id;
use lattice_core::track::{Asset, Availability, RecordingId, Track, match_key_v1};
use rusqlite::{Connection, OptionalExtension};
use serde_json::{Value, json};

use crate::Import;
use crate::Library;
use crate::recordings;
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
    /// Played rows in observed order. Unresolved positions break adjacency.
    pub events: Vec<SessionEvent>,
    /// Exact source copy for the current play, even outside the saved library.
    pub current_asset: Option<Asset>,
    // Entry identity, deck and start in the same order as events.
    positions: Vec<(i64, String, i64)>,
    other_open: Option<(String, Option<Asset>)>,
}

impl SeratoFrame {
    /// Consume the captured order only after practice has read it. A fader move
    /// can focus the other open play, but never promote a cue or a closed play.
    pub fn focus_deck(&mut self, deck: &str) {
        let [.., (id, label, start), _] = self.positions.as_slice() else {
            return;
        };
        if self.deck == deck || label != deck {
            return;
        }
        let Some((title, asset)) = self.other_open.take() else {
            return;
        };
        self.entry_id = *id;
        self.deck.clone_from(label);
        self.started_at = *start;
        self.title = title;
        self.current_asset = asset;
        let last = self.positions.len() - 1;
        self.events.swap(last - 1, last);
        self.positions.swap(last - 1, last);
    }

    /// Build a review draft in observed order, excluding plays before capture.
    pub fn practice(&self, path: &Path, first: i64) -> Result<Value> {
        let start = self
            .positions
            .iter()
            .position(|p| p.0 == first)
            .context("practice start is no longer in this session")?;
        let db = open_source(path)?;
        let (source, date): (String, String) = db.query_row(
            "SELECT hex(uuid),strftime('%Y-%m-%dT%H:%M:%SZ',?1,'unixepoch') FROM serato_db",
            [self.positions[start].2],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        ensure!(source.len() == 32, "missing Serato database identity");
        let namespace = portable_set_id(&format!("serato://{source}"));
        let url = format!(
            "serato://{namespace}/history/{}/practice/{first}-{}",
            self.session_id, self.entry_id
        );
        let entries = self.positions[start..]
            .iter()
            .zip(&self.events[start..])
            .map(|((id, deck, time), event)| {
                let track = event.play().map(|(_, track)| track);
                let candidate = track.map(|_| "played");
                json!({
                    "key": format!("history-{id}"), "selected": candidate,
                    "candidates": track.map_or_else(|| json!({}), |t| json!({"played":t})),
                    "review": track.is_none().then_some("Unresolved live play"),
                    "evidence":[{"type":"tracklist","source":"serato","candidate":candidate,
                        "note":format!("Practice · Deck {deck} · Unix start {time}")}]
                })
            })
            .collect::<Vec<_>>();
        Ok(set_document(&date, &url, entries))
    }
}

/// First poll in which each played entry appeared, scoped to one live session.
#[derive(Default)]
pub struct SeratoObserver {
    session: Option<i64>,
    batch: u64,
    seen: BTreeMap<i64, u64>,
    decks: [Option<String>; 2],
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

fn linked_asset(db: &Connection, entry: i64) -> Result<Option<Asset>> {
    if !db
        .prepare("SELECT 1 FROM pragma_table_info('history_entry') WHERE name='asset_id'")?
        .exists([])?
    {
        return Ok(None);
    }
    Ok(db
        .query_row(
            "SELECT a.bpm, nullif(trim(a.key),''), a.portable_id LIKE 'streaming://%'
         FROM history_entry h JOIN asset a ON a.id=h.asset_id
         WHERE h.id=?1 AND h.portable_id<>'' AND h.portable_id=a.portable_id
           AND h.name=a.name AND h.artist=a.artist AND h.remixer IS a.remixer
           AND a.type='audio' AND NOT (a.is_missing OR a.is_corrupt OR a.is_stale)",
            [entry],
            |row| {
                Ok(Asset {
                    bpm: row
                        .get::<_, Option<f64>>(0)?
                        .filter(|v| v.is_finite() && *v > 0.0),
                    key: row.get(1)?,
                    availability: if row.get(2)? {
                        Availability::Streaming
                    } else {
                        Availability::Unknown
                    },
                })
            },
        )
        .optional()?)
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

fn document(db: &Connection, session: i64, practice: Option<(i64, i64)>) -> Result<Value> {
    let (start, end, date): (i64, Option<i64>, Option<String>) = db
        .query_row(
            "SELECT start_time,end_time,strftime('%Y-%m-%dT%H:%M:%SZ',start_time,'unixepoch')
         FROM history_session WHERE id=?1",
            [session],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .context("unknown Serato history session")?;
    let end = end.filter(|t| *t > 0 && *t >= start);
    ensure!(
        practice.is_some() || end.is_some(),
        "Serato session is still open or has invalid times"
    );
    let mut date = date.context("invalid session date")?;
    let source: String = db.query_row("SELECT hex(uuid) FROM serato_db", [], |r| r.get(0))?;
    ensure!(source.len() == 32, "missing Serato database identity");
    let namespace = portable_set_id(&format!("serato://{source}"));
    let mut entries = plays(db, session)?;
    let mut url = format!("serato://{namespace}/history/{session}");
    if let Some((first, last)) = practice {
        let from = entries
            .iter()
            .position(|p| p.id == first)
            .context("unknown first play")?;
        let to = entries
            .iter()
            .position(|p| p.id == last)
            .context("unknown last play")?;
        ensure!(from <= to, "last play precedes first play");
        entries = entries.drain(from..=to).collect();
        date = db.query_row(
            "SELECT strftime('%Y-%m-%dT%H:%M:%SZ',?1,'unixepoch')",
            [entries[0].start],
            |row| row.get(0),
        )?;
        url.push_str(&format!("/practice/{first}-{last}"));
    }
    ensure!(!entries.is_empty(), "no played entries in this session");
    let mut positions = Vec::with_capacity(entries.len());
    for play in entries {
        let note = if practice.is_some() {
            ensure!(
                !play.pending || linked_asset(db, play.id)?.is_some(),
                "entry {} is still processing without a verified asset",
                play.id
            );
            format!("Practice · Deck {} · Unix start {}", play.deck, play.start)
        } else {
            let until = play.end.filter(|t| *t >= play.start && Some(*t) <= end);
            ensure!(
                !play.pending && play.start >= start && until.is_some(),
                "entry {} is unfinished or has inconsistent times",
                play.id
            );
            format!(
                "Deck {} · Unix seconds {} to {}",
                play.deck,
                play.start,
                until.context("missing end")?
            )
        };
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
                "note":note}]
        });
        if play.track.needs_source_key() {
            entry["candidates"] = json!({});
            entry["evidence"][0]["candidate"] = Value::Null;
        }
        positions.push(entry);
    }
    Ok(set_document(&date, &url, positions))
}

fn set_document(date: &str, url: &str, positions: Vec<Value>) -> Value {
    json!({
        "schema_version":1,"title":format!("Serato · {date}"),"origin":"personal",
        "performed_at":date,"primary_source":"serato",
        "sources":{"serato":{"type":"tracklist","url":url}},
        "entries":positions
    })
}

impl Library {
    /// Export a practice sequence for review without adding any graph evidence.
    pub fn serato_practice(path: &Path, session: i64, first: i64, last: i64) -> Result<Value> {
        let mut source = open_source(path)?;
        let db = source.transaction()?;
        document(&db, session, Some((first, last)))
    }

    /// List session summaries or preview the exact document an import would save.
    pub fn serato_history(path: &Path, id: Option<i64>) -> Result<Value> {
        let mut source = open_source(path)?;
        let db = source.transaction()?;
        if let Some(session) = id {
            return document(&db, session, None);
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
        SeratoObserver::default().poll(self, path)
    }
}

impl SeratoObserver {
    /// Open titles on the two decks, including loads that are not play evidence.
    pub fn decks(&self) -> &[Option<String>; 2] {
        &self.decks
    }

    /// Preserve observed play order even when the incoming deck was loaded first.
    pub fn poll(&mut self, library: &Library, path: &Path) -> Result<Option<SeratoFrame>> {
        self.decks = [None, None];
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
            *self = Self::default();
            return Ok(None);
        };
        if end.is_some_and(|v| v > 0) {
            *self = Self::default();
            return Ok(None);
        }
        let mut entries = plays(&db, session_id)?;
        let mut decks = [None, None];
        for (index, label) in ["1", "2"].iter().enumerate() {
            decks[index] = db
                .query_row(
                    "SELECT nullif(trim(name),'') FROM history_entry
                     WHERE session_id=?1 AND deck=?2 AND coalesce(end_time,0)<=0
                     ORDER BY start_time DESC,id DESC LIMIT 1",
                    (session_id, label),
                    |row| row.get::<_, Option<String>>(0),
                )
                .optional()?
                .flatten();
        }
        self.decks = decks;
        if self.session != Some(session_id) {
            self.session = Some(session_id);
            self.seen.clear();
            self.batch = 0;
        }
        self.batch += 1;
        let mut order = BTreeMap::new();
        for play in &entries {
            let first_seen = self.seen.get(&play.id).copied().unwrap_or(self.batch);
            order.insert(play.id, first_seen);
        }
        self.seen = order;
        // Stable sort keeps source order for the initial snapshot and same-poll arrivals.
        entries.sort_by_key(|play| self.seen[&play.id]);
        let simultaneous =
            |a: &Play, b: &Play| a.start == b.start && self.seen[&a.id] == self.seen[&b.id];
        for group in entries.chunk_by_mut(simultaneous) {
            let tied = group.len() > 1;
            for play in group {
                play.tied = tied;
            }
        }
        let Some(last) = entries.last() else {
            return Ok(None);
        };
        if last.end.is_some() {
            return Ok(None);
        }
        let other = entries.iter().rev().nth(1).filter(|p| p.end.is_none());
        let other_id = other.map(|p| p.id);
        let mut frame = SeratoFrame {
            other_open: other.map(|p| (p.track.title.clone(), None)),
            session_id,
            entry_id: last.id,
            deck: last.deck.clone(),
            started_at: last.start,
            title: last.track.title.clone(),
            events: Vec::with_capacity(entries.len()),
            current_asset: None,
            positions: entries
                .iter()
                .map(|p| (p.id, p.deck.clone(), p.start))
                .collect(),
        };
        for play in entries {
            if play.tied || play.track.needs_source_key() {
                frame.events.push(SessionEvent::Gap);
                continue;
            }
            let key = match_key_v1(&play.track, "", "")?;
            let saved = recordings::canonical(&library.0, &key)?;
            let is_other = Some(play.id) == other_id;
            let asset = if saved.is_none() || play.pending || play.id == frame.entry_id || is_other
            {
                linked_asset(&db, play.id)?
            } else {
                None
            };
            let recording = if play.pending && asset.is_none() {
                None
            } else {
                saved.or_else(|| asset.as_ref().map(|_| format!("serato:{key}")))
            };
            if play.id == frame.entry_id {
                frame.current_asset = asset;
            } else if is_other && let Some((_, other_asset)) = &mut frame.other_open {
                *other_asset = asset;
            }
            frame.events.push(match recording {
                Some(id) => SessionEvent::Play(RecordingId(id), play.track),
                None => SessionEvent::Gap,
            });
        }
        Ok(Some(frame))
    }
}

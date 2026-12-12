//! Read only the master catalog. Crate order and catalog membership are never play evidence.
use std::{collections::BTreeMap, fs::File, path::Path, time::Duration};

use anyhow::{Context, Result, ensure};
use lattice_core::graph::Graph;
use lattice_core::session::Session;
use lattice_core::track::{Asset, Availability, Track, match_key_v1, new_recording_id};
use rusqlite::{Connection, OpenFlags, TransactionBehavior, params};
use serde_json::{Value, json};

use crate::Library;

pub(super) fn migrate(db: &Connection) -> Result<()> {
    db.execute_batch(
        "CREATE TABLE catalog_sync (id INTEGER PRIMARY KEY CHECK(id=1), synced_at TEXT NOT NULL) STRICT;
         CREATE TABLE catalog_assets (
            id INTEGER PRIMARY KEY, match_key TEXT, track TEXT NOT NULL CHECK(json_valid(track)),
            path TEXT, streaming INTEGER NOT NULL, missing INTEGER NOT NULL, stale INTEGER NOT NULL,
            bpm REAL CHECK(bpm>0), musical_key TEXT
         ) STRICT;
         CREATE INDEX catalog_matches ON catalog_assets(match_key);
         CREATE TABLE catalog_crates (id INTEGER PRIMARY KEY, name TEXT NOT NULL) STRICT;
         CREATE TABLE catalog_members (
            crate_id INTEGER REFERENCES catalog_crates(id), asset_id INTEGER REFERENCES catalog_assets(id),
            PRIMARY KEY(crate_id,asset_id)
         ) STRICT;
         CREATE TABLE pool_tracks (
            recording_id TEXT PRIMARY KEY REFERENCES recordings(id),
            track TEXT NOT NULL CHECK(json_valid(track)),
            reason TEXT NOT NULL CHECK(reason IN ('added','crate','play'))
         ) STRICT;
         PRAGMA user_version=9;"
    )?;
    Ok(())
}

pub(super) fn load_pool(db: &Connection, graph: &mut Graph) -> Result<()> {
    let mut q = db.prepare(
        "SELECT recording_id,track FROM pool_tracks p
         WHERE reason!='play' OR EXISTS (
            SELECT 1 FROM session_steps s JOIN sessions l ON l.id=s.session_id
            WHERE s.recording_id=p.recording_id AND s.undone_at IS NULL AND l.ended_at IS NULL
         ) OR EXISTS (
            SELECT 1 FROM identity_decisions d WHERE d.kind='merge' AND d.undone_at IS NULL
            AND p.recording_id IN (d.source,d.target)
         )",
    )?;
    let mut rows = q.query([])?;
    while let Some(row) = rows.next()? {
        let input: String = row.get(1)?;
        graph.add_standalone(row.get(0)?, serde_json::from_str(&input)?);
    }
    Ok(())
}

// Only remove a trailing guest credit already present in the ordered artist list.
fn serato_title(title: &str, artists: &[String]) -> String {
    if let Some((base, credit)) = title.trim_end().rsplit_once(" (")
        && !base.trim().is_empty()
        && let Some((label, guest)) = credit.strip_suffix(')').and_then(|s| s.split_once(' '))
        && label.eq_ignore_ascii_case("feat.")
        && artists
            .iter()
            .skip(1)
            .any(|artist| artist.to_lowercase() == guest.trim().to_lowercase())
    {
        return base.trim_end().to_owned();
    }
    title.to_owned()
}

// Both catalog and history queries put title, artist and remixer at columns 1–3.
pub(super) fn source_track(row: &rusqlite::Row<'_>) -> Result<Track> {
    let artist: String = row.get(2)?;
    let mut artists: Vec<_> = artist
        .split(", ")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();
    let mut title = serato_title(&row.get::<_, String>(1)?, &artists);
    let mut featured_artists = Vec::new();
    // A trailing "featuring" credit must independently agree with the second artist.
    if let [_, guest] = artists.as_slice()
        && let Some((base, credit)) = title.trim_end().rsplit_once(" featuring ")
        && !base.trim().is_empty()
        && guest.to_lowercase() == credit.trim().to_lowercase()
    {
        title = base.trim_end().to_owned();
        featured_artists = artists.split_off(1);
    }
    let track = Track {
        title,
        artists,
        featured_artists,
        version: row
            .get::<_, Option<String>>(3)?
            .filter(|s| !s.trim().is_empty()),
        external_ids: BTreeMap::new(),
    };
    Ok(track)
}

pub(super) fn open_source(path: &Path) -> Result<Connection> {
    let source = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .with_context(|| format!("cannot read Serato database {}", path.display()))?;
    source.busy_timeout(Duration::from_millis(500))?;
    source.execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF;")?;
    Ok(source)
}

fn copy_catalog(source: &Connection, db: &Connection) -> Result<()> {
    let mut assets = source.prepare(
        "SELECT a.id,a.name,a.artist,a.remixer,a.portable_id,l.path,a.bpm,a.key,
                a.is_missing OR a.is_corrupt,a.is_stale
         FROM asset a LEFT JOIN location l ON l.id=a.location_id WHERE a.type='audio'",
    )?;
    let mut put = db.prepare(
        "INSERT INTO catalog_assets
        (id,match_key,track,path,streaming,missing,stale,bpm,musical_key)
        VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
    )?;
    let mut rows = assets.query([])?;
    while let Some(row) = rows.next()? {
        let id: i64 = row.get(0)?;
        let track = source_track(row)?;
        let hint = if track.needs_source_key() {
            None
        } else {
            Some(match_key_v1(&track, "", "")?)
        };
        let locator: String = row.get(4)?;
        let root: Option<String> = row.get(5)?;
        let streaming = locator.starts_with("streaming://");
        let path = if locator.is_empty() || locator.contains("://") {
            None
        } else {
            let base = root.as_deref().filter(|p| !p.is_empty()).unwrap_or("/");
            let path = Path::new(base).join(locator);
            path.is_absolute()
                .then(|| path.to_string_lossy().into_owned())
        };
        let bpm = row
            .get::<_, Option<f64>>(6)?
            .filter(|v| v.is_finite() && *v > 0.);
        let key = row
            .get::<_, Option<String>>(7)?
            .filter(|s| !s.trim().is_empty());
        put.execute(params![
            id,
            hint,
            serde_json::to_string(&track)?,
            path,
            streaming,
            row.get::<_, bool>(8)?,
            row.get::<_, bool>(9)?,
            bpm,
            key
        ])?;
    }
    let mut crates = source.prepare(
        "SELECT c.id,c.name,ca.asset_id FROM container c
         JOIN location_container lc ON lc.container_id=c.id
         JOIN container_asset ca ON ca.location_container_id=lc.id
         JOIN asset a ON a.id=ca.asset_id WHERE c.type=1 AND a.type='audio'",
    )?;
    let mut rows = crates.query([])?;
    while let Some(row) = rows.next()? {
        let id: i64 = row.get(0)?;
        db.execute(
            "INSERT OR IGNORE INTO catalog_crates VALUES(?1,?2)",
            params![id, row.get::<_, String>(1)?],
        )?;
        db.execute(
            "INSERT OR IGNORE INTO catalog_members VALUES(?1,?2)",
            params![id, row.get::<_, i64>(2)?],
        )?;
    }
    Ok(())
}

fn availability(row: &rusqlite::Row<'_>) -> Result<Availability> {
    if row.get::<_, bool>("missing")? {
        return Ok(Availability::Missing);
    }
    if row.get::<_, bool>("stale")? {
        return Ok(Availability::Unknown);
    }
    if row.get::<_, bool>("streaming")? {
        return Ok(Availability::Streaming);
    }
    let Some(path) = row.get::<_, Option<String>>("path")? else {
        return Ok(Availability::Unknown);
    };
    Ok(if Path::new(&path).is_file() && File::open(&path).is_ok() {
        Availability::Local
    } else {
        Availability::Missing
    })
}

fn admit(db: &Connection, asset: i64, reason: &str) -> Result<(String, String)> {
    let (hint, input): (Option<String>, String) = db
        .query_row(
            "SELECT match_key,track FROM catalog_assets WHERE id=?1",
            [asset],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .with_context(|| format!("unknown synced asset {asset}"))?;
    let hint = hint.context("asset needs a title and artist")?;
    db.execute("INSERT INTO recordings(id,match_key_v1) VALUES(?1,?2) ON CONFLICT(match_key_v1) DO NOTHING",
        params![new_recording_id(),hint])?;
    let id: String = db.query_row(
        "SELECT id FROM recordings WHERE match_key_v1=?1",
        [hint],
        |r| r.get(0),
    )?;
    db.execute(
        "INSERT INTO pool_tracks VALUES(?1,?2,?3) ON CONFLICT(recording_id) DO UPDATE
        SET reason=excluded.reason WHERE pool_tracks.reason='play'",
        params![id, input, reason],
    )?;
    Ok((id, input))
}

impl Library {
    /// Replace the cache atomically from one read-only SQLite transaction, including committed WAL pages.
    pub fn sync_serato(&mut self, path: &Path) -> Result<Value> {
        let mut source = open_source(path)?;
        let snapshot = source.transaction()?;
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute_batch(
            "DELETE FROM catalog_members; DELETE FROM catalog_crates; DELETE FROM catalog_assets;",
        )?;
        copy_catalog(&snapshot, &tx).context("unsupported or unreadable Serato master catalog")?;
        drop(snapshot);
        tx.execute(
            "INSERT OR REPLACE INTO catalog_sync VALUES(1,CURRENT_TIMESTAMP)",
            [],
        )?;
        tx.commit()?;
        self.serato_status()
    }

    /// Best available matched copy per canonical recording, rechecking files on each read.
    pub fn inventory(&self) -> Result<Option<BTreeMap<String, Asset>>> {
        if !self.0.prepare("SELECT 1 FROM catalog_sync")?.exists([])? {
            return Ok(None);
        }
        let mut q = self.0.prepare("SELECT t.canonical,a.* FROM catalog_assets a
            JOIN recordings r ON r.match_key_v1=a.match_key JOIN recording_targets t ON t.id=r.id
            WHERE EXISTS (SELECT 1 FROM entry_bindings b WHERE b.recording_id=r.id)
               OR EXISTS (SELECT 1 FROM pool_tracks p WHERE p.recording_id=r.id AND p.reason!='play')
               OR EXISTS (SELECT 1 FROM session_steps s JOIN sessions l ON l.id=s.session_id
                          WHERE s.recording_id=r.id AND s.undone_at IS NULL AND l.ended_at IS NULL)
            ORDER BY a.id")?;
        let mut rows = q.query([])?;
        let mut inventory = BTreeMap::<String, Asset>::new();
        while let Some(row) = rows.next()? {
            let candidate = Asset {
                bpm: row.get("bpm")?,
                key: row.get("musical_key")?,
                availability: availability(row)?,
            };
            let priority = |a: &Asset| (a.availability, a.bpm.is_none(), a.key.is_none());
            let id: String = row.get(0)?;
            if inventory
                .get(&id)
                .is_none_or(|old| priority(&candidate) < priority(old))
            {
                inventory.insert(id, candidate);
            }
        }
        Ok(Some(inventory))
    }

    /// Summarize cached coverage without disclosing paths or service identifiers.
    pub fn serato_status(&self) -> Result<Value> {
        let inventory = self.inventory()?.unwrap_or_default();
        let (time,count,both):(Option<String>,i64,i64)=self.0.query_row(
            "SELECT (SELECT synced_at FROM catalog_sync), count(*),count(CASE WHEN bpm IS NOT NULL AND musical_key IS NOT NULL THEN 1 END) FROM catalog_assets",
            [],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
        let total = |state| {
            inventory
                .values()
                .filter(|a| a.availability == state)
                .count()
        };
        Ok(
            json!({"synced_at":time,"assets":count,"with_bpm_and_key":both,"matched":inventory.len(),
            "local":total(Availability::Local),"streaming":total(Availability::Streaming),
            "missing":total(Availability::Missing),"unknown":total(Availability::Unknown)}),
        )
    }

    /// Look up source rows without adding them to the recommendation pool.
    pub fn serato_search(&self, query: &str) -> Result<Value> {
        ensure!(!query.trim().is_empty(), "provide a title or artist");
        let mut q=self.0.prepare("SELECT a.*,t.canonical FROM catalog_assets a
            LEFT JOIN recordings r ON r.match_key_v1=a.match_key LEFT JOIN recording_targets t ON t.id=r.id
            WHERE instr(lower(json_extract(a.track,'$.title') || ' ' || json_extract(a.track,'$.artists')),lower(?1))>0
            ORDER BY a.id LIMIT 100")?;
        let mut rows = q.query([query])?;
        let mut result = Vec::new();
        while let Some(row) = rows.next()? {
            let track: Track = serde_json::from_str(&row.get::<_, String>("track")?)?;
            result.push(json!({"asset_id":row.get::<_,i64>("id")?, "track":track,
                "recording_id":row.get::<_,Option<String>>("canonical")?,
                "bpm":row.get::<_,Option<f64>>("bpm")?,"key":row.get::<_,Option<String>>("musical_key")?,
                "availability":availability(row)?}));
        }
        Ok(Value::Array(result))
    }

    /// List selectable static crates without expanding the pool.
    pub fn serato_crates(&self) -> Result<Value> {
        let mut q = self.0.prepare(
            "SELECT c.id,c.name,count(*) FROM catalog_crates c
            JOIN catalog_members m ON m.crate_id=c.id GROUP BY c.id ORDER BY c.name",
        )?;
        let rows=q.query_map([],|r|Ok(json!({"id":r.get::<_,i64>(0)?,"name":r.get::<_,String>(1)?,"assets":r.get::<_,i64>(2)?})))?;
        Ok(Value::Array(rows.collect::<rusqlite::Result<_>>()?))
    }

    /// Explicitly admit one asset without creating an observation.
    pub fn add_asset(&mut self, id: i64) -> Result<Value> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (recording, _) = admit(&tx, id, "added")?;
        let canonical: String = tx.query_row(
            "SELECT canonical FROM recording_targets WHERE id=?1",
            [recording],
            |r| r.get(0),
        )?;
        tx.commit()?;
        Ok(json!({"recording_id":canonical}))
    }

    /// Admit identified static crate members, ignoring order and reporting incomplete credits.
    pub fn import_crate(&mut self, id: i64) -> Result<Value> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut q=tx.prepare("SELECT asset_id,match_key IS NOT NULL FROM catalog_members JOIN catalog_assets ON id=asset_id WHERE crate_id=?1")?;
        let members = q
            .query_map([id], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, bool>(1)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        drop(q);
        ensure!(!members.is_empty(), "unknown or empty static crate");
        let mut skipped = 0;
        for (asset, identified) in &members {
            if *identified {
                admit(&tx, *asset, "crate")?;
            } else {
                skipped += 1;
            }
        }
        tx.commit()?;
        Ok(json!({"crate_id":id,"members":members.len(),"skipped":skipped}))
    }

    /// Confirm a catalog play and admit its recording in the same transaction.
    pub fn play_asset(&mut self, asset: i64, deck: Option<u8>) -> Result<Session> {
        self.edit_session(|db, id| {
            let (recording, track) = admit(db, asset, "play")?;
            db.execute(
                "INSERT INTO session_steps(session_id,deck,recording_id,track) VALUES(?1,?2,?3,?4)",
                params![id, deck, recording, track],
            )?;
            Ok(())
        })
    }
}

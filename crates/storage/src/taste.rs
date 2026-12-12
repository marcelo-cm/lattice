use anyhow::{Result, ensure};
use lattice_core::taste::{Rating, Taste, TransitionPreference, artist_key};
use rusqlite::{Connection, params};

use crate::Library;

impl Library {
    pub(super) fn migrate_v3(tx: &Connection) -> Result<()> {
        tx.execute_batch(
            "CREATE TABLE transition_preferences (
                 from_id TEXT NOT NULL,
                 to_id TEXT NOT NULL,
                 liked INTEGER CHECK (liked IN (0, 1)),
                 note TEXT,
                 PRIMARY KEY (from_id, to_id)
             ) STRICT;
             PRAGMA user_version = 3;",
        )?;
        Ok(())
    }

    /// Rate one direction without replacing its note.
    pub fn rate_move(&self, from: &str, to: &str, rating: Rating) -> Result<()> {
        let changed = self.0.execute(
            "INSERT INTO transition_preferences (from_id, to_id, liked)
             SELECT coalesce(p.from_id,a.canonical),coalesce(p.to_id,b.canonical),?3
             FROM recording_targets a CROSS JOIN recording_targets b
             LEFT JOIN effective_moves p ON p.start=a.canonical AND p.end_id=b.canonical
             WHERE a.id=?1 AND b.id=?2
             ON CONFLICT(from_id, to_id) DO UPDATE SET liked = excluded.liked",
            params![from, to, matches!(rating, Rating::Like)],
        )?;
        ensure!(changed == 1, "unknown recording in transition");
        Ok(())
    }

    /// Replace the note without changing the rating.
    pub fn note_move(&self, from: &str, to: &str, note: &str) -> Result<()> {
        ensure!(!note.trim().is_empty(), "provide a nonempty note");
        let changed = self.0.execute(
            "INSERT INTO transition_preferences (from_id, to_id, note)
             SELECT coalesce(p.from_id,a.canonical),coalesce(p.to_id,b.canonical),?3
             FROM recording_targets a CROSS JOIN recording_targets b
             LEFT JOIN effective_moves p ON p.start=a.canonical AND p.end_id=b.canonical
             WHERE a.id=?1 AND b.id=?2
             ON CONFLICT(from_id, to_id) DO UPDATE SET note = excluded.note",
            [from, to, note.trim()],
        )?;
        ensure!(changed == 1, "unknown recording in transition");
        Ok(())
    }

    /// Remove both the rating and note for this direction.
    pub fn clear_move(&self, from: &str, to: &str) -> Result<()> {
        self.0.execute(
            "DELETE FROM transition_preferences WHERE (from_id,to_id) IN
             (SELECT from_id,to_id FROM effective_moves WHERE start=(SELECT canonical FROM recording_targets WHERE id=?1)
             AND end_id=(SELECT canonical FROM recording_targets WHERE id=?2))",
            [from, to],
        )?;
        Ok(())
    }

    pub(super) fn migrate_v2(tx: &Connection) -> Result<()> {
        tx.execute_batch(
            "CREATE TABLE blocked_artists (name TEXT PRIMARY KEY) STRICT;
             CREATE TABLE track_ratings (
                 track_id TEXT PRIMARY KEY,
                 liked INTEGER NOT NULL CHECK (liked IN (0, 1))
             ) STRICT;
             PRAGMA user_version = 2;",
        )?;
        Ok(())
    }

    /// Set or remove a block for a complete artist credit.
    pub fn set_artist_block(&self, name: &str, blocked: bool) -> Result<()> {
        let key = artist_key(name);
        ensure!(!key.is_empty(), "provide an artist name");
        let sql = if blocked {
            "INSERT INTO blocked_artists VALUES (?1) ON CONFLICT DO NOTHING"
        } else {
            "DELETE FROM blocked_artists WHERE name = ?1"
        };
        self.0.execute(sql, [key])?;
        Ok(())
    }

    /// Replace or clear the preference for one recording.
    pub fn rate(&self, id: &str, rating: Option<Rating>) -> Result<()> {
        if let Some(value) = rating {
            self.0.execute(
                "INSERT INTO track_ratings VALUES (coalesce((SELECT r.track_id FROM effective_ratings r
                    JOIN recording_targets t ON r.canonical=t.canonical WHERE t.id=?1),
                    (SELECT canonical FROM recording_targets WHERE id=?1),?1), ?2)
                 ON CONFLICT(track_id) DO UPDATE SET liked = excluded.liked",
                params![id, matches!(value, Rating::Like)],
            )?;
        } else {
            self.0
                .execute("DELETE FROM track_ratings WHERE track_id IN (SELECT track_id FROM effective_ratings
                    WHERE canonical=(SELECT canonical FROM recording_targets WHERE id=?1))", [id])?;
        }
        Ok(())
    }

    /// Read all personal preferences.
    pub fn taste(&self) -> Result<Taste> {
        let mut artists = self.0.prepare("SELECT name FROM blocked_artists")?;
        let blocked_artists = artists
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let mut tracks = self
            .0
            .prepare("SELECT canonical, liked FROM effective_ratings")?;
        let ratings = tracks
            .query_map([], |row| {
                let rating = if row.get::<_, bool>(1)? {
                    Rating::Like
                } else {
                    Rating::Dislike
                };
                Ok((row.get(0)?, rating))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let mut taste = Taste {
            blocked_artists,
            ratings,
            ..Taste::default()
        };
        let mut query = self
            .0
            .prepare("SELECT start, end_id, liked, note FROM effective_moves")?;
        let rows = query.query_map([], |row| {
            let rating = row
                .get::<_, Option<bool>>(2)?
                .map(|liked| if liked { Rating::Like } else { Rating::Dislike });
            let preference = TransitionPreference {
                rating,
                note: row.get(3)?,
            };
            Ok((row.get::<_, String>(0)?, row.get(1)?, preference))
        })?;
        for row in rows {
            let (from, to, preference) = row?;
            taste
                .transitions
                .entry(from)
                .or_default()
                .insert(to, preference);
        }
        Ok(taste)
    }
}

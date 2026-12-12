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
        self.0.execute(
            "INSERT INTO transition_preferences (from_id, to_id, liked) VALUES (?1, ?2, ?3)
             ON CONFLICT(from_id, to_id) DO UPDATE SET liked = excluded.liked",
            params![from, to, matches!(rating, Rating::Like)],
        )?;
        Ok(())
    }

    /// Replace the note without changing the rating.
    pub fn note_move(&self, from: &str, to: &str, note: &str) -> Result<()> {
        ensure!(!note.trim().is_empty(), "provide a nonempty note");
        self.0.execute(
            "INSERT INTO transition_preferences (from_id, to_id, note) VALUES (?1, ?2, ?3)
             ON CONFLICT(from_id, to_id) DO UPDATE SET note = excluded.note",
            [from, to, note.trim()],
        )?;
        Ok(())
    }

    /// Remove both the rating and note for this direction.
    pub fn clear_move(&self, from: &str, to: &str) -> Result<()> {
        self.0.execute(
            "DELETE FROM transition_preferences WHERE from_id = ?1 AND to_id = ?2",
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
                "INSERT INTO track_ratings VALUES (?1, ?2)
                 ON CONFLICT(track_id) DO UPDATE SET liked = excluded.liked",
                params![id, matches!(value, Rating::Like)],
            )?;
        } else {
            self.0
                .execute("DELETE FROM track_ratings WHERE track_id = ?1", [id])?;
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
            .prepare("SELECT track_id, liked FROM track_ratings")?;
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
            .prepare("SELECT from_id, to_id, liked, note FROM transition_preferences")?;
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

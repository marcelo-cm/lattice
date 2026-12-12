use anyhow::{Result, ensure};
use lattice_core::taste::{Rating, Taste, artist_key};
use rusqlite::{Connection, params};

use crate::Library;

impl Library {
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
        Ok(Taste {
            blocked_artists,
            ratings,
        })
    }
}

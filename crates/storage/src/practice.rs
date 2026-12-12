// Practice selects evidence. Serato observation never imports it.
use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use lattice_core::set::{Selection, SetDocument, SetOrigin};
use lattice_core::track::match_key_v1;
use rusqlite::{Connection, TransactionBehavior};
use serde_json::{Value, json};

use crate::Library;
use crate::recordings;

#[derive(Default)]
struct Evidence {
    directions: BTreeSet<(String, String)>,
    entries: BTreeSet<(String, String)>,
}

// Keep gaps in the window. The bindings include entry decisions and the
// redirect view follows recording merges without re-matching saved metadata.
fn evidence(db: &Connection, session: &str) -> Result<Evidence> {
    let mut query = db.prepare_cached(
        "SELECT s.id, s.source_url != ?1,
                lag(t.canonical) OVER sequence, t.canonical,
                lag(e.value->>'key') OVER sequence, e.value->>'key'
         FROM sets s JOIN json_each(s.document,'$.entries') e
         LEFT JOIN entry_bindings b ON b.set_id=s.id AND b.entry_key=(e.value->>'key')
         LEFT JOIN recording_targets t ON t.id=b.recording_id
         WHERE s.source_url=?1 OR instr(s.source_url,?1 || '/practice/')=1
         WINDOW sequence AS (PARTITION BY s.id ORDER BY e.key)
         ORDER BY 2,s.id,e.key",
    )?;
    let mut rows = query.query([session])?;
    let mut saved = Evidence::default();
    while let Some(row) = rows.next()? {
        let (Some(from), Some(to)) = (
            row.get::<_, Option<String>>(2)?,
            row.get::<_, Option<String>>(3)?,
        ) else {
            continue;
        };
        let new_direction = saved.directions.insert((from, to));
        let new_entries = saved.entries.insert((row.get(4)?, row.get(5)?));
        // A full performance can repeat a move. A practice promotion cannot
        // duplicate a performance or another draft, in either import order.
        ensure!(
            !row.get::<_, bool>(1)? || (new_direction && new_entries),
            "overlapping Serato evidence in set {} for {session}. Review the practice instead of importing overlapping history",
            row.get::<_, i64>(0)?
        );
    }
    Ok(saved)
}

pub(super) fn validate(db: &Connection) -> Result<()> {
    let mut query = db.prepare(
        "SELECT DISTINCT substr(source_url,1,instr(source_url,'/practice/')-1)
         FROM sets WHERE source_url GLOB 'serato://*/practice/*'",
    )?;
    for session in query.query_map([], |row| row.get::<_, String>(0))? {
        evidence(db, &session?)?;
    }
    Ok(())
}

/// One direction in practice review, in first-attempt order.
pub struct PracticeGroup {
    /// Zero-based positions of the outgoing plays in the original draft.
    pub positions: Vec<usize>,
    /// This Serato session already contributed the direction.
    pub saved: bool,
}

fn identities(db: &Connection, set: &SetDocument) -> Result<Vec<Option<String>>> {
    set.entries
        .iter()
        .map(|entry| {
            let Selection::Candidate(key) = &entry.selected else {
                return Ok(None);
            };
            let track = entry
                .candidates
                .get(key)
                .context("missing selected recording")?;
            if track.needs_source_key() {
                return Ok(None);
            }
            let key = match_key_v1(track, "", "")?;
            let id = recordings::canonical(db, &key)?;
            Ok(Some(id.unwrap_or_else(|| format!("serato:{key}"))))
        })
        .collect()
}

fn practice_groups(db: &Connection, draft: &SetDocument) -> Result<Vec<PracticeGroup>> {
    let url = &draft
        .sources
        .get("serato")
        .context("missing Serato source")?
        .url;
    let (session, _) = url
        .split_once("/practice/")
        .context("expected a practice export")?;
    ensure!(
        session.starts_with("serato://")
            && draft.primary_source == "serato"
            && matches!(draft.origin, SetOrigin::Personal),
        "expected a Serato practice export"
    );
    let saved = evidence(db, session)?;
    let ids = identities(db, draft)?;
    let mut groups: Vec<PracticeGroup> = Vec::new();
    let mut indices = BTreeMap::new();
    for (i, pair) in ids.windows(2).enumerate() {
        let mut index = groups.len();
        let mut kept = false;
        if let [Some(from), Some(to)] = pair {
            let direction = (from.clone(), to.clone());
            kept = saved.directions.contains(&direction)
                || saved.entries.contains(&(
                    draft.entries[i].key.clone(),
                    draft.entries[i + 1].key.clone(),
                ));
            index = *indices.entry(direction).or_insert(index);
        }
        if index == groups.len() {
            groups.push(PracticeGroup {
                positions: vec![i],
                saved: kept,
            });
        } else {
            groups[index].positions.push(i);
            groups[index].saved |= kept;
        }
    }
    Ok(groups)
}

impl Library {
    /// Group repeated attempts without joining across unresolved plays.
    pub fn practice_groups(&self, draft: &SetDocument) -> Result<Vec<PracticeGroup>> {
        practice_groups(&self.0, draft)
    }

    /// Save contiguous runs atomically. Skipped pairs never join their neighbors.
    pub fn keep_practice(&mut self, input: &str, selected: &BTreeSet<usize>) -> Result<usize> {
        let draft = SetDocument::parse(input).map_err(anyhow::Error::msg)?;
        let mut document: Value = serde_json::from_str(input)?;
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let groups = practice_groups(&tx, &draft)?;
        ensure!(
            selected
                .last()
                .is_none_or(|i| *i < draft.entries.len().saturating_sub(1)),
            "invalid transition"
        );
        let mut pending = groups
            .iter()
            .filter(|group| !group.saved)
            .filter_map(|group| {
                group
                    .positions
                    .iter()
                    .copied()
                    .find(|i| selected.contains(i))
            })
            .collect::<BTreeSet<_>>()
            .into_iter()
            .peekable();
        let entries = document["entries"].take();
        let url = document["sources"]["serato"]["url"]
            .as_str()
            .context("missing URL")?
            .to_owned();
        let mut count = 0;
        while let Some(start) = pending.next() {
            let mut end = start;
            while pending.next_if_eq(&(end + 1)).is_some() {
                end += 1;
            }
            let run = &draft.entries[start..=end + 1];
            ensure!(
                run.iter().all(|e| match &e.selected {
                    Selection::Candidate(key) =>
                        e.candidates.get(key).is_some_and(|t| !t.needs_source_key()),
                    Selection::Unresolved => false,
                }),
                "cannot keep an unresolved transition"
            );
            document["entries"] = Value::Array(
                entries.as_array().context("missing entries")?[start..=end + 1].to_vec(),
            );
            document["sources"]["serato"]["url"] =
                json!(format!("{url}/keep/{}-{}", start + 1, end + 1));
            document["title"] = json!(format!(
                "{} · transitions {}–{}",
                draft.title,
                start + 1,
                end + 1
            ));
            Self::import_in(&tx, &document.to_string(), None)?;
            count += end - start + 1;
        }
        tx.commit()?;
        Ok(count)
    }
}

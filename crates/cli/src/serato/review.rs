use std::collections::BTreeSet;
use std::io::{self, IsTerminal, Write};
use std::path::Path;

use anyhow::{Context, Result, ensure};
use lattice_core::set::{Entry, Selection, SetDocument};
use lattice_storage::Library;
use unicode_width::UnicodeWidthChar;

fn label(entry: &Entry) -> Option<(String, String)> {
    let Selection::Candidate(key) = &entry.selected else {
        return None;
    };
    let track = entry.candidates.get(key)?;
    if track.needs_source_key() {
        return None;
    }
    let mut title = track.title.clone();
    if let Some(version) = &track.version {
        title.push_str(&format!(" ({version})"));
    }
    let mut artists = track.artists.join(", ");
    if !track.featured_artists.is_empty() {
        artists.push_str(&format!(" ft. {}", track.featured_artists.join(", ")));
    }
    Some((title, artists))
}

fn column(text: &str) -> String {
    let mut result = String::new();
    let mut width = 0;
    for c in text.replace(char::is_control, " ").chars() {
        let next = width + c.width().unwrap_or(0);
        if next > 30 {
            result.push('…');
            width += 1;
            break;
        }
        result.push(c);
        width = next;
    }
    result.push_str(&" ".repeat(31 - width));
    result
}

pub(super) fn run(library: &mut Library, file: &Path) -> Result<String> {
    let input = std::fs::read_to_string(file).context("cannot read practice file")?;
    review(library, &input, &BTreeSet::new(), io::stdin().lines())
}

pub(crate) fn review(
    library: &mut Library,
    input: &str,
    marked: &BTreeSet<(String, String)>,
    mut lines: impl Iterator<Item = io::Result<String>>,
) -> Result<String> {
    let draft = SetDocument::parse(input).map_err(anyhow::Error::msg)?;
    ensure!(
        draft.entries.len() >= 2,
        "practice needs at least two plays"
    );
    let groups = library.practice_groups(&draft)?;
    let saved = groups.iter().filter(|group| group.saved).count();
    let tracks: Vec<_> = draft.entries.iter().map(label).collect();
    let eligible: BTreeSet<_> = groups
        .iter()
        .enumerate()
        .filter(|(_, group)| {
            let start = group.positions[0];
            !group.saved && tracks[start].is_some() && tracks[start + 1].is_some()
        })
        .map(|(i, _)| i)
        .collect();
    let mut keep: BTreeSet<usize> = eligible
        .iter()
        .copied()
        .filter(|&i| {
            groups[i].positions.iter().any(|&p| {
                marked.contains(&(
                    draft.entries[p].key.clone(),
                    draft.entries[p + 1].key.clone(),
                ))
            })
        })
        .collect();
    let mut message = String::new();
    let terminal = io::stdout().is_terminal() && io::stdin().is_terminal();
    loop {
        let mut out = io::stdout().lock();
        if terminal {
            write!(out, "\x1b[H\x1b[J")?;
        }
        writeln!(
            out,
            "\n  LATTICE   /   Practice review       {} plays   ·   {} selected   ·   {} saved",
            tracks.len(),
            keep.len(),
            saved
        )?;
        writeln!(out, "  {}\n", draft.title.replace(char::is_control, " "))?;
        let unknown = ("Unresolved".to_owned(), String::new());
        for (i, group) in groups.iter().enumerate() {
            let start = group.positions[0];
            let pair = &tracks[start..=start + 1];
            let mark = if group.saved {
                " ✓ "
            } else if keep.contains(&i) {
                "[x]"
            } else if eligible.contains(&i) {
                "[ ]"
            } else {
                " — "
            };
            let (from, artist) = pair[0].as_ref().unwrap_or(&unknown);
            let (to, next) = pair[1].as_ref().unwrap_or(&unknown);
            writeln!(
                out,
                "  {:2}  {mark}  {} →  {}",
                i + 1,
                column(from),
                column(to).trim_end()
            )?;
            let attempts = match group.positions.len() {
                1 => String::new(),
                n => format!("×{n}"),
            };
            writeln!(
                out,
                "      {attempts:>3}  {}    {}",
                column(artist),
                column(next).trim_end()
            )?;
        }
        writeln!(
            out,
            "\n  Toggle by number (1 3 4)   ·   all   none   save   quit"
        )?;
        writeln!(out, "  {message}")?;
        write!(out, "  › ")?;
        out.flush()?;
        drop(out);
        let Some(line) = lines.next().transpose()? else {
            return Ok("Review closed without saving.".into());
        };
        message.clear();
        match line.trim() {
            "quit" | "q" => return Ok("Review closed without saving.".into()),
            "save" if keep.is_empty() => message.push_str("Select at least one transition first."),
            "save" => {
                let positions = keep.iter().map(|&i| groups[i].positions[0]).collect();
                let count = library.keep_practice(input, &positions)?;
                let noun = if count == 1 {
                    "transition"
                } else {
                    "transitions"
                };
                return Ok(format!(
                    "Saved {count} new personal {noun}. Ratings unchanged."
                ));
            }
            "all" => keep.clone_from(&eligible),
            "none" => keep.clear(),
            "" => {}
            other => {
                let numbers: Option<BTreeSet<_>> = other
                    .split_whitespace()
                    .map(|s| {
                        s.parse::<usize>()
                            .ok()?
                            .checked_sub(1)
                            .filter(|n| eligible.contains(n))
                    })
                    .collect();
                if let Some(numbers) = numbers {
                    keep = keep.symmetric_difference(&numbers).copied().collect();
                } else {
                    message.push_str("Choose numbered rows with checkboxes. Selection unchanged.");
                }
            }
        }
    }
}

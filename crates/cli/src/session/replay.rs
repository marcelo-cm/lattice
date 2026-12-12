use std::io::{self, BufRead, IsTerminal, Write};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

use anyhow::{Result, bail, ensure};
use lattice_core::session::{Replay, SetId};
use lattice_storage::{Library, SetSummary};
use serde_json::json;

use crate::track::track_label;

use super::recommend::Engine;

const HELP: &str = "Enter / next · play · pause · seek N · restart · quit";
const INTERVAL: Duration = Duration::from_secs(3);

fn select(library: &Library, query: &str) -> Result<SetSummary> {
    let query = query.trim().to_lowercase();
    ensure!(!query.is_empty(), "provide a set number or title");
    let sets = library.list()?;
    let mut partial = Vec::new();
    for set in sets {
        if set.id.to_string() == query || set.portable_id == query {
            return Ok(set);
        }
        if set.title.to_lowercase().contains(&query) {
            partial.push(set);
        }
    }
    if partial.iter().any(|s| s.title.to_lowercase() == query) {
        partial.retain(|s| s.title.to_lowercase() == query);
    }
    match partial.len() {
        0 => bail!("no matching set. Run lattice sets list"),
        1 => Ok(partial.remove(0)),
        _ => bail!("multiple sets match. Use a number from lattice sets list"),
    }
}

fn display(
    set: &SetSummary,
    replay: &Replay,
    engine: &Engine,
    playing: bool,
    terminal: bool,
) -> Result<()> {
    let (current, previous) = replay.focus();
    let results = engine.rank(replay.history().iter().map(|step| &step.event));
    let step = replay.step();
    let position = replay.position();
    let total = replay.total();
    let state = if position == total {
        "ended"
    } else if playing {
        "playing"
    } else {
        "paused"
    };
    let mut out = io::stdout().lock();
    if terminal {
        let time = step.marker_ms.map_or_else(
            || "--:--".into(),
            |ms| format!("{:02}:{:02}", ms / 60000, ms / 1000 % 60),
        );
        let label = step.event.play().map_or_else(
            || "Unknown track · gap".into(),
            |(_, track)| track_label(track),
        );
        writeln!(out, "{position:>3}/{total}  {time}  {label}  · {state}")?;
        writeln!(out, "{}", results.terminal(current.is_some()))?;
    } else {
        let frame = json!({
            "mode":"replay", "set_id":set.id, "portable_id":set.portable_id, "title":set.title,
            "position":position, "total":total, "state":state,
            "entry_key":step.entry_key, "marker_ms":step.marker_ms,
            "current":current, "previous":previous,
            "suggestions":results.suggestions, "personal":results.personal,
            "availability":results.availability, "excluded_set_id":set.portable_id,
        });
        writeln!(out, "{frame}")?;
    }
    out.flush()?;
    Ok(())
}

pub(super) fn run(library: &Library, query: &str, terminal: bool) -> Result<String> {
    let set = select(library, query)?;
    let mut replay = library.replay(SetId(set.id))?;
    let engine = Engine::load(library, Some(SetId(set.id)))?;
    if terminal {
        println!(
            "Replay · {}\n{HELP}",
            set.title.replace(char::is_control, " ")
        );
    }
    let interactive = io::stdin().is_terminal();
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines() {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let mut playing = false;
    loop {
        playing &= replay.position() < replay.total();
        display(&set, &replay, &engine, playing, terminal)?;
        let input = if playing {
            match rx.recv_timeout(INTERVAL) {
                Ok(line) => line?,
                Err(RecvTimeoutError::Timeout) => {
                    replay.advance();
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
        } else if let Ok(line) = rx.recv() {
            line?
        } else {
            break;
        };
        let parts = input.split_whitespace().collect::<Vec<_>>();
        match parts.as_slice() {
            [] | ["next"] => {
                playing = false;
                replay.advance();
            }
            ["play"] => playing = true,
            ["pause"] => playing = false,
            ["restart"] => {
                replay.seek(1);
                playing = false;
            }
            ["seek", n] if n.parse().is_ok_and(|position| replay.seek(position)) => playing = false,
            ["quit"] => break,
            _ if interactive => eprintln!("Use positions 1–{}. {HELP}", replay.total()),
            _ => bail!("invalid replay command or position. {HELP}"),
        }
    }
    Ok(String::new())
}

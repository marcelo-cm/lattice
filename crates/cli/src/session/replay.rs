use std::io::{self, IsTerminal, Write};
use std::sync::mpsc::RecvTimeoutError;
use std::time::Duration;

use anyhow::{Result, bail, ensure};
use lattice_core::session::{Replay, SetId};
use lattice_storage::{Library, SetSummary};
use serde_json::json;

use crate::track::track_label;

use super::live;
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
    state: &str,
    terminal: bool,
    dashboard: bool,
) -> Result<()> {
    let (current, previous) = replay.focus();
    let history = replay.history().iter().map(|step| &step.event);
    let step = replay.step();
    let position = replay.position();
    let total = replay.total();
    if terminal {
        let time = step.marker_ms.map_or_else(
            || "--:--".into(),
            |ms| format!("{:02}:{:02}", ms / 60000, ms / 1000 % 60),
        );
        if dashboard {
            let title = set.title.replace(char::is_control, " ");
            let source = format!("Replay · {title} · {position}/{total} · {time}");
            return live::draw(
                engine,
                history,
                &source,
                state,
                &format!("{HELP} · stale"),
                "",
            );
        }
        let mut out = io::stdout().lock();
        let label = step.event.play().map_or_else(
            || "Unknown track · gap".into(),
            |(_, track)| track_label(track),
        );
        writeln!(out, "{position:>3}/{total}  {time}  {label}  · {state}")?;
        writeln!(out, "{}", engine.rank(history).terminal(current.is_some()))?;
        out.flush()?;
    } else {
        let results = engine.rank(history);
        let mut frame = json!({
            "mode":"replay", "set_id":set.id, "portable_id":set.portable_id, "title":set.title,
            "position":position, "total":total, "state":state,
            "entry_key":step.entry_key, "marker_ms":step.marker_ms,
            "current":current, "previous":previous,
            "suggestions":results.suggestions, "personal":results.personal,
            "compatible":results.compatible,
            "availability":results.availability, "excluded_set_id":set.portable_id,
        });
        if state == "stale" {
            frame["suggestions"] = json!([]);
            frame["compatible"] = json!([]);
        }
        let mut out = io::stdout().lock();
        writeln!(out, "{frame}")?;
        out.flush()?;
    }
    Ok(())
}

pub(super) fn run(
    library: &Library,
    query: &str,
    terminal: bool,
    dashboard: bool,
) -> Result<String> {
    let set = select(library, query)?;
    let mut replay = library.replay(SetId(set.id))?;
    let engine = Engine::load(library, Some(SetId(set.id)))?;
    if terminal && !dashboard {
        println!(
            "Replay · {}\n{HELP}",
            set.title.replace(char::is_control, " ")
        );
    }
    let interactive = io::stdin().is_terminal();
    let rx = live::input();
    let mut state = "paused";
    loop {
        if replay.position() == replay.total() && state != "stale" {
            state = "ended";
        }
        display(&set, &replay, &engine, state, terminal, dashboard)?;
        let input = if state == "playing" {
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
                state = "paused";
                replay.advance();
            }
            ["stale"] if dashboard => state = "stale",
            ["play"] if state != "stale" => state = "playing",
            ["pause"] if state != "stale" => state = "paused",
            ["restart"] => {
                replay.seek(1);
                state = "paused";
            }
            ["seek", n] if n.parse().is_ok_and(|position| replay.seek(position)) => {
                state = "paused"
            }
            ["quit"] => break,
            _ if interactive => eprintln!("Use positions 1–{}. {HELP}", replay.total()),
            _ => bail!("invalid replay command or position. {HELP}"),
        }
    }
    Ok(String::new())
}

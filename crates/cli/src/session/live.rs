use std::io::{self, BufRead, IsTerminal, Write};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::Duration;

use anyhow::{Result, bail, ensure};
use lattice_core::session::{Session, SessionEvent};
use lattice_storage::Library;
use serde_json::json;

use crate::track::track_label;

use super::confirm;
use super::recommend::Engine;

const IDLE: Duration = Duration::from_secs(120);
const HELP: &str = "play TITLE · play asset:ID · gap · undo · Enter refresh · quit";

pub(super) fn input() -> Receiver<io::Result<String>> {
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines() {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    rx
}

pub(super) fn draw<'a>(
    engine: &Engine,
    history: impl DoubleEndedIterator<Item = &'a SessionEvent> + Clone,
    source: &str,
    state: &str,
    help: &str,
    panel: &str,
) -> Result<()> {
    let mut recent = history.clone().rev();
    let current = recent.next().and_then(SessionEvent::play);
    let mut out = io::stdout().lock();
    if out.is_terminal() && io::stdin().is_terminal() {
        write!(out, "\x1b[H\x1b[J")?;
    }
    writeln!(out, "  LATTICE    {source}    /    {state}\n")?;
    if !panel.is_empty() {
        writeln!(out, "{panel}\n")?;
    }
    let previous: Vec<_> = recent.take(3).collect();
    if !previous.is_empty() {
        writeln!(out, "  RECENT")?;
        for event in previous.into_iter().rev() {
            let label = event
                .play()
                .map_or_else(|| "Unknown · gap".into(), |(_, track)| track_label(track));
            writeln!(out, "    {label}")?;
        }
        writeln!(out)?;
    }
    writeln!(out, "  CURRENT")?;
    if let Some((id, track)) = current {
        writeln!(out, "  ◉ {}", track_label(track))?;
        if let Some(asset) = engine.metadata(&id.0) {
            let bpm = asset.bpm.map_or_else(|| "—".into(), |v| format!("{v:.1}"));
            let key = asset
                .key
                .as_deref()
                .unwrap_or("—")
                .replace(char::is_control, " ");
            writeln!(out, "    {bpm} BPM  ·  {key}  ·  {:?}", asset.availability)?;
        } else {
            writeln!(out, "    BPM, key and availability unknown")?;
        }
    } else {
        writeln!(out, "    No confirmed recording")?;
    }
    if state == "stale" && !panel.is_empty() {
        writeln!(out, "\n  Waiting for a fresh Serato play.")?;
    } else if state == "stale" {
        writeln!(
            out,
            "\n  Input stale · confirm the current position to resume suggestions."
        )?;
    } else {
        writeln!(
            out,
            "\n{}",
            engine.rank(history).terminal(current.is_some())
        )?;
    }
    writeln!(out, "\n  {help}")?;
    out.flush()?;
    Ok(())
}

fn update(library: &mut Library, command: &str) -> Result<Session> {
    match command {
        "" => library.session_status(None),
        "gap" => library.advance_session(None, None),
        "undo" => library.undo_session_step(),
        _ => match command.strip_prefix("play ") {
            Some(track) => confirm(library, track.trim(), None),
            None => bail!("unknown command. {HELP}"),
        },
    }
}

pub(super) fn manual(library: &mut Library, terminal: bool) -> Result<String> {
    let mut session = library.session_status(None)?;
    ensure!(
        session.ended_at.is_none(),
        "no active session. Run lattice session start"
    );
    let rx = input();
    let mut stale = false;
    loop {
        let engine = Engine::load(library, None)?;
        let history = session.steps.iter().map(|step| &step.event);
        let state = if stale { "stale" } else { "manual" };
        if terminal {
            let source = format!("Session {} · {} plays", session.id.0, session.play_count());
            draw(&engine, history, &source, state, HELP, "")?;
        } else {
            let (current, previous) = session.focus();
            let mut frame = json!(engine.rank(history));
            frame["mode"] = json!("manual");
            frame["session_id"] = json!(session.id);
            frame["state"] = json!(state);
            frame["current"] = json!(current);
            frame["previous"] = json!(previous);
            if stale {
                frame["suggestions"] = json!([]);
                frame["compatible"] = json!([]);
            }
            let mut out = io::stdout().lock();
            writeln!(out, "{frame}")?;
            out.flush()?;
        }
        loop {
            let input = match rx.recv_timeout(IDLE) {
                Ok(line) => line?,
                Err(RecvTimeoutError::Disconnected) => return Ok(String::new()),
                Err(RecvTimeoutError::Timeout) if stale => continue,
                Err(RecvTimeoutError::Timeout) => {
                    stale = true;
                    break;
                }
            };
            let command = input.trim();
            if command == "quit" {
                return Ok(String::new());
            }
            match update(library, command) {
                Ok(updated) => {
                    ensure!(updated.ended_at.is_none(), "session ended");
                    session = updated;
                    stale = false;
                    break;
                }
                Err(error) if io::stdin().is_terminal() => eprintln!("{error:#}"),
                Err(error) => return Err(error),
            }
        }
    }
}

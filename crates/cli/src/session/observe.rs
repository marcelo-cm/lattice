use std::io::{self, Write};
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::Result;
use lattice_storage::{Library, SeratoFrame};
use serde_json::json;

use crate::serato::master_path;

use super::live;
use super::recommend::Engine;

const POLL: Duration = Duration::from_secs(1);
const MAX_AGE_SECONDS: i64 = 600;

fn stale(started_at: i64) -> bool {
    let Ok(now) = SystemTime::now().duration_since(UNIX_EPOCH) else {
        return true;
    };
    let Ok(now) = i64::try_from(now.as_secs()) else {
        return true;
    };
    !(now - MAX_AGE_SECONDS..=now).contains(&started_at)
}

fn display(
    engine: &Engine,
    frame: Option<&SeratoFrame>,
    state: &str,
    reason: &str,
    terminal: bool,
    once: bool,
) -> Result<()> {
    let events = frame.map_or(&[][..], |f| f.events.as_slice());
    let history = if state == "provisional" { events } else { &[] };
    if terminal {
        let mut source = String::from("Serato · provisional");
        if let Some(f) = frame {
            let deck = f.deck.replace(char::is_control, " ");
            source.push_str(&format!(" · deck {deck} · entry {}", f.entry_id));
            if state == "gap" || state == "stale" {
                source.push_str(&format!(" · {}", f.title.replace(char::is_control, " ")));
            }
        }
        if !reason.is_empty() {
            source.push_str(&format!(" · {}", reason.replace(char::is_control, " ")));
        }
        let help = if once {
            "Read only"
        } else {
            "Read only · quit / Ctrl-C"
        };
        return live::draw(engine, history.iter(), &source, state, help);
    }
    let mut output = json!(engine.rank(history.iter()));
    output["mode"] = json!("serato");
    output["provisional"] = json!(true);
    output["state"] = json!(state);
    output["reason"] = json!((!reason.is_empty()).then_some(reason));
    output["session_id"] = json!(frame.map(|f| f.session_id));
    output["entry_id"] = json!(frame.map(|f| f.entry_id));
    output["source_title"] = json!(frame.map(|f| &f.title));
    output["deck"] = json!(frame.map(|f| &f.deck));
    output["started_at"] = json!(frame.map(|f| f.started_at));
    let current = history.last().filter(|e| e.play().is_some());
    output["current"] = json!(current);
    output["current_asset"] = json!(
        current
            .and_then(|e| e.play())
            .and_then(|(id, _)| engine.metadata(&id.0))
    );
    output["previous"] = json!(history.iter().rev().nth(1).filter(|e| e.play().is_some()));
    let mut out = io::stdout().lock();
    writeln!(out, "{output}")?;
    out.flush()?;
    Ok(())
}

pub(super) fn run(library: &Library, terminal: bool, once: bool) -> Result<String> {
    let path = master_path()?;
    let engine = Engine::load(library, None)?;
    let mut rx = (!once).then(live::input);
    let mut previous = None;
    loop {
        let observation = library.observe_serato(&path);
        let (state, reason) = match &observation {
            Err(error) => ("stale", format!("{error:#}")),
            Ok(None) => ("waiting", "No open played entry".into()),
            Ok(Some(f)) if stale(f.started_at) => {
                ("stale", "Start time outside the last ten minutes".into())
            }
            Ok(Some(f)) if f.events.last().and_then(|e| e.play()).is_none() => {
                ("gap", "Unresolved play".into())
            }
            Ok(Some(_)) => ("provisional", String::new()),
        };
        let frame = observation.as_ref().ok().and_then(Option::as_ref);
        let source = frame.map(|f| {
            json!([
                f.session_id,
                f.entry_id,
                f.started_at,
                f.deck,
                f.title,
                f.events
            ])
        });
        let change = (state, reason.clone(), source);
        if previous.as_ref() != Some(&change) {
            display(&engine, frame, state, &reason, terminal, once)?;
            previous = Some(change);
        }
        if once {
            break;
        }
        if let Some(input) = &rx {
            match input.recv_timeout(POLL) {
                Ok(line) => {
                    if line?.trim() == "quit" {
                        break;
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => rx = None,
            }
        } else {
            std::thread::sleep(POLL);
        }
    }
    Ok(String::new())
}

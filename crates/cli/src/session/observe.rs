use std::io::{self, Write};
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::Result;
use lattice_storage::{Library, SeratoFrame, SeratoObserver};
use serde_json::json;

use crate::serato::master_path;
use crate::serato::review;

use super::audio::Recorder;
use super::capture::Log;
use super::live;
use super::midi::Listener;
use super::practice::Practice;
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
    help: &str,
    panel: &str,
) -> Result<()> {
    let events = frame.map_or(&[][..], |f| f.events.as_slice());
    let history = if state == "provisional" { events } else { &[] };
    if terminal {
        let mut source = String::from("Serato · provisional");
        if !panel.is_empty() {
            source = String::from("Serato");
            if let Some(f) = frame {
                source.push_str(&format!(
                    " · deck {}",
                    f.deck.replace(char::is_control, " ")
                ));
            }
        } else if let Some(f) = frame {
            let deck = f.deck.replace(char::is_control, " ");
            source.push_str(&format!(" · deck {deck} · entry {}", f.entry_id));
            if state == "gap" || state == "stale" {
                source.push_str(&format!(" · {}", f.title.replace(char::is_control, " ")));
            }
        }
        if !reason.is_empty() {
            source.push_str(&format!(" · {}", reason.replace(char::is_control, " ")));
        }
        return live::draw(engine, history.iter(), &source, state, help, panel);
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

pub(super) fn run(
    library: &mut Library,
    terminal: bool,
    once: bool,
    log: Option<Log>,
    recorder: Option<Recorder>,
) -> Result<String> {
    let path = master_path()?;
    let mut engine = Engine::load(library, None)?;
    let mut rx = (!once).then(live::input);
    let mut previous = None;
    let mut previous_capture = None;
    let mut observer = SeratoObserver::default();
    let listener = (terminal && !once)
        .then(|| Listener::start(log.clone()))
        .flatten();
    let mut last_decks = None;
    let mut last_panel = String::new();
    let mut practice = Practice::default();
    loop {
        let deadline = Instant::now() + POLL;
        let mut observation = observer.poll(library, &path);
        let captured = observation.as_ref().ok().and_then(Option::as_ref);
        if let Some(log) = &log {
            let played = captured.map(|f| {
                let recording = f
                    .events
                    .last()
                    .filter(|_| !stale(f.started_at))
                    .and_then(|e| e.play())
                    .map(|(id, _)| &id.0);
                json!({
                    "session": f.session_id, "entry": f.entry_id, "deck": f.deck,
                    "title": f.title, "started_at": f.started_at, "recording": recording
                })
            });
            let decks = json!({
                "titles": observer.decks(), "available": observation.is_ok(), "played": played
            });
            if last_decks.as_ref() != Some(&decks) {
                log.record("decks", decks.clone());
                last_decks = Some(decks);
            }
        }
        if terminal && !once {
            let fresh = captured.filter(|f| !stale(f.started_at));
            let capture = fresh.map(|f| json!([f.session_id, f.entry_id, f.events]));
            if previous_capture != capture {
                practice.observe(&path, fresh);
                previous_capture = capture;
            }
        }
        if let (Ok(Some(frame)), Some(deck)) = (
            &mut observation,
            listener.as_ref().and_then(Listener::sole_deck),
        ) {
            frame.focus_deck(deck);
        }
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
                f.events,
                f.current_asset
            ])
        });
        let change = (state, reason.clone(), source);
        let mut redraw = previous.as_ref() != Some(&change);
        if redraw {
            engine.observe(frame);
            if let Some(log) = &log {
                log.record(
                    "focus",
                    json!({
                        "state": state, "entry": frame.map(|f| f.entry_id),
                        "deck": frame.map(|f| &f.deck), "title": frame.map(|f| &f.title)
                    }),
                );
            }
        }
        previous = Some(change);
        loop {
            let mut panel = listener
                .as_ref()
                .map(|device| device.render(observer.decks()))
                .unwrap_or_default();
            if let Some(audio) = &recorder {
                panel.push_str(&format!("\n  {}", audio.status()));
            }
            if redraw || panel != last_panel {
                let mut help = if once {
                    "Read only".to_owned()
                } else {
                    practice.help()
                };
                if let Some(log) = &log {
                    help.push_str(&format!("\n  {} · session feedback", log.status()));
                }
                display(&engine, frame, state, &reason, terminal, &help, &panel)?;
                last_panel = panel;
                redraw = false;
            }
            if once {
                return Ok(String::new());
            }
            let mut wait = deadline.saturating_duration_since(Instant::now());
            if wait.is_zero() {
                break;
            }
            if listener.is_some() {
                wait = wait.min(Duration::from_millis(60));
            }
            if let Some(input) = &rx {
                match input.recv_timeout(wait) {
                    Ok(line) => {
                        match line?.trim() {
                            "quit" => return Ok(String::new()),
                            "m" | "mark" if terminal => practice.toggle(),
                            "end" | "review" if terminal => {
                                if let Some(draft) = practice.finish() {
                                    drop(listener);
                                    drop(recorder);
                                    return review::review(
                                        library,
                                        &draft,
                                        &practice.marked,
                                        input.iter(),
                                    );
                                }
                            }
                            _ => continue,
                        }
                        redraw = true;
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => rx = None,
                }
            } else {
                std::thread::sleep(wait);
            }
        }
    }
}

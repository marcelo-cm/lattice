mod alternatives;
mod audio;
mod capture;
mod evaluate;
mod feedback;
mod live;
mod midi;
mod observe;
mod practice;
mod recommend;
mod replay;

use std::io::{self, IsTerminal};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use clap::{Subcommand, ValueEnum};
use lattice_core::session::{Session, SessionId, SessionStep};
use lattice_storage::Library;
use serde_json::json;

use crate::config::Config;
use crate::track::{resolve, track_label};

#[derive(clap::Args)]
pub struct Args {
    /// Defaults to terminal interactively and JSON when piped.
    #[arg(long, global = true, value_enum)]
    format: Option<Format>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Clone, ValueEnum)]
enum Format {
    Terminal,
    Json,
}

#[derive(Subcommand)]
enum Command {
    /// Show the manual session, rehearse a set or follow provisional Serato input.
    Live {
        set: Option<String>,
        /// Observe the most recent open Serato play without writing history.
        #[arg(long, conflicts_with = "set")]
        serato: bool,
        /// Read one frame and exit.
        #[arg(long, requires = "serato")]
        once: bool,
        /// Skip the local performance log for this rehearsal.
        #[arg(long, requires = "serato")]
        no_capture: bool,
        /// Also record Serato application audio locally on macOS.
        #[arg(long, requires = "serato", conflicts_with_all = ["once", "no_capture"])]
        audio: bool,
    },
    /// Review controller timing from the latest local performance or a JSONL file.
    Feedback { file: Option<PathBuf> },
    /// Measure a transition in a mix or compare it with another recording.
    Evaluate(evaluate::Args),
    /// Audition a hard swap and earlier or later exits from two local tracks.
    Alternatives(alternatives::Args),
    /// Step through a saved set by number, portable UUID or unique title fragment.
    Replay { set: String },
    /// Suggest unplayed follow-ups to the current recording in the active session.
    Next,
    /// Begin a new session.
    Start,
    /// Confirm a track by UUID, title, unique search term or asset:ID.
    Play {
        track: String,
        #[arg(long, value_parser = clap::value_parser!(u8).range(1..))]
        deck: Option<u8>,
    },
    /// Mark an unidentified track to break the sequence.
    Gap,
    /// Retract the last play or gap.
    Undo,
    /// Show the current or last session, or look up a session by number.
    Status { id: Option<i64> },
    /// Close the session. Practice is the default unless session_personal is enabled.
    End {
        /// Save the confirmed sequence as a personal set.
        #[arg(long, conflicts_with = "practice")]
        personal: bool,
        /// Keep only a local session log.
        #[arg(long)]
        practice: bool,
    },
}

impl Args {
    fn terminal(&self) -> bool {
        self.format.as_ref().map_or_else(
            || io::stdout().is_terminal(),
            |f| matches!(f, Format::Terminal),
        )
    }

    pub fn uses_snapshot(&self) -> bool {
        if matches!(
            self.command,
            Command::Live {
                serato: true,
                once: false,
                ..
            }
        ) && self.terminal()
        {
            // End-of-practice review must commit to the chosen library on save.
            return false;
        }
        matches!(
            self.command,
            Command::Live { serato: true, .. }
                | Command::Feedback { .. }
                | Command::Evaluate(_)
                | Command::Alternatives(_)
                | Command::Live { set: Some(_), .. }
                | Command::Replay { .. }
                | Command::Next
        )
    }

    pub fn run(self, library: &mut Library, path: &Path) -> Result<String> {
        let terminal = self.terminal();
        let session = match self.command {
            Command::Live {
                serato: true,
                once,
                no_capture,
                audio,
                ..
            } => {
                let log = (terminal && !once && !no_capture).then(|| capture::Log::start(path));
                let recorder = if audio {
                    Some(audio::Recorder::start(
                        log.clone().context("audio requires terminal output")?,
                    )?)
                } else {
                    None
                };
                return observe::run(library, terminal, once, log, recorder);
            }
            Command::Evaluate(args) => return args.run(terminal),
            Command::Alternatives(args) => return args.run(terminal),
            Command::Feedback { file } => return feedback::run(library, path, file, terminal),
            Command::Live { set: Some(set), .. } => {
                return replay::run(library, &set, terminal, true);
            }
            Command::Live { set: None, .. } => return live::manual(library, terminal),
            Command::Replay { set } => return replay::run(library, &set, terminal, false),
            Command::Next => return recommend::manual(library, terminal),
            Command::Start => library.start_session()?,
            Command::Play { track, deck } => confirm(library, &track, deck)?,
            Command::Gap => library.advance_session(None, None)?,
            Command::Undo => library.undo_session_step()?,
            Command::Status { id } => library.session_status(id.map(SessionId))?,
            Command::End { personal, practice } => {
                let save = personal || (!practice && Config::load()?.session_personal);
                library.end_session(save)?
            }
        };
        let (current, previous) = session.focus();
        let plays = session.play_count();
        let moves = session.observation_count();
        let state = if session.ended_at.is_none() {
            "active"
        } else if session.set_id.is_some() {
            "personal"
        } else {
            "practice"
        };
        if !terminal {
            let mut output = json!(session);
            output["state"] = json!(state);
            output["current"] = json!(current);
            output["previous"] = json!(previous);
            output["plays"] = json!(plays);
            output["transitions"] = json!(moves);
            return Ok(serde_json::to_string_pretty(&output)?);
        }
        let mut lines = vec![format!(
            "Session {} · {state} · {plays} plays · {moves} observed pairs",
            session.id.0
        )];
        if let Some(set) = session.set_id {
            lines.push(format!("Saved as personal set {}", set.0));
        }
        if session.steps.is_empty() {
            lines.push("No plays yet".into());
        }
        for (i, step) in session.steps.iter().enumerate() {
            let marker = if i + 1 == session.steps.len() && state == "active" {
                "→"
            } else {
                " "
            };
            lines.push(format!("{marker} {:>2}  {}", i + 1, label(step)));
        }
        Ok(lines.join("\n"))
    }
}

fn confirm(library: &mut Library, track: &str, deck: Option<u8>) -> Result<Session> {
    if let Some(asset) = track.strip_prefix("asset:") {
        return library.play_asset(asset.parse().context("expected asset:ID")?, deck);
    }
    let graph = library.graph()?;
    let node = resolve(&graph, track, "session play")?;
    library.advance_session(Some(node), deck)
}

fn label(step: &SessionStep) -> String {
    let Some((_, track)) = step.event.play() else {
        return "Unknown track · gap".into();
    };
    let mut text = track_label(track);
    if let Some(deck) = step.deck {
        text.push_str(&format!(" · deck {deck}"));
    }
    text
}

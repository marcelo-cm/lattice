use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use lattice_storage::Library;
use serde_json::{Value, json};

use crate::config::Config;
use crate::track::label;

use super::capture::directory;
use super::evaluate;

#[derive(Default)]
struct Review {
    audio_start: Option<u64>,
    handoffs: Vec<u64>,
    levels: [Option<u64>; 2],
    full_since: Option<u64>,
    down_since: Option<u64>,
    moving: [Option<(u64, u64)>; 2],
    last_pad: [[Option<u64>; 4]; 2],
    presses: usize,
    timeline: Vec<(u64, String)>,
    recordings: BTreeSet<String>,
    connected: bool,
}

impl Review {
    fn fader(&mut self, index: usize, level: u64, time: u64, at: u64) {
        if self.levels[index] == Some(level) {
            return;
        }
        if let Some(start) = self.full_since.take() {
            self.moving[index] = Some((start, time));
        }
        if level != 127 {
            self.moving[1 - index] = None;
        }
        self.levels[index] = Some(level);
        if self.levels == [Some(0); 2] {
            self.down_since = Some(time);
        } else if let Some(start) = self.down_since.take()
            && let Some(duration) = time.checked_sub(start)
            && duration >= 250_000
        {
            self.timeline.push((
                at,
                format!(
                    "Check the gap · both channels down for {} ms. Was the pause intentional?",
                    duration / 1000
                ),
            ));
        }
        if self.levels == [Some(127); 2] {
            self.full_since = Some(time);
            self.moving = [None; 2];
        }
        if level == 0
            && let Some((start, down)) = self.moving[index].take()
            && self.levels[1 - index] == Some(127)
            && time >= down
            && down >= start
        {
            let hold = (down - start) / 1000;
            self.handoffs.push(at);
            let fall = (time - down) / 1000;
            self.timeline.push((
                at,
                format!(
                    "Both full for {hold} ms · deck {} down in {fall} ms",
                    index + 1
                ),
            ));
        }
    }

    fn observe(&mut self, row: &Value) -> Result<()> {
        let data = &row["data"];
        let at = row["us"].as_u64().context("missing event time")? / 1000;
        match row["kind"].as_str() {
            Some("audio") if data == "recording" => self.audio_start = Some(at),
            Some("audio") => self.timeline.push((at, format!("Audio · {data}"))),
            Some("connected" | "disconnected") => {
                self.connected |= row["kind"] == "connected";
                self.levels = [None; 2];
                self.full_since = None;
                self.down_since = None;
                self.moving = [None; 2];
                self.last_pad = [[None; 4]; 2];
            }
            Some("decks") => {
                self.last_pad = [[None; 4]; 2];
                if let Some(id) = data["played"]["recording"].as_str() {
                    self.recordings.insert(id.to_owned());
                }
            }
            Some("archived_play") => {
                self.last_pad = [[None; 4]; 2];
                let deck = data["deck"].as_str().unwrap_or("?");
                let title = data["title"].as_str().unwrap_or("?");
                self.timeline
                    .push((at, format!("Serato history · deck {deck} · {title}")));
            }
            Some("focus") if data["state"] == "provisional" => {
                let deck = data["deck"].as_str().unwrap_or("?");
                let title = data["title"].as_str().unwrap_or("?");
                self.timeline
                    .push((at, format!("Current · deck {deck} · {title}")));
            }
            Some("midi") => {
                let channel = data["channel"].as_u64().context("missing MIDI channel")?;
                let value = data["value"].as_u64().context("missing MIDI value")?;
                let word = data["word"].as_u64().context("missing MIDI word")?;
                let note = (word >> 8) & 127;
                let deck = match channel {
                    1 | 8 => 1,
                    2 | 10 => 2,
                    _ => return Ok(()),
                };
                let control = data["control"].as_str().context("missing MIDI control")?;
                if control == "channel_fader_msb" {
                    let time = data["host_us"].as_u64().context("missing host time")?;
                    self.fader(deck - 1, value, time, at);
                } else if word >> 20 & 15 == 9 && value > 0 {
                    let action = match (control, note) {
                        ("sampler_pad", 48..=51) => {
                            let pad = usize::try_from(note - 48)?;
                            let part = ["vocals", "melody", "bass", "drums"][pad];
                            let time = data["host_us"].as_u64().context("missing host time")?;
                            let mut text = format!("Pad {} · {part} in Stems mode", note - 47);
                            if let Some(last) = self.last_pad[deck - 1][pad].replace(time)
                                && let Some(interval) = time.checked_sub(last)
                            {
                                text.push_str(&format!(
                                    " · {} ms since previous tap",
                                    interval / 1000
                                ));
                            }
                            text
                        }
                        ("loop_pad", 16..=23) => format!("Loop pad {}", note - 15),
                        ("hot_cue_pad", 0..=7) => format!("Cue pad {}", note + 1),
                        _ => control.replace('_', " "),
                    };
                    self.presses += 1;
                    self.timeline.push((at, format!("Deck {deck} · {action}")));
                }
            }
            _ => {}
        }
        Ok(())
    }
}

fn references(library: &Library, ids: &BTreeSet<String>) -> Result<Vec<String>> {
    let config = Config::load()?;
    if !config.personal || config.favorite_djs.is_empty() || ids.is_empty() {
        return Ok(Vec::new());
    }
    let taste = config.personal_taste(library)?;
    let graph = library.graph()?;
    let mut links = BTreeSet::new();
    for id in ids {
        let Some(from) = graph.recording_id(id) else {
            continue;
        };
        let Some(track) = graph.resolve(from).first().copied() else {
            continue;
        };
        for choice in graph.suggestions(from, &taste).unwrap_or_default() {
            for source in choice.observations {
                let Some(dj) = source
                    .set_artists
                    .iter()
                    .find(|s| taste.favors_performer(s))
                else {
                    continue;
                };
                let Some(ms) = source.to.marker_ms else {
                    continue;
                };
                let Some(video) = source
                    .source_url
                    .strip_prefix("https://www.youtube.com/watch?v=")
                else {
                    continue;
                };
                if video.len() != 11
                    || !video
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
                {
                    continue;
                }
                let lead = (ms / 1000).saturating_sub(15);
                links.insert(format!(
                    "{dj} · {} → {} · {}&t={lead}s",
                    label(track),
                    label(choice.track),
                    source.source_url
                ));
            }
        }
    }
    Ok(links.into_iter().collect())
}

fn latest(path: &Path) -> Result<PathBuf> {
    fs::read_dir(directory(path))
        .context("no performance logs yet")?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|p| p.extension().is_some_and(|ext| ext == "jsonl"))
        .max()
        .context("no performance logs yet")
}

pub(super) fn run(
    library: &Library,
    path: &Path,
    file: Option<PathBuf>,
    terminal: bool,
) -> Result<String> {
    let path = match file {
        Some(file) => file,
        None => latest(path)?,
    };
    let mut rows = BufReader::new(File::open(&path)?).lines();
    let header: Value = serde_json::from_str(&rows.next().context("empty performance")??)?;
    ensure!(
        header["kind"] == "start" && header["data"]["version"] == 1,
        "unknown performance format"
    );
    let mut review = Review::default();
    for line in rows {
        review.observe(&serde_json::from_str(&line?)?)?;
    }
    let links = references(library, &review.recordings)?;
    let mut windows = Vec::new();
    if let Some(start) = review.audio_start {
        let audio = path.with_extension("m4a");
        for &cut in &review.handoffs {
            if let Some(offset) = cut.checked_sub(start) {
                let seconds = offset as f64 / 1000.0;
                match evaluate::read(&audio, seconds) {
                    Ok(reading) => windows.push(reading),
                    Err(error) => review
                        .timeline
                        .push((cut, format!("Audio unavailable · {error}"))),
                }
            }
        }
        review.timeline.sort_by_key(|row| row.0);
    }
    let note = if review.audio_start.is_some() {
        "Serato application audio · approximate cut times. A channel position alone cannot confirm what was audible."
    } else if header["data"]["partial"] == true {
        "Partial rehearsal · later channel faders and live focus unavailable. Check the audio for timing and clashes."
    } else if review.connected {
        "Controller gestures only. Check the audio for timing and clashes."
    } else {
        "No controller connection recorded. Only Serato context is available."
    };
    if !terminal {
        return Ok(serde_json::to_string_pretty(&json!({
            "file":path,"presses":review.presses,"timeline_ms":review.timeline,
            "references":links,"note":note,"audio_windows":windows,
            "audio_file":review.audio_start.map(|_| path.with_extension("m4a"))
        }))?);
    }
    let mut lines = vec![
        format!("{} · {} presses", path.display(), review.presses),
        note.into(),
    ];
    for (ms, action) in review.timeline {
        lines.push(format!(
            "{:02}:{:02}.{:03}  {action}",
            ms / 60000,
            ms / 1000 % 60,
            ms % 1000
        ));
    }
    if review.audio_start.is_some() {
        lines.push(format!(
            "Serato audio · {}",
            path.with_extension("m4a").display()
        ));
        if windows.is_empty() {
            lines.push(
                "No complete measured cuts. Use session evaluate with a marker in seconds.".into(),
            );
        }
        for window in windows {
            lines.extend(window.summary().lines().map(str::to_owned));
        }
    }
    if !links.is_empty() {
        lines.push(
            "Favorite DJs · same starting track · 15 s before next marker when available".into(),
        );
        lines.extend(links);
    }
    Ok(lines
        .into_iter()
        .map(|line| line.replace(char::is_control, " "))
        .collect::<Vec<_>>()
        .join("\n"))
}

#[test]
fn handoff_needs_known_levels_and_uninterrupted_overlap() {
    let mut review = Review::default();
    review.fader(0, 127, 0, 0);
    review.fader(1, 127, 1_000_000, 1000);
    review.fader(0, 100, 20_000_000, 20000);
    review.fader(0, 0, 20_050_000, 20050);
    assert_eq!(
        review.timeline[0].1,
        "Both full for 19000 ms · deck 1 down in 50 ms"
    );
    review.fader(0, 127, 21_000_000, 21000);
    review.fader(0, 80, 22_000_000, 22000);
    review.fader(1, 80, 23_000_000, 23000);
    review.fader(1, 127, 24_000_000, 24000);
    review.fader(0, 0, 25_000_000, 25000);
    assert_eq!(review.timeline.len(), 1);
}

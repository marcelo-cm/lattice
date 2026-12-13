use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::json;
use unicode_width::UnicodeWidthChar;

use super::capture::Log;

#[derive(Deserialize, Serialize)]
struct Message {
    host_us: u64,
    host_ticks: u64,
    channel: u8,
    control: String,
    value: u8,
    word: u32,
}

#[derive(Default)]
struct Panel {
    connected: bool,
    channels: [Option<u8>; 2],
    cross: Option<u8>,
    press: Option<(u8, Instant)>,
}

impl Panel {
    fn sole_deck(&self) -> Option<&'static str> {
        match (self.channels, self.cross) {
            ([Some(1..), Some(0)], Some(0..=99)) => Some("1"),
            ([Some(0), Some(1..)], Some(1..=100)) => Some("2"),
            _ => None,
        }
    }

    fn update(&mut self, event: Message) {
        if event.value > 127 {
            return;
        }
        let value = u8::try_from((u16::from(event.value) * 100 + 63) / 127).ok();
        match (event.channel, event.control.as_str()) {
            (deck @ 1..=2, "channel_fader_msb") => self.channels[usize::from(deck - 1)] = value,
            (7, "crossfader_msb") => self.cross = value,
            (deck @ 1..=2, "play_pause") if event.word >> 20 & 15 == 9 && event.value > 0 => {
                self.press = Some((deck, Instant::now()));
            }
            _ => {}
        }
    }

    fn render(&self, decks: &[Option<String>; 2]) -> String {
        if !self.connected {
            return "  MIDI unavailable · Serato only".into();
        }
        let mut lines = Vec::new();
        for (index, title) in decks.iter().enumerate() {
            let level = self.channels[index].map_or_else(
                || "··········    ?".to_owned(),
                |percent| {
                    let bars = usize::from((percent + 5) / 10);
                    let full = "█".repeat(bars);
                    let empty = "░".repeat(10 - bars);
                    format!("{full}{empty} {percent:3}%")
                },
            );
            let mut width = 0;
            let label: String = title
                .as_deref()
                .unwrap_or("—")
                .chars()
                .filter(|c| !c.is_control())
                .take_while(|c| {
                    width += c.width().unwrap_or(0);
                    width <= 34
                })
                .collect();
            lines.push(format!("  DECK {}   {level}   {label}", index + 1));
        }
        let cross = self.cross.map_or_else(
            || "··········?··········".to_owned(),
            |percent| {
                let pos = usize::from((percent + 2) / 5);
                format!("{}●{}", "─".repeat(pos), "─".repeat(20 - pos))
            },
        );
        let hint = match self.press {
            Some((deck, at)) if at.elapsed() < Duration::from_secs(2) => {
                format!("Deck {deck} · Play/Pause pressed")
            }
            _ => match (self.channels, self.cross) {
                ([Some(0), Some(0)], _) => "Both channels down".into(),
                ([Some(1..), Some(1..)], Some(1..=99)) => "Possible overlap".into(),
                ([None, _] | [_, None], _) | (_, None) => "Move faders to initialize".into(),
                _ => "Fader positions".into(),
            },
        };
        lines.push(format!("  CROSS    L {cross} R   {hint}  ·  DDJ-REV1"));
        lines.join("\n")
    }
}

pub(super) struct Listener {
    child: Child,
    panel: Arc<Mutex<Panel>>,
    reader: Option<std::thread::JoinHandle<()>>,
}

impl Listener {
    pub(super) fn start(log: Option<Log>) -> Option<Self> {
        if !cfg!(target_os = "macos") {
            return None;
        }
        let mut child = Command::new("/usr/bin/swift")
            .args(["-e", include_str!("../../../../tools/rev1-midi.swift")])
            .env("LATTICE_MIDI_STREAM", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let stream = child.stdout.take()?;
        let panel = Arc::new(Mutex::new(Panel::default()));
        let shared = Arc::clone(&panel);
        let reader = std::thread::spawn(move || {
            let mut lines = BufReader::new(stream).lines().map_while(Result::ok);
            if lines.next().as_deref() != Some(r#"{"connected":true}"#) {
                return;
            }
            if let Ok(mut p) = shared.lock() {
                p.connected = true;
            }
            if let Some(log) = &log {
                log.record("connected", json!("DDJ-REV1"));
            }
            for line in lines {
                if let Ok(event) = serde_json::from_str::<Message>(&line) {
                    if let Some(log) = &log {
                        log.record("midi", json!(event));
                    }
                    if let Ok(mut p) = shared.lock() {
                        p.update(event);
                    }
                }
            }
            if let Some(log) = &log {
                log.record("disconnected", json!("DDJ-REV1"));
            }
            if let Ok(mut p) = shared.lock() {
                *p = Panel::default();
            }
        });
        Some(Self {
            child,
            panel,
            reader: Some(reader),
        })
    }

    pub(super) fn sole_deck(&self) -> Option<&'static str> {
        self.panel.lock().ok()?.sole_deck()
    }

    pub(super) fn render(&self, decks: &[Option<String>; 2]) -> String {
        self.panel
            .lock()
            .map(|p| p.render(decks))
            .unwrap_or_default()
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

#[cfg(target_os = "macos")]
#[test]
fn swift_demo_drives_panel() -> anyhow::Result<()> {
    let output = Command::new("/usr/bin/swift")
        .args(["../../tools/rev1-midi.swift", "--demo"])
        .output()?;
    let errors = String::from_utf8_lossy(&output.stderr);
    anyhow::ensure!(output.status.success(), "{errors}");
    let mut panel = Panel::default();
    let mut pads = Vec::new();
    for line in std::str::from_utf8(&output.stdout)?.lines() {
        let event: Message = serde_json::from_str(line)?;
        if event.control.ends_with("_pad") {
            pads.push((event.channel, event.control.clone()));
        }
        panel.update(event);
    }
    assert_eq!(
        pads,
        [(8, "sampler_pad".to_owned()), (10, "loop_pad".to_owned())]
    );
    assert_eq!(panel.channels, [None, Some(50)]);
    assert_eq!(panel.cross, Some(100));
    assert_eq!(panel.sole_deck(), None);
    panel.cross = Some(50);
    panel.channels = [Some(0), Some(100)];
    assert_eq!(panel.sole_deck(), Some("2"));
    panel.channels = [Some(100), Some(100)];
    assert_eq!(panel.sole_deck(), None);
    panel.channels = [Some(100), Some(0)];
    assert_eq!(panel.sole_deck(), Some("1"));
    panel.cross = Some(100);
    assert_eq!(panel.sole_deck(), None);
    assert_eq!(panel.press.map(|(deck, _)| deck), Some(1));
    Ok(())
}

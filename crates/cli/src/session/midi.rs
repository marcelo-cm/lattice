use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Deserialize;
use unicode_width::UnicodeWidthChar;

#[derive(Deserialize)]
struct Message {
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
}

impl Listener {
    pub(super) fn start() -> Option<Self> {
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
        std::thread::spawn(move || {
            let mut lines = BufReader::new(stream).lines().map_while(Result::ok);
            if lines.next().as_deref() != Some(r#"{"connected":true}"#) {
                return;
            }
            if let Ok(mut p) = shared.lock() {
                p.connected = true;
            }
            for line in lines {
                if let Ok(event) = serde_json::from_str(&line)
                    && let Ok(mut p) = shared.lock()
                {
                    p.update(event);
                }
            }
            if let Ok(mut p) = shared.lock() {
                *p = Panel::default();
            }
        });
        Some(Self { child, panel })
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
    for line in std::str::from_utf8(&output.stdout)?.lines() {
        panel.update(serde_json::from_str(line)?);
    }
    assert_eq!(panel.channels, [None, Some(50)]);
    assert_eq!(panel.cross, Some(100));
    assert_eq!(panel.press.map(|(deck, _)| deck), Some(1));
    Ok(())
}

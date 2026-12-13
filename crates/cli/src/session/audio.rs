use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use serde_json::json;

use super::capture::Log;

pub(super) struct Recorder {
    child: Child,
    status: Arc<Mutex<&'static str>>,
    reader: Option<thread::JoinHandle<()>>,
}

impl Recorder {
    pub(super) fn start(log: Log) -> Result<Self> {
        ensure!(cfg!(target_os = "macos"), "Serato audio requires macOS");
        let mut child = Command::new("/usr/bin/swift")
            .args(["-e", include_str!("../../../../tools/serato-audio.swift")])
            .env("LATTICE_AUDIO_PATH", log.audio_path()?)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .context("start the macOS Serato audio listener")?;
        let output = child.stdout.take().context("missing audio status pipe")?;
        let status = Arc::new(Mutex::new("Audio pending · check macOS recording access"));
        let shared = Arc::clone(&status);
        let reader = thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                log.record("audio", json!(line));
                if let Ok(mut state) = shared.lock() {
                    *state = match line.as_str() {
                        "recording" => "Recording Serato audio",
                        "no_serato" => "Audio off · open Serato and restart Lattice",
                        "interrupted" => "Audio interrupted",
                        _ => "Audio off · check macOS recording access",
                    };
                }
            }
            if let Ok(mut state) = shared.lock()
                && (*state == "Recording Serato audio" || state.starts_with("Audio pending"))
            {
                *state = "Audio stopped · check Serato and macOS recording access";
            }
        });
        Ok(Self {
            child,
            status,
            reader: Some(reader),
        })
    }

    pub(super) fn status(&self) -> &'static str {
        self.status.lock().map_or("Audio unavailable", |s| *s)
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        let deadline = Instant::now() + Duration::from_secs(5);
        while matches!(self.child.try_wait(), Ok(None)) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(50));
        }
        if matches!(self.child.try_wait(), Ok(None)) {
            let _ = self.child.kill();
        }
        if !self.child.wait().is_ok_and(|status| status.success()) {
            eprintln!("Audio capture did not finish cleanly. The controller log is separate.");
        }
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

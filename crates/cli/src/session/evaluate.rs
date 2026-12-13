use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::json;

const RATE: usize = 8000;
const SIDE: usize = 8;

#[derive(clap::Args)]
pub(super) struct Args {
    /// Local mix file, or - for a stream on stdin.
    file: PathBuf,
    /// Seconds to the handoff. Requires eight seconds on each side.
    #[arg(long)]
    at: f64,
    /// Local reference mix or public YouTube watch URL (requires yt-dlp).
    #[arg(long, requires = "reference_at")]
    reference: Option<PathBuf>,
    #[arg(long, requires = "reference")]
    reference_at: Option<f64>,
}

#[derive(Serialize)]
pub(super) struct Reading {
    pub(super) at_seconds: f64,
    level_change_db: f64,
    low_end_lift_db: f64,
    dip_db: f64,
    pulse_before_bpm: Option<f64>,
    pulse_after_bpm: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    musical_review: Option<MusicalReview>,
    prompts: Vec<&'static str>,
}

#[derive(Deserialize, Serialize)]
struct MusicalReview {
    phrase_candidate_offset_s: Option<f64>,
    possible_vocal_overlap_offset_s: Option<f64>,
}

fn musical_review(input: &Command) -> Result<MusicalReview> {
    let audio = Command::new(input.get_program())
        .args(input.get_args())
        .args([
            "-map", "0:a:0", "-t", "16", "-ac", "2", "-ar", "44100", "-f", "s16le", "pipe:1",
        ])
        .output()?;
    ensure!(audio.status.success(), "could not decode stereo window");
    let mut worker = Command::new("uv")
        .args([
            "run",
            "--quiet",
            "--offline",
            "--no-project",
            "--python",
            "3.12",
            "--with",
            "torch==2.8.0",
            "--with",
            "torchaudio==2.8.0",
            "--with",
            "numpy==2.2.6",
            "python",
            "-I",
            "-c",
            include_str!("../../../../tools/musical-review.py"),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let sent = worker
        .stdin
        .take()
        .context("missing worker pipe")?
        .write_all(&audio.stdout);
    let result = worker.wait_with_output()?;
    sent?;
    ensure!(result.status.success(), "musical review unavailable");
    Ok(serde_json::from_slice(&result.stdout)?)
}

fn db(power: f64) -> f64 {
    10.0 * power.max(1e-12).log10()
}

fn tenth(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len() as f64
}

// Positive changes in 10 ms block amplitude. Abstain on weak periodicity.
fn pulse(power: &[f64]) -> Option<f64> {
    let mut onset: Vec<_> = power
        .windows(2)
        .map(|w| (w[1].sqrt() - w[0].sqrt()).max(0.0))
        .collect();
    let center = mean(&onset);
    for value in &mut onset {
        *value -= center;
    }
    let energy = onset.iter().map(|v| v * v).sum::<f64>();
    if energy < 1e-8 {
        return None;
    }
    let (lag, strength) = (37..=75)
        .map(|lag| {
            let sum = onset
                .iter()
                .zip(onset.iter().skip(lag))
                .map(|(a, b)| a * b)
                .sum::<f64>();
            (lag, sum / energy)
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))?;
    (strength >= 0.22).then(|| tenth(6000.0 / lag as f64))
}

fn analyze(samples: &[i16], at: f64) -> Result<Reading> {
    ensure!(
        samples.len() == 2 * SIDE * RATE,
        "need eight seconds of audio on each side of the marker"
    );
    let mut full = Vec::new();
    let mut bass = Vec::new();
    let mut lp = 0.0;
    let alpha = 1.0 - (-std::f64::consts::TAU * 150.0 / RATE as f64).exp();
    for block in samples.chunks_exact(RATE / 100) {
        let (mut power, mut low) = (0.0, 0.0);
        for sample in block {
            let s = f64::from(*sample) / 32768.0;
            lp += alpha * (s - lp);
            power += s * s;
            low += lp * lp;
        }
        full.push(power / block.len() as f64);
        bass.push(low / block.len() as f64);
    }
    let before = db(mean(&full[..600]));
    let after = db(mean(&full[1000..]));
    ensure!(
        before > -60.0 && after > -60.0,
        "too little signal on one side to compare"
    );
    let share =
        |range: std::ops::Range<usize>| db(mean(&bass[range.clone()])) - db(mean(&full[range]));
    let lift = share(600..1000) - (share(0..600) + share(1000..1600)) / 2.0;
    let floor = full[600..1000]
        .windows(25)
        .map(mean)
        .fold(f64::INFINITY, f64::min);
    let dip = (before.min(after) - db(floor)).max(0.0);
    let change = after - before;
    let mut prompts = Vec::new();
    if dip >= 12.0 {
        prompts.push("Listen for a gap or an intentional break near the handoff.");
    }
    if change.abs() >= 3.0 {
        prompts.push("Check whether the level step serves the energy change.");
    }
    if lift >= 3.0 {
        prompts
            .push("Listen for a low-end buildup. Try swapping bass earlier if it sounds crowded.");
    }
    Ok(Reading {
        at_seconds: at,
        level_change_db: tenth(change),
        low_end_lift_db: tenth(lift),
        dip_db: tenth(dip),
        pulse_before_bpm: pulse(&full[..800]),
        pulse_after_bpm: pulse(&full[800..]),
        musical_review: None,
        prompts,
    })
}

fn youtube_stream(video: &str) -> Result<String> {
    let id = video
        .strip_prefix("https://www.youtube.com/watch?v=")
        .unwrap_or_default();
    ensure!(
        id.len() == 11
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')),
        "use the canonical YouTube watch URL without playlist or time parameters"
    );
    let out = Command::new("yt-dlp")
        .args([
            "--ignore-config",
            "--no-cache-dir",
            "--no-playlist",
            "--socket-timeout",
            "12",
            "--retries",
            "1",
            "-f",
            "bestaudio",
            "-g",
            video,
        ])
        .stdin(Stdio::null())
        .output()
        .context("install yt-dlp to compare a public YouTube set")?;
    ensure!(
        out.status.success(),
        "reference stream unavailable. Try a local recording"
    );
    let url = String::from_utf8(out.stdout)?.trim().to_owned();
    let host = url
        .strip_prefix("https://")
        .and_then(|s| s.split_once('/'))
        .map_or("", |(host, _)| host);
    ensure!(
        host.ends_with(".googlevideo.com")
            && host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.'))
            && !url.contains(char::is_whitespace),
        "expected a single YouTube media stream"
    );
    Ok(url)
}

pub(super) fn read(file: &Path, at: f64) -> Result<Reading> {
    decode(file, at, false)
}

fn decode(file: &Path, at: f64, reference: bool) -> Result<Reading> {
    ensure!(
        at.is_finite() && at >= SIDE as f64,
        "marker must be at least eight seconds in"
    );
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-nostdin", "-v", "error"]);
    let start = (at - SIDE as f64).to_string();
    let name = file.to_str().unwrap_or_default();
    if reference && name.starts_with("https://") {
        let stream = youtube_stream(name)?;
        cmd.args([
            "-protocol_whitelist",
            "https,tls,tcp",
            "-rw_timeout",
            "15000000",
            "-ss",
            &start,
            "-i",
            &stream,
        ]);
    } else if file == Path::new("-") && !reference {
        cmd.stdin(Stdio::inherit()).args([
            "-protocol_whitelist",
            "pipe",
            "-i",
            "pipe:0",
            "-ss",
            &start,
        ]);
    } else {
        ensure!(file.is_file(), "expected a local audio file");
        cmd.args(["-protocol_whitelist", "file", "-ss", &start, "-i"])
            .arg(file.canonicalize()?);
    }
    let mut mono = Command::new(cmd.get_program());
    mono.args(cmd.get_args());
    if file == Path::new("-") {
        mono.stdin(Stdio::inherit());
    }
    let out = mono
        .args([
            "-map", "0:a:0", "-t", "16", "-ac", "1", "-ar", "8000", "-f", "s16le", "pipe:1",
        ])
        .output()
        .context("audio evaluation needs ffmpeg on PATH")?;
    ensure!(
        out.status.success(),
        "FFmpeg could not decode the audio window"
    );
    let samples: Vec<_> = out
        .stdout
        .chunks_exact(2)
        .map(|s| i16::from_le_bytes([s[0], s[1]]))
        .collect();
    let mut reading = analyze(&samples, at)?;
    if std::env::var("LATTICE_MUSICAL_REVIEW").as_deref() == Ok("1") {
        if file == Path::new("-") {
            reading
                .prompts
                .push("Musical review requires a seekable source.");
        } else if let Ok(review) = musical_review(&cmd) {
            reading.musical_review = Some(review);
        } else {
            reading.prompts.push(
                "Musical review unavailable. Check stereo audio, uv and cached HDemucs setup.",
            );
        }
    }
    Ok(reading)
}

impl Reading {
    pub(super) fn summary(&self) -> String {
        let bpm = |v: Option<f64>| v.map_or_else(|| "unclear".to_owned(), |b| b.to_string());
        let mut line = format!(
            "{:.2}s · level {:+.1} dB · low-end share {:+.1} dB · dip {:.1} dB · pulse {} → {} BPM",
            self.at_seconds,
            self.level_change_db,
            self.low_end_lift_db,
            self.dip_db,
            bpm(self.pulse_before_bpm),
            bpm(self.pulse_after_bpm)
        );
        if let Some(review) = &self.musical_review {
            if let Some(offset) = review.phrase_candidate_offset_s {
                line.push_str(&format!(
                    "\n    Possible phrase change at {:.1}s ({offset:+.1}s from handoff).",
                    self.at_seconds + offset
                ));
            } else {
                line.push_str("\n    Phrase change unclear.");
            }
            if let Some(offset) = review.possible_vocal_overlap_offset_s {
                line.push_str(&format!(
                    "\n    Listen at {:.1}s for competing vocals or harmony.",
                    self.at_seconds + offset
                ));
            }
        }
        for prompt in &self.prompts {
            line.push_str(&format!("\n    {prompt}"));
        }
        line
    }
}

impl Args {
    pub(super) fn run(self, terminal: bool) -> Result<String> {
        let mix = read(&self.file, self.at)?;
        let reference = self
            .reference
            .zip(self.reference_at)
            .map(|(path, at)| decode(&path, at, true))
            .transpose()?;
        if !terminal {
            return Ok(serde_json::to_string_pretty(
                &json!({"mix":mix,"reference":reference}),
            )?);
        }
        let mut result = format!("Mix · {}", mix.summary());
        if let Some(other) = reference {
            result.push_str(&format!("\nReference · {}", other.summary()));
        }
        Ok(result)
    }
}

#[test]
fn distinguish_a_drop_from_a_steady_pulse() -> Result<()> {
    let mut audio: Vec<i16> = (0..16 * RATE)
        .map(|n| if n % (RATE / 2) < 400 { 12000 } else { 500 })
        .collect();
    let mut steady = analyze(&audio, 8.0)?;
    assert_eq!(steady.pulse_before_bpm, Some(120.0));
    assert_eq!(steady.level_change_db, 0.0);
    assert!(!steady.summary().contains("phrase change"));
    steady.musical_review = Some(MusicalReview {
        phrase_candidate_offset_s: Some(-1.5),
        possible_vocal_overlap_offset_s: Some(0.5),
    });
    assert!(steady.summary().contains("phrase change at 6.5s"));
    assert!(steady.summary().contains("Listen at 8.5s"));
    audio[8 * RATE..].iter_mut().for_each(|s| *s /= 2);
    assert_eq!(analyze(&audio, 8.0)?.level_change_db, -6.0);
    assert!(analyze(&[0; 16 * RATE], 8.0).is_err());
    Ok(())
}

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, ensure};
use serde::Serialize;
use serde_json::{Value, json};

use super::evaluate;

const LEAD: f64 = 9.0;

#[derive(clap::Args)]
pub(super) struct Args {
    outgoing: PathBuf,
    incoming: PathBuf,
    /// Baseline exit in seconds on the outgoing track.
    #[arg(long)]
    out_at: f64,
    /// Fixed entrance in seconds on the incoming track.
    #[arg(long)]
    in_at: f64,
    /// Override the outgoing BPM tag.
    #[arg(long)]
    out_bpm: Option<f64>,
    /// Override the incoming BPM tag.
    #[arg(long)]
    in_bpm: Option<f64>,
    /// New directory for the previews.
    #[arg(long)]
    output: PathBuf,
}

struct Track {
    path: PathBuf,
    bpm: f64,
    duration: f64,
}

impl Track {
    fn open(file: &Path, tempo: Option<f64>) -> Result<Self> {
        ensure!(file.is_file(), "expected a local track");
        let path = file.canonicalize()?;
        let probe = Command::new("ffprobe")
            .args([
                "-v",
                "error",
                "-protocol_whitelist",
                "file",
                "-show_entries",
                "format=duration:format_tags=bpm,tbpm",
                "-of",
                "json",
            ])
            .arg(&path)
            .output()
            .context("alternatives requires ffprobe")?;
        ensure!(probe.status.success(), "cannot inspect {}", file.display());
        let data: Value = serde_json::from_slice(&probe.stdout)?;
        let format = &data["format"];
        let duration: f64 = format["duration"]
            .as_str()
            .context("missing duration")?
            .parse()?;
        let bpm = tempo
            .or_else(|| {
                format["tags"]
                    .as_object()?
                    .values()
                    .find_map(|tag| tag.as_str()?.parse().ok())
            })
            .context("missing BPM tag. Supply --out-bpm or --in-bpm")?;
        ensure!(
            (40.0..=300.0).contains(&bpm),
            "expected BPM between 40 and 300"
        );
        Ok(Self {
            path,
            bpm,
            duration,
        })
    }
}

#[derive(Serialize)]
struct Preview {
    bars: i32,
    exit_seconds: f64,
    file: PathBuf,
    reading: Option<evaluate::Reading>,
    #[serde(skip_serializing_if = "Option::is_none")]
    review_error: Option<String>,
}

fn exits(at: f64, bpm: f64, duration: f64) -> Vec<(i32, f64)> {
    [0, -4, 4, -8, 8]
        .into_iter()
        .filter_map(|bars| {
            let exit = at + f64::from(bars) * 240.0 / bpm;
            (LEAD..=duration).contains(&exit).then_some((bars, exit))
        })
        .collect()
}

fn render(left: &Track, right: &Track, exit: f64, entrance: f64, path: &Path) -> Result<()> {
    let ratio = left.bpm / right.bpm;
    // Trim independently before concatenation so a tempo change cannot move the cut.
    let graph = format!(
        "[0:a]aresample=44100,atrim=duration={LEAD},asetpts=N/SR/TB,afade=t=in:d=0.04,afade=t=out:st={}:d=0.012[a];\
         [1:a]aresample=44100,atempo={ratio},atrim=duration={LEAD},asetpts=N/SR/TB,afade=t=in:d=0.012,afade=t=out:st={}:d=0.25[b];\
         [a][b]concat=n=2:v=0:a=1,volume=0.8",
        LEAD - 0.012,
        LEAD - 0.25
    );
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-nostdin", "-v", "error", "-n"]);
    for (track, start, length) in [
        (left, exit - LEAD, LEAD),
        (right, entrance, LEAD * ratio + 0.2),
    ] {
        cmd.args([
            "-protocol_whitelist",
            "file",
            "-ss",
            &start.to_string(),
            "-t",
            &length.to_string(),
            "-i",
        ])
        .arg(&track.path);
    }
    let status = cmd
        .args(["-filter_complex", &graph, "-ac", "2", "-b:a", "256k"])
        .arg(path)
        .status()
        .context("alternatives requires ffmpeg")?;
    ensure!(status.success(), "could not render {}", path.display());
    Ok(())
}

impl Args {
    pub(super) fn run(self, terminal: bool) -> Result<String> {
        let left = Track::open(&self.outgoing, self.out_bpm)?;
        let right = Track::open(&self.incoming, self.in_bpm)?;
        let ratio = left.bpm / right.bpm;
        ensure!(
            (0.94..=1.06).contains(&ratio),
            "choose tracks within 6% tempo for this preview"
        );
        ensure!(
            self.in_at >= 0.0 && self.in_at + LEAD * ratio + 0.2 <= right.duration,
            "leave enough incoming audio for a nine-second preview"
        );
        let cuts = exits(self.out_at, left.bpm, left.duration);
        ensure!(
            cuts.first().is_some_and(|(bars, _)| *bars == 0) && cuts.len() > 1,
            "choose an exit with nine seconds of lead-in and room for a four-bar shift"
        );
        fs::create_dir(&self.output).context("choose a new output directory")?;
        let mut previews = Vec::new();
        for (bars, exit_seconds) in cuts {
            let file = self.output.join(format!("swap-{bars:+}.mp3"));
            render(&left, &right, exit_seconds, self.in_at, &file)?;
            let (reading, review_error) = match evaluate::read(&file, LEAD) {
                Ok(reading) => (Some(reading), None),
                Err(error) => (None, Some(error.to_string())),
            };
            previews.push(Preview {
                bars,
                exit_seconds,
                file,
                reading,
                review_error,
            });
        }
        if !terminal {
            return Ok(serde_json::to_string_pretty(&json!({
                "bpm": left.bpm, "incoming_bpm": right.bpm, "entrance_seconds": self.in_at,
                "swap_seconds": LEAD, "previews": previews
            }))?);
        }
        let mut lines = vec![format!(
            "Swap at {LEAD}s · {:.2} BPM · incoming {:.3}s",
            left.bpm, self.in_at
        )];
        for preview in previews {
            lines.push(format!(
                "{:+} bars · exit {:.3}s · {}\n  {}",
                preview.bars,
                preview.exit_seconds,
                preview.file.display(),
                preview
                    .reading
                    .as_ref()
                    .map(evaluate::Reading::summary)
                    .or(preview.review_error)
                    .unwrap_or_default()
            ));
        }
        Ok(lines.join("\n"))
    }
}

#[test]
fn shift_only_within_the_outgoing_track() {
    assert_eq!(exits(18.0, 120.0, 30.0), [(0, 18.0), (-4, 10.0), (4, 26.0)]);
}

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

pub(super) fn directory(library: &Path) -> PathBuf {
    let mut name = library.as_os_str().to_owned();
    name.push(".performances");
    PathBuf::from(name)
}

#[derive(Clone)]
pub(super) struct Log {
    file: Arc<Mutex<Option<File>>>,
    start: Instant,
    path: PathBuf,
}

impl Log {
    pub(super) fn audio_path(&self) -> io::Result<PathBuf> {
        if self.file.lock().is_ok_and(|file| file.is_some()) {
            Ok(self.path.with_extension("m4a"))
        } else {
            Err(io::Error::other(
                "cannot create the performance log for audio",
            ))
        }
    }

    fn create(path: &Path) -> io::Result<File> {
        fs::create_dir_all(
            path.parent()
                .ok_or_else(|| io::Error::other("missing capture directory"))?,
        )?;
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        options.open(path)
    }

    pub(super) fn start(path: &Path) -> Self {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_micros();
        let path = directory(path).join(format!("{stamp}-{}.jsonl", std::process::id()));
        let log = Self {
            file: Arc::new(Mutex::new(Self::create(&path).ok())),
            path,
            start: Instant::now(),
        };
        log.record("start", json!({"version":1,"unix_us":stamp}));
        log
    }

    pub(super) fn status(&self) -> &'static str {
        if self.file.lock().is_ok_and(|file| file.is_some()) {
            "Logging controls locally"
        } else {
            "Capture failed · check folder permissions and disk space"
        }
    }

    pub(super) fn record(&self, kind: &str, data: Value) {
        let Ok(mut slot) = self.file.lock() else {
            return;
        };
        let Some(file) = slot.as_mut() else { return };
        let row = json!({"us":self.start.elapsed().as_micros(),"kind":kind,"data":data});
        let line = format!("{row}\n");
        if file.write_all(line.as_bytes()).is_err() {
            *slot = None;
        }
    }
}

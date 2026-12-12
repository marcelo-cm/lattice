use std::{env, fs, io::ErrorKind, path::PathBuf};

use anyhow::{Context, Result};
use clap::Args;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub personal: bool,
    pub available_recordings: Option<Vec<String>>,
    pub allow_streaming: bool,
    pub session_personal: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            personal: true,
            available_recordings: None,
            allow_streaming: false,
            session_personal: false,
        }
    }
}

#[derive(Args)]
pub struct View {
    /// Apply your taste preferences for this query (default).
    #[arg(long, conflicts_with = "all")]
    personal: bool,
    /// Ignore taste preferences for this query.
    #[arg(long)]
    all: bool,
}

impl View {
    pub fn personal(&self) -> Result<bool> {
        if self.personal || self.all {
            return Ok(self.personal);
        }
        Ok(Config::load()?.personal)
    }
}

impl Config {
    pub fn load() -> Result<Self> {
        let path = match env::var_os("LATTICE_CONFIG") {
            Some(path) => PathBuf::from(path),
            None => crate::app_dir()?.join("config.json"),
        };
        let data = match fs::read(&path) {
            Ok(data) => data,
            Err(err) if err.kind() == ErrorKind::NotFound => return Ok(Self::default()),
            Err(err) => return Err(err).context(path.display().to_string()),
        };
        serde_json::from_slice(&data)
            .with_context(|| format!("invalid config in {}", path.display()))
    }
}

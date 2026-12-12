use std::{env, fs, io::ErrorKind, path::PathBuf};

use anyhow::{Context, Result};
use clap::Args;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    personal: bool,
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
        let path = match env::var_os("LATTICE_CONFIG") {
            Some(path) => PathBuf::from(path),
            None => crate::app_dir()?.join("config.json"),
        };
        let data = match fs::read(&path) {
            Ok(data) => data,
            Err(err) if err.kind() == ErrorKind::NotFound => return Ok(true),
            Err(err) => return Err(err).context(path.display().to_string()),
        };
        let config: Config = serde_json::from_slice(&data)
            .with_context(|| format!("invalid config in {}", path.display()))?;
        Ok(config.personal)
    }
}

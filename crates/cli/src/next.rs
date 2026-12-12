use anyhow::{Context, Result, ensure};
use clap::{Args, ValueEnum};
use lattice_core::taste::Taste;
use lattice_storage::Library;
use serde_json::json;

use crate::config::View;
use crate::graph::{label, resolve};

#[derive(Args)]
pub struct Query {
    /// Current track UUID, title or unique search term.
    track: String,
    #[command(flatten)]
    view: View,
    #[arg(long, value_enum, default_value = "terminal")]
    format: Format,
}

#[derive(Clone, ValueEnum)]
enum Format {
    Terminal,
    Json,
}

impl Query {
    pub fn render(self, library: &Library) -> Result<String> {
        let graph = library.graph()?;
        let from = resolve(&graph, &self.track, "next")?;
        let personal = self.view.personal()?;
        let taste = if personal {
            library.taste()?
        } else {
            Taste::default()
        };
        ensure!(taste.allows(from), "starting track excluded by taste");
        let choices = graph
            .suggestions(&from.id, &taste)
            .context("missing starting track")?;
        if matches!(self.format, Format::Json) {
            let result = json!({"from": from, "personal": personal, "suggestions": choices});
            return Ok(serde_json::to_string_pretty(&result)?);
        }

        let mut lines = vec![format!("◉ {}", label(from))];
        if choices.is_empty() {
            lines.push("  No eligible next tracks observed.".into());
        }
        for choice in choices {
            let liked = if choice.liked { "  ♥ liked" } else { "" };
            let title = label(choice.track);
            lines.push(format!("\n  → {title}{liked}  ×{}", choice.count));
            for source in choice.observations {
                let name = source.set_title.replace(char::is_control, " ");
                let marker = source.to.marker_ms.map_or_else(String::new, |ms| {
                    format!("  {}:{:02}", ms / 60000, ms / 1000 % 60)
                });
                lines.push(format!("    {name}{marker}"));
            }
        }
        Ok(lines.join("\n"))
    }
}

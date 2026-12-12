use anyhow::{Context, Result, ensure};
use clap::{Args, ValueEnum};
use lattice_core::taste::Taste;
use lattice_storage::Library;
use serde_json::json;

use crate::config::View;
use crate::track::{label, resolve};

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
        let config = self.view.config()?;
        let personal = config.personal;
        let taste = if personal {
            config.personal_taste(library)?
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
            let weight = choice.weight;
            let title = label(choice.track);
            let unit = if weight.total == 1 { "pt" } else { "pts" };
            lines.push(format!("\n  → {title}  · {} {unit}", weight.total));
            let mut reason = format!("    +{} evidence (×{})", weight.evidence, choice.count);
            if weight.favorite_dj_bonus > 0 {
                reason.push_str(&format!("  +{} favorite DJ", weight.favorite_dj_bonus));
            }
            if weight.track_bonus > 0 {
                reason.push_str(&format!("  +{} liked track", weight.track_bonus));
            }
            if weight.transition_bonus > 0 {
                reason.push_str(&format!("  +{} liked transition", weight.transition_bonus));
            }
            lines.push(reason);
            if let Some(note) = choice.note {
                lines.push(format!("    ♫ {}", note.replace(char::is_control, " ")));
            }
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

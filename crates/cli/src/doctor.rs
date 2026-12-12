use std::{path::Path, process::ExitCode};

use anyhow::Result;
use clap::{Args, ValueEnum};
use lattice_core::doctor::Audit;
use lattice_storage::Library;

#[derive(Args)]
pub struct Query {
    /// Also fail when a warning needs review.
    #[arg(long)]
    strict: bool,
    #[arg(long, value_enum, default_value = "terminal")]
    format: Format,
}

#[derive(Clone, ValueEnum)]
enum Format {
    Terminal,
    Json,
}

impl Query {
    pub fn run(self, path: &Path) -> Result<(String, ExitCode)> {
        let audit = Library::doctor(path);
        let failed =
            !audit.complete || audit.errors() > 0 || (self.strict && !audit.findings.is_empty());
        let output = match self.format {
            Format::Json => serde_json::to_string_pretty(&audit)?,
            Format::Terminal => terminal(&audit),
        };
        Ok((output, ExitCode::from(u8::from(failed))))
    }
}

fn terminal(audit: &Audit) -> String {
    let errors = audit.errors();
    let warnings = audit.findings.len() - errors;
    let mut lines = vec![format!(
        "Lattice doctor  ·  Errors {errors}  ·  Warnings {warnings}"
    )];
    if audit.complete {
        let c = &audit.coverage;
        lines.extend([
            format!(
                "{} sets  ·  {} recordings  ·  {} pairs  ·  {} observations",
                c.sets, c.recordings, c.pairs, c.observations
            ),
            format!(
                "{} of {} entries selected  ·  {} unresolved",
                c.selected,
                c.entries,
                c.entries - c.selected
            ),
            format!(
                "Dated sets {}/{}  ·  Versions {}/{}  ·  External IDs {}/{}",
                c.dated_sets, c.sets, c.versioned, c.selected, c.identified_externally, c.selected
            ),
        ]);
    } else {
        lines.push("Incomplete audit. Graph totals unavailable.".into());
    }
    for finding in &audit.findings {
        let detail = finding.detail.replace(char::is_control, " ");
        lines.push(format!(
            "\n{}  {}  {detail}",
            finding.code, finding.severity
        ));
        lines.push(format!("        {}", finding.action));
    }
    lines.join("\n")
}

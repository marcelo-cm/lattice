use std::collections::BTreeMap;

use anyhow::{Context, Result, ensure};
use clap::{Args, ValueEnum};
use lattice_core::graph::Subgraph;
use lattice_storage::Library;

use crate::config::View;
use crate::track::{label, resolve};

mod terminal;

#[derive(Args)]
pub struct Query {
    /// Track UUID, title or unique search term.
    track: String,
    /// Maximum number of links from the center, ignoring direction.
    #[arg(long, default_value_t = 1)]
    depth: usize,
    #[command(flatten)]
    view: View,
    #[arg(long, value_enum, default_value = "terminal")]
    format: Format,
}

#[derive(Args)]
pub struct PathQuery {
    /// Starting track UUID, title or unique search term.
    from: String,
    /// Destination track UUID, title or unique search term.
    to: String,
    #[command(flatten)]
    view: View,
    #[arg(long, value_enum, default_value = "terminal")]
    format: Format,
}

#[derive(Clone, ValueEnum)]
enum Format {
    #[value(alias = "ascii")]
    Terminal,
    Mermaid,
    Json,
}

impl PathQuery {
    pub fn render(self, library: &Library) -> Result<String> {
        let mut graph = library.graph()?;
        let from = resolve(&graph, &self.from, "path").context("starting track")?;
        let to = resolve(&graph, &self.to, "path").context("destination track")?;
        let message = format!("no observed path from {} to {}", label(from), label(to));
        let (start, end) = (from.id.clone(), to.id.clone());
        if self.view.personal()? {
            let taste = library.taste()?;
            ensure!(taste.allows(from), "starting track excluded by taste");
            ensure!(taste.allows(to), "destination track excluded by taste");
            graph.apply_taste(&taste);
        }
        let view = graph.shortest_path(&start, &end).context(message)?;
        self.format.render(&view)
    }
}

impl Query {
    pub fn render(self, library: &Library) -> Result<String> {
        let mut graph = library.graph()?;
        let center = resolve(&graph, &self.track, "graph")?.id.clone();
        if self.view.personal()? {
            graph.apply_taste(&library.taste()?);
        }
        let view = graph
            .neighborhood(&center, self.depth)
            .context("center track excluded by taste")?;
        self.format.render(&view)
    }
}

impl Format {
    fn render(self, view: &Subgraph<'_>) -> Result<String> {
        match self {
            Format::Json => Ok(serde_json::to_string_pretty(view)?),
            Format::Terminal => Ok(terminal::render(view)),
            Format::Mermaid => Ok(mermaid(view)),
        }
    }
}

fn mermaid(view: &Subgraph<'_>) -> String {
    let mut lines = vec![String::from("flowchart TD")];
    let mut ids = BTreeMap::new();
    for (index, node) in view.nodes.iter().enumerate() {
        ids.insert(node.id.as_str(), index);
        let text = label(node)
            .replace('#', "#35;")
            .replace('"', "#34;")
            .replace('<', "#60;")
            .replace('>', "#62;")
            .replace('`', "#96;");
        lines.push(format!("    n{index}[\"{text}\"]"));
    }
    for edge in &view.edges {
        let (from, to) = (ids[edge.from], ids[edge.to]);
        lines.push(format!("    n{from} --> n{to}"));
    }
    let center = ids[view.center];
    lines.push(format!("    style n{center} fill:#ce2836,color:#fff"));
    lines.join("\n")
}

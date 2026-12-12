use std::collections::BTreeMap;

use anyhow::{Context, Result, bail, ensure};
use clap::{Args, ValueEnum};
use lattice_core::graph::{Graph, Node, Subgraph};
use lattice_storage::Library;

mod terminal;

#[derive(Args)]
pub struct Query {
    /// Track UUID, title or unique search term.
    track: String,
    /// Maximum number of links from the center, ignoring direction.
    #[arg(long, default_value_t = 1)]
    depth: usize,
    /// Exclude blocked artists and disliked tracks.
    #[arg(long)]
    personal: bool,
    #[arg(long, value_enum, default_value = "terminal")]
    format: Format,
}

#[derive(Args)]
pub struct PathQuery {
    /// Starting track UUID, title or unique search term.
    from: String,
    /// Destination track UUID, title or unique search term.
    to: String,
    /// Exclude blocked artists and disliked tracks.
    #[arg(long)]
    personal: bool,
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

pub(super) fn resolve<'a>(graph: &'a Graph, track: &str, command: &str) -> Result<&'a Node> {
    ensure!(!track.trim().is_empty(), "provide a track title or ID");
    let matches = graph.resolve(track);
    match matches.as_slice() {
        [] => bail!("no matching track. Run lattice tracks search"),
        [node] => Ok(node),
        _ => {
            let mut message = format!("Multiple matches. Run lattice {command} with an ID:");
            for node in matches {
                message.push_str(&format!("\n  {}  {}", node.id, label(node)));
            }
            bail!(message)
        }
    }
}

impl PathQuery {
    pub fn render(self, library: &Library) -> Result<String> {
        let mut graph = library.graph()?;
        let from = resolve(&graph, &self.from, "path").context("starting track")?;
        let to = resolve(&graph, &self.to, "path").context("destination track")?;
        let message = format!("no observed path from {} to {}", label(from), label(to));
        let (start, end) = (from.id.clone(), to.id.clone());
        if self.personal {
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
        if self.personal {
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

fn label(node: &Node) -> String {
    let track = &node.track;
    let mut text = track.title.clone();
    if let Some(version) = &track.version {
        text.push_str(&format!(" ({version})"));
    }
    if !track.artists.is_empty() {
        text.push_str(&format!(" - {}", track.artists.join(", ")));
    }
    if !track.featured_artists.is_empty() {
        text.push_str(&format!(" ft. {}", track.featured_artists.join(", ")));
    }
    text.replace(char::is_control, " ")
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

use std::collections::BTreeMap;

use anyhow::{Context, Result, bail, ensure};
use ascii_dag::RenderOptions;
use clap::{Args, ValueEnum};
use lattice_core::graph::{Graph, Node, Subgraph};

#[derive(Args)]
pub struct Query {
    /// Track UUID, title or unique search term.
    track: String,
    /// Maximum number of links from the center, ignoring direction.
    #[arg(long, default_value_t = 1)]
    depth: usize,
    #[arg(long, value_enum, default_value = "ascii")]
    format: Format,
}

#[derive(Clone, ValueEnum)]
enum Format {
    Ascii,
    Mermaid,
    Json,
}

impl Query {
    pub fn render(self, graph: &Graph) -> Result<String> {
        ensure!(!self.track.trim().is_empty(), "provide a track title or ID");
        let matches = graph.resolve(&self.track);
        let center = match matches.as_slice() {
            [] => bail!("no matching track. Run lattice tracks search"),
            [node] => node,
            _ => {
                let mut message = String::from("Multiple matches. Run lattice graph with an ID:");
                for node in matches {
                    message.push_str(&format!("\n  {}  {}", node.id, label(node)));
                }
                bail!(message)
            }
        };
        let view = graph
            .neighborhood(&center.id, self.depth)
            .context("missing center track")?;
        match self.format {
            Format::Json => Ok(serde_json::to_string_pretty(&view)?),
            Format::Ascii => Ok(ascii(&view)),
            Format::Mermaid => Ok(mermaid(&view)),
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

fn ascii(view: &Subgraph<'_>) -> String {
    let labels: Vec<_> = view
        .nodes
        .iter()
        .map(|node| {
            if node.id == view.center {
                format!("* {}", label(node))
            } else {
                label(node)
            }
        })
        .collect();
    let diagram = draw(view, &labels);
    if diagram.lines().all(|line| line.chars().count() <= 80) {
        return diagram;
    }
    let mut compact = Vec::new();
    let mut legend = Vec::new();
    for (index, node) in view.nodes.iter().enumerate() {
        let number = index + 1;
        let mark = if node.id == view.center { "* " } else { "" };
        let title = node.track.title.replace(char::is_control, " ");
        compact.push(format!("{mark}{number}. {title}"));
        legend.push(format!("{number:>2}. {}", labels[index]));
    }
    format!("{}\n\n{}", draw(view, &compact), legend.join("\n"))
}

fn draw(view: &Subgraph<'_>, labels: &[String]) -> String {
    let mut graph = ascii_dag::Graph::new();
    let mut ids = BTreeMap::new();
    for (index, (node, text)) in view.nodes.iter().zip(labels).enumerate() {
        ids.insert(node.id.as_str(), index);
        graph.add_node(index, text.as_str());
    }
    for edge in &view.edges {
        graph.add_edge(ids[edge.from], ids[edge.to], None);
    }
    let layout = graph.compute_layout();
    let output = layout.render_string(&RenderOptions::ascii());
    output.trim_end().to_owned()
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

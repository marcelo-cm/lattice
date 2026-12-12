use anyhow::{Result, bail, ensure};
use lattice_core::graph::Graph;
use lattice_core::track::{Node, Track};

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

pub(super) fn label(node: &Node) -> String {
    track_label(&node.track)
}

pub(super) fn track_label(track: &Track) -> String {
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

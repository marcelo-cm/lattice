use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, IsTerminal};

use lattice_core::graph::{Node, Subgraph};
use unicode_width::UnicodeWidthStr;

struct Caption {
    lines: Vec<String>,
    focus: bool,
}

impl Caption {
    fn new(node: &Node, focus: bool) -> Self {
        let track = &node.track;
        let mark = if focus { "◉ " } else { "" };
        let mut artists = track.artists.join(", ");
        if !track.featured_artists.is_empty() {
            artists.push_str(&format!(" ft. {}", track.featured_artists.join(", ")));
        }
        let mut lines = vec![format!("{mark}{}", track.title)];
        lines.extend(track.version.iter().cloned());
        if !artists.is_empty() {
            lines.push(artists);
        }
        for line in &mut lines {
            *line = line.replace(char::is_control, " ");
        }
        Self { lines, focus }
    }

    fn width(&self) -> usize {
        self.lines.iter().map(|s| s.width()).max().unwrap_or(0)
    }
}

pub(super) fn render(view: &Subgraph<'_>) -> String {
    let color = io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none();
    diagram(view, color).unwrap_or_else(|| {
        // Cycles and overlapping junctions need explicit endpoints.
        let mut labels = BTreeMap::new();
        for node in &view.nodes {
            let mark = if node.id == view.center { "◉ " } else { "" };
            labels.insert(node.id.as_str(), format!("{mark}{}", super::label(node)));
        }
        view.edges
            .iter()
            .map(|e| format!("{} → {}", labels[e.from], labels[e.to]))
            .collect::<Vec<_>>()
            .join("\n")
    })
}

fn diagram(view: &Subgraph<'_>, color: bool) -> Option<String> {
    // Every observed move must descend exactly one row.
    let mut neighbors = BTreeMap::<_, Vec<_>>::new();
    for edge in &view.edges {
        neighbors.entry(edge.from).or_default().push((edge.to, 1));
        neighbors.entry(edge.to).or_default().push((edge.from, -1));
    }
    let mut levels = BTreeMap::from([(view.center, 0_i64)]);
    let mut rows = BTreeMap::<_, Vec<_>>::new();
    let mut queue = std::collections::VecDeque::from([view.center]);
    while let Some(id) = queue.pop_front() {
        let level = levels[id];
        rows.entry(level).or_default().push(id);
        for &(next, delta) in neighbors.get(id).into_iter().flatten() {
            match levels.insert(next, level + delta) {
                None => queue.push_back(next),
                Some(old) if old != level + delta => return None,
                _ => {}
            }
        }
    }

    let mut captions = BTreeMap::new();
    let mut step = 10;
    for node in &view.nodes {
        let caption = Caption::new(node, node.id == view.center);
        let half = caption.width().div_ceil(2);
        if rows[&levels[node.id.as_str()]].len() > 1 {
            step = step.max(half + 2);
        }
        captions.insert(node.id.as_str(), caption);
    }

    let count = rows.values().map(Vec::len).max()?;
    let mut margin = 0;
    let mut columns = BTreeMap::new();
    for row in rows.values() {
        for (index, id) in row.iter().enumerate() {
            let offset = (count - row.len() + 2 * index) * step;
            margin = margin.max((captions[id].width() / 2).saturating_sub(offset));
            columns.insert(*id, offset);
        }
    }
    for column in columns.values_mut() {
        *column += margin;
    }
    let mut links = BTreeMap::<_, Vec<_>>::new();
    for edge in &view.edges {
        links
            .entry(levels[edge.from])
            .or_default()
            .push((columns[edge.from], columns[edge.to]));
    }

    let mut output = Vec::new();
    for (level, row) in rows {
        let height = row.iter().map(|id| captions[id].lines.len()).max()?;
        for i in 0..height {
            let mut line = String::new();
            let mut cursor = 0;
            for id in &row {
                let caption = &captions[id];
                if let Some(text) = caption.lines.get(i) {
                    let start = columns[id] - text.width() / 2;
                    line.push_str(&" ".repeat(start - cursor));
                    let style = if caption.focus { "1;91" } else { "1;97" };
                    line.push_str(&paint(text, if i == 0 { style } else { "2" }, color));
                    cursor = start + text.width();
                }
            }
            output.push(line);
        }
        if let Some(edges) = links.get_mut(&level) {
            for line in connectors(edges)? {
                output.push(paint(line.trim_end(), "2", color));
            }
        }
    }
    Some(output.join("\n"))
}

fn paint(text: &str, style: &str, color: bool) -> String {
    if color {
        format!("\x1b[{style}m{text}\x1b[0m")
    } else {
        text.to_owned()
    }
}

fn connectors(edges: &mut [(usize, usize)]) -> Option<Vec<String>> {
    edges.sort_by_key(|&(a, b)| a.min(b));
    let width = edges.iter().map(|&(a, b)| a.max(b)).max()? + 1;
    let mut stems = vec![' '; width];
    let mut joins = stems.clone();
    let mut arrows = stems.clone();
    let mut index = 0;
    while index < edges.len() {
        let (a, b) = edges[index];
        let left = a.min(b);
        let mut right = a.max(b);
        let mut sources = BTreeSet::new();
        let mut targets = BTreeSet::new();
        while let Some(&(x, y)) = edges.get(index) {
            if x.min(y) > right {
                break;
            }
            sources.insert(x);
            targets.insert(y);
            stems[x] = '│';
            arrows[y] = '▼';
            right = right.max(x).max(y);
            index += 1;
        }
        // A single horizontal bar can represent a split or a merge, never both.
        if sources.len() > 1 && targets.len() > 1 {
            return None;
        }
        joins[left..=right].fill('─');
        for x in sources.union(&targets).copied() {
            joins[x] = match (sources.contains(&x), targets.contains(&x), x) {
                (true, true, _) if left == right => '│',
                (true, true, _) if x == left => '├',
                (true, true, _) if x == right => '┤',
                (true, true, _) => '┼',
                (true, _, _) if x == left => '└',
                (true, _, _) if x == right => '┘',
                (true, _, _) => '┴',
                (_, _, _) if x == left => '┌',
                (_, _, _) if x == right => '┐',
                _ => '┬',
            };
        }
    }
    let mut lines = vec![stems.iter().collect()];
    if joins != stems {
        lines.push(joins.iter().collect());
    }
    lines.push(arrows.iter().collect());
    Some(lines)
}

use std::collections::BTreeSet;
use std::path::Path;

use lattice_storage::SeratoFrame;
use serde_json::Value;

#[derive(Default)]
pub(super) struct Practice {
    start: Option<(i64, i64)>,
    draft: Option<Value>,
    pub(super) marked: BTreeSet<(String, String)>,
    message: String,
    active: bool,
}

impl Practice {
    pub(super) fn observe(&mut self, path: &Path, frame: Option<&SeratoFrame>) {
        self.active = false;
        self.message.clear();
        let Some(frame) = frame else { return };
        let (session, first) = *self.start.get_or_insert((frame.session_id, frame.entry_id));
        if session != frame.session_id {
            self.message = "New Serato session. End this practice before restarting.".into();
            return;
        }
        match frame.practice(path, first) {
            Ok(draft) => {
                self.draft = Some(draft);
                self.active = true;
            }
            Err(error) => self.message = format!("Capture paused · {error}"),
        }
    }

    fn entries(&self) -> &[Value] {
        self.draft
            .as_ref()
            .and_then(|d| d["entries"].as_array())
            .map_or(&[], Vec::as_slice)
    }

    fn last_pair(&self) -> Option<((String, String), String)> {
        let [.., from, to] = self.entries() else {
            return None;
        };
        if !self.active {
            return None;
        }
        let title = |e: &Value| {
            e["candidates"]["played"]["title"]
                .as_str()
                .map(|s| s.replace(char::is_control, " "))
        };
        let label = format!("{} → {}", title(from)?, title(to)?);
        Some((
            (
                from["key"].as_str()?.to_owned(),
                to["key"].as_str()?.to_owned(),
            ),
            label,
        ))
    }

    pub(super) fn toggle(&mut self) {
        let Some((pair, label)) = self.last_pair() else {
            self.message = "Need two consecutive identified plays to mark.".into();
            return;
        };
        self.message = if self.marked.remove(&pair) {
            format!("Unmarked · {label}")
        } else {
            self.marked.insert(pair);
            format!("✓ Marked · {label}")
        };
    }

    pub(super) fn finish(&mut self) -> Option<String> {
        if self.entries().len() < 2 {
            self.message = "Play at least two tracks before review.".into();
            return None;
        }
        self.draft.as_ref().map(Value::to_string)
    }

    pub(super) fn help(&self) -> String {
        let mut help = format!(
            "Practice · {} plays · {} marked   m mark/unmark · end review · quit",
            self.entries().len(),
            self.marked.len()
        );
        if !self.message.is_empty() {
            help.push_str(&format!("\n  {}", self.message));
        }
        help
    }
}

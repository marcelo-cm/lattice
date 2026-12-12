use std::path::Path;

use anyhow::{Context, Result};
use lattice_core::graph::Direction;
use lattice_storage::Library;
use serde_json::json;

#[test]
fn only_personal_close_contributes_confirmed_neighbors() -> Result<()> {
    let mut library = Library::open(Path::new(":memory:"))?;
    let entries = ["A", "B"].map(|key| {
        json!({
            "key": key, "selected": "mix",
            "candidates": {"mix": {"title": key, "artists": ["DJ"]}},
            "evidence": [{"type": "tracklist", "source": "list"}]
        })
    });
    let raw = json!({
        "schema_version":1,"title":"Source","primary_source":"list",
        "sources":{"list":{"type":"tracklist","url":"https://example.org/set"}},
        "entries": entries
    });
    library.import(&raw.to_string())?;
    let graph = library.graph()?;
    let a = graph.resolve("A")[0];
    let b = graph.resolve("B")[0];

    library.start_session()?;
    assert!(library.start_session().is_err());
    library.advance_session(Some(a), Some(1))?;
    library.advance_session(Some(b), Some(2))?;
    assert!(library.end_session(false)?.set_id.is_none());
    assert_eq!(library.list()?.len(), 1);

    library.start_session()?;
    library.advance_session(Some(a), None)?;
    library.advance_session(None, None)?;
    library.advance_session(Some(b), None)?;
    let open = library.session_status(None)?;
    assert_eq!(open.observation_count(), 0);
    assert!(open.focus().1.is_none());
    library.undo_session_step()?;
    library.advance_session(Some(a), None)?;
    library.advance_session(Some(b), None)?;
    let closed = library.end_session(true)?;
    assert_eq!((closed.play_count(), closed.observation_count()), (3, 1));
    assert!(library.end_session(true).is_err());
    assert_eq!(library.list()?.len(), 2);
    let graph = library.graph()?;
    let moves = graph
        .transitions(&a.id, Direction::From)
        .context("missing track")?;
    assert_eq!(moves.len(), 1);
    assert_eq!(moves[0].stats.personal.count, 1);
    assert_eq!(moves[0].stats.imported.count, 1);
    Ok(())
}

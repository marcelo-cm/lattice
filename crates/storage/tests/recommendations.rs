use std::collections::BTreeSet;
use std::path::Path;

use anyhow::Result;
use lattice_core::session::SetId;
use lattice_core::taste::{Rating, Taste};
use lattice_storage::Library;
use serde_json::json;

#[test]
fn replay_excludes_its_evidence_before_ranking_and_filters_choices() -> Result<()> {
    let mut library = Library::open(Path::new(":memory:"))?;
    for (name, destination) in [("held", "B"), ("other", "C"), ("again", "C")] {
        let entries = ["A", destination].map(|key| {
            json!({
                "key":key, "selected":"song",
                "candidates":{"song":{"title":key,"artists":["DJ"]}},
                "evidence":[{"type":"tracklist","source":"list"}]
            })
        });
        let document = json!({
            "schema_version":1,"title":name,"primary_source":"list",
            "sources":{"list":{"type":"tracklist","url":format!("https://example.org/{name}")}},
            "entries":entries
        });
        library.import(&document.to_string())?;
    }
    let held = library.list()?[0].id;
    let graph = library.replay_graph(SetId(held))?;
    let a = &graph.resolve("A")[0].id;
    let c = &graph.resolve("C")[0].id;
    let available = BTreeSet::from([c.clone()]);
    let mut taste = Taste::default();
    let choices = graph.session_suggestions(a, std::iter::empty(), &taste, None);
    assert_eq!(choices.len(), 1);
    assert_eq!(&choices[0].track.id, c);
    assert_eq!(choices[0].stats.imported.followups, 2);
    assert_eq!(choices[0].weight.total, 2);
    assert!(
        graph
            .session_suggestions(a, std::iter::once(c.as_str()), &taste, Some(&available))
            .is_empty()
    );
    assert!(
        graph
            .session_suggestions(a, std::iter::empty(), &taste, Some(&BTreeSet::new()))
            .is_empty()
    );
    taste.ratings.insert(c.clone(), Rating::Dislike);
    assert!(
        graph
            .session_suggestions(a, std::iter::empty(), &taste, Some(&available))
            .is_empty()
    );
    Ok(())
}

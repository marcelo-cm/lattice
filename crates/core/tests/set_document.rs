use lattice_core::set::SetDocument;
use serde_json::json;

#[test]
fn candidate_keys_are_local_to_each_entry() {
    let mut document = json!({
        "schema_version": 1,
        "title": "Practice",
        "primary_source": "list",
        "sources": {"list": {"type": "tracklist", "url": "https://example.org/set"}},
        "entries": [
            {
                "key": "first",
                "candidates": {"club": {"title": "Track A"}},
                "selected": "club",
                "evidence": [{"source": "list", "type": "tracklist", "candidate": "club"}]
            },
            {
                "key": "second",
                "candidates": {},
                "selected": null,
                "evidence": [{"source": "list", "type": "tracklist"}]
            }
        ]
    });
    assert!(SetDocument::parse(&document.to_string()).is_ok());

    for pointer in ["/sources/list/type", "/entries/0/evidence/0/type"] {
        let mut invalid = document.clone();
        if let Some(kind) = invalid.pointer_mut(pointer) {
            *kind = json!("track_list");
        }
        let input = invalid.to_string();
        assert!(SetDocument::parse(&input).is_err());
        assert!(SetDocument::parse_saved(&input).is_ok());
    }

    document["entries"][1]["selected"] = json!("club");
    let result = SetDocument::parse(&document.to_string());
    assert!(result.is_err_and(|e| e.contains("entries[1].selected")));
}

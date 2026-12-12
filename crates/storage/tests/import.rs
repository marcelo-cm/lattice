use std::path::Path;

use anyhow::Result;
use lattice_storage::{Import, Library};
use serde_json::json;

#[test]
fn repeated_import_preserves_the_first_document() -> Result<()> {
    let mut library = Library::open(Path::new(":memory:"))?;
    let mut set = json!({
        "schema_version": 1,
        "title": "Practice",
        "primary_source": "list",
        "sources": {"list": {"type": "tracklist", "url": "https://example.org/set"}},
        "entries": [{
            "key": "gap",
            "candidates": {},
            "selected": null,
            "evidence": [{"source": "list", "type": "tracklist"}]
        }]
    });
    let original = serde_json::to_string_pretty(&set)?;
    let Import::Added(id, uuid) = library.import(&original)? else {
        anyhow::bail!("first import should create a set");
    };
    assert_eq!(uuid, "053db0a0-099a-5ea0-9185-97699b6f3a41");
    let repeated = library.import(&set.to_string())?;
    assert!(matches!(repeated, Import::Existing(saved, key) if saved == id && key == uuid));

    set["title"] = json!("Revision");
    assert!(library.import(&set.to_string()).is_err());
    assert_eq!(library.list()?.len(), 1);
    assert_eq!(library.inspect(&id.to_string())?, original);
    assert_eq!(library.inspect(&uuid)?, original);
    Ok(())
}

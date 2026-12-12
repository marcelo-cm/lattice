use anyhow::Result;
use lattice_core::track::new_recording_id;
use lattice_storage::Library;
use rusqlite::Connection;
use serde_json::json;

#[test]
fn doctor_rejects_a_catalog_key_that_disagrees_with_its_credits() -> Result<()> {
    let path = std::env::temp_dir().join(new_recording_id());
    drop(Library::open(&path)?);
    let db = Connection::open(&path)?;
    db.execute(
        "INSERT INTO catalog_assets(id,match_key,track,streaming,missing,stale)
         VALUES (1,'wrong',?1,1,0,0)",
        [json!({"title":"Intro","artists":["Example DJ"]}).to_string()],
    )?;
    drop(db);
    let audit = Library::doctor(&path);
    assert!(
        audit
            .findings
            .iter()
            .any(|finding| finding.code == "REC001")
    );
    std::fs::remove_file(path)?;
    Ok(())
}

#[test]
fn matching_ranks_punctuation_before_typos_and_separates_edits() -> Result<()> {
    let path = std::env::temp_dir().join(format!("{}.sqlite3", new_recording_id()));
    let mut library = Library::open(&path)?;
    let entries = [
        ("Night Drive", None),
        ("Night Drive!", None),
        ("Night Drve", None),
        ("Night Drive", Some("Club edit")),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (title, version))| {
        json!({
            "key":format!("entry{i}"),"selected":"one",
            "candidates":{"one":{"title":title,"artists":["A"],"version":version}},
            "evidence":[{"source":"list","type":"tracklist"}]
        })
    })
    .collect::<Vec<_>>();
    let set = json!({
        "schema_version":1,"title":"Practice","primary_source":"list","artists":["DJ One"],
        "sources":{"list":{"type":"tracklist","url":"https://example.org/drive"}},
        "entries":entries
    });
    library.import(&set.to_string())?;
    let pairs = library.identity_candidates()?;
    let rows = &pairs["candidates"];
    assert_eq!(rows.as_array().map(Vec::len), Some(3));
    assert_eq!(rows[0]["priority"], 2);
    assert_eq!(rows[1]["cautions"], json!(["similar_title"]));
    drop(library);
    std::fs::remove_file(path)?;
    Ok(())
}

#[test]
fn doctor_distinguishes_review_from_corruption_without_writing() -> Result<()> {
    let path = std::env::temp_dir().join(format!("{}.sqlite3", new_recording_id()));
    let mut library = Library::open(&path)?;
    let mut set = json!({
        "schema_version":1,"title":"Practice","primary_source":"list","artists":["DJ One"],
        "sources":{"list":{"type":"tracklist","url":"https://example.org/first"}},
        "entries":[
            {"key":"a","selected":"one","candidates":{"one":{"title":"Pulse","artists":["A"]}},
             "evidence":[{"source":"list","type":"tracklist"}]},
            {"key":"b","selected":"one","candidates":{"one":{"title":"Pulse","artists":["A"],"featured_artists":["B"]}},
             "evidence":[{"source":"list","type":"tracklist"}]}
        ]
    });
    library.import(&set.to_string())?;
    set["sources"]["list"]["url"] = json!("https://example.org/second");
    set["artists"] = json!(["@djone"]);
    set["entries"][0]["candidates"]["one"]["artists"] = json!(["A", "B"]);
    library.import(&set.to_string())?;
    drop(library);
    let before = std::fs::read(&path)?;
    let audit = Library::doctor(&path);
    assert!(audit.complete);
    assert_eq!(audit.errors(), 0);
    assert_eq!(audit.coverage.observations, 2);
    assert_eq!(
        audit.findings.iter().map(|f| f.code).collect::<Vec<_>>(),
        ["ART001", "REC002"]
    );
    assert_eq!(audit.findings[1].ids.len(), 2);
    assert_eq!(before, std::fs::read(&path)?);
    let mut library = Library::open(&path)?;
    let alias = library.alias("@djone", "DJ One", "Verified credit")?;
    let ids = &audit.findings[1].ids;
    let pairs = library.identity_candidates()?;
    assert_eq!(pairs["candidates"].as_array().map(Vec::len), Some(3));
    let rejected = library.reject(&ids[0], &ids[1], "Different edits")?;
    let filtered = library.identity_candidates()?;
    assert_eq!(filtered["candidates"].as_array().map(Vec::len), Some(2));
    assert!(Library::doctor(&path).findings.is_empty());
    assert!(library.merge(&ids[1], &ids[0], "Reversed").is_err());
    library.undo_identity(rejected, "Recheck edit")?;
    assert_eq!(library.identity_candidates()?, pairs);
    library.undo_identity(alias, "Recheck spelling")?;
    assert_eq!(Library::doctor(&path).findings.len(), 2);
    assert_eq!(library.identity_history()?.len(), 2);
    drop(library);
    let db = Connection::open(&path)?;
    db.execute(
        "DELETE FROM entry_bindings WHERE entry_key='b' AND set_id=1",
        [],
    )?;
    drop(db);
    let broken = Library::doctor(&path);
    assert!(!broken.complete);
    assert!(
        broken
            .findings
            .iter()
            .any(|f| f.code == "REC001" && f.severity == "error")
    );
    std::fs::remove_file(path)?;
    Ok(())
}

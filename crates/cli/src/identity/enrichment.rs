mod http;
mod spotify;

use std::collections::BTreeMap;
use std::thread::sleep;
use std::time::Duration;

use anyhow::{Context, Result};
use lattice_core::track::compact;
use serde_json::{Value, json};

fn names(list: &Value) -> Vec<&str> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| a["name"].as_str())
        .collect()
}

fn quote(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

fn musicbrainz(title: &str, artist: &str) -> Result<Value, String> {
    let query = format!(
        "query=recording:\"{}\" AND artist:\"{}\"",
        quote(title),
        quote(artist)
    );
    let fetch = || {
        http::request(
            "https://musicbrainz.org/ws/2/recording/",
            &[
                "--get",
                "--data-urlencode",
                &query,
                "--data",
                "fmt=json&limit=25",
            ],
            None,
        )
    };
    let mut result = fetch();
    for delay in [2, 4] {
        if !matches!(
            result.as_ref().map_err(String::as_str),
            Err("http_503" | "request_failed")
        ) {
            break;
        }
        sleep(Duration::from_secs(delay));
        result = fetch();
    }
    let body = result?;
    let rows = body["recordings"].as_array().ok_or("invalid_response")?;
    let records: Vec<_> = rows
        .iter()
        .map(|r| {
            json!({
                "id":r["id"],"title":r["title"],"artists":names(&r["artist-credit"]),
                "duration_ms":r["length"],"isrcs":r["isrcs"],"note":r["disambiguation"],
                "video":r["video"],"release":r["releases"][0]["title"]
            })
        })
        .collect();
    Ok(json!({"total":body["count"],"recordings":records}))
}

fn strings(list: &Value) -> impl Iterator<Item = &str> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
}

fn evidence(node: &Value, mb: &Value) -> Vec<Value> {
    if node["version"]
        .as_str()
        .is_some_and(|v| !v.trim().is_empty())
    {
        return Vec::new();
    }
    let title = compact(node["title"].as_str().unwrap_or_default());
    let credits: Vec<_> = strings(&node["artists"])
        .chain(strings(&node["featured_artists"]))
        .map(compact)
        .collect();
    mb["recordings"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| {
            let note = r["note"].as_str().unwrap_or_default().to_lowercase();
            r["video"] != true
                && r["id"].as_str().is_some_and(|id| !id.is_empty())
                && matches!(note.as_str(), "" | "clean" | "explicit")
                && strings(&r["isrcs"]).any(|id| !id.is_empty())
                && compact(r["title"].as_str().unwrap_or_default()) == title
                && strings(&r["artists"])
                    .map(compact)
                    .eq(credits.iter().cloned())
        })
        .cloned()
        .collect()
}

fn comparison(a: &[Value], b: &[Value]) -> &'static str {
    if a.is_empty() || b.is_empty() {
        return "insufficient_evidence";
    }
    if a.iter().any(|x| {
        b.iter().any(|y| {
            x["id"] == y["id"]
                || strings(&x["isrcs"])
                    .any(|id| !id.is_empty() && strings(&y["isrcs"]).any(|other| other == id))
        })
    }) {
        return "shared_catalog_evidence";
    }
    "distinct_catalog_options"
}

pub(super) fn report(mut local: Value, spotify: bool) -> Result<Value> {
    let mut cache = BTreeMap::new();
    let mut catalog = spotify::Catalog::default();
    let mut lookups = Vec::new();
    let mut limited = false;
    for pair in local["candidates"]
        .as_array_mut()
        .context("missing pairs")?
    {
        let mut failed = false;
        for side in ["first", "second"] {
            let node = &mut pair[side];
            let title = node["title"].as_str().context("missing title")?;
            let artist = node["artists"][0].as_str().context("missing artist")?;
            let key = (title.to_lowercase(), artist.to_lowercase());
            let index = *cache.entry(key).or_insert_with(|| {
                if !lookups.is_empty() && !limited {
                    sleep(Duration::from_millis(1100));
                }
                let mb = if limited {
                    json!({"error":"rate_limited"})
                } else {
                    musicbrainz(title, artist).unwrap_or_else(|code| {
                        limited = code == "http_429";
                        json!({"error":code})
                    })
                };
                let mut lookup = json!({"title":title,"artist":artist,"musicbrainz":mb});
                if spotify {
                    lookup["spotify"] = catalog.display(title, artist);
                }
                lookups.push(lookup);
                lookups.len() - 1
            });
            node["lookup"] = json!(index);
            let mb = &lookups[index]["musicbrainz"];
            failed |= mb.get("error").is_some();
            node["musicbrainz_evidence"] = json!(evidence(node, mb));
        }
        let items = |side: &str| {
            pair[side]["musicbrainz_evidence"]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default()
        };
        pair["comparison"] = json!(if failed {
            "lookup_failed"
        } else {
            comparison(items("first"), items("second"))
        });
    }
    local["lookups"] = json!(lookups);
    Ok(local)
}

#[cfg(test)]
mod tests {
    use super::{comparison, evidence};
    use serde_json::json;

    #[test]
    fn separate_guest_versions_and_ignore_dj_excerpts() {
        let mut node = json!({"title":"Pulse","artists":["A"]});
        let catalog = json!({"recordings":[
            {"id":"one","title":"Pulse","artists":["A"],"isrcs":["X"]},
            {"id":"two","title":"Pulse","artists":["A","B"],"isrcs":["Y"]},
            {"id":"mix","title":"Pulse","artists":["A"],"isrcs":["Y"],"note":"part of DJ mix"}
        ]});
        let solo = evidence(&node, &catalog);
        node["featured_artists"] = json!(["B"]);
        let guest = evidence(&node, &catalog);
        assert_eq!(comparison(&solo, &guest), "distinct_catalog_options");
        assert_eq!(comparison(&solo, &solo), "shared_catalog_evidence");
        node["version"] = json!("Club edit");
        assert_eq!(
            comparison(&solo, &evidence(&node, &catalog)),
            "insufficient_evidence"
        );
    }
}

use std::process::Command;

use serde_json::{Value, json};

use super::http::{pipe, request};

fn token() -> Result<String, String> {
    let pair = Command::new("/usr/bin/security")
        .args([
            "find-generic-password",
            "-s",
            "org.lattice.spotify",
            "-a",
            "client",
            "-w",
        ])
        .output()
        .map_err(|_| "keychain_unavailable")?;
    if !pair.status.success() {
        return Err("keychain_unavailable".into());
    }
    let pair = std::str::from_utf8(&pair.stdout)
        .map_err(|_| "invalid_credentials")?
        .trim_end();
    let (id, secret) = pair.split_once(':').ok_or("invalid_credentials")?;
    if id.is_empty() || secret.is_empty() || secret.contains(':') {
        return Err("invalid_credentials".into());
    }
    let encoded = pipe(Command::new("/usr/bin/base64"), pair.as_bytes())?;
    let basic = std::str::from_utf8(&encoded)
        .map_err(|_| "encoding_failed")?
        .trim();
    let body = request(
        "https://accounts.spotify.com/api/token",
        &["--data", "grant_type=client_credentials"],
        Some(&format!("Basic {basic}")),
    )?;
    let access = body["access_token"]
        .as_str()
        .filter(|v| !v.is_empty())
        .ok_or("missing_token")?;
    Ok(format!("Bearer {access}"))
}

#[derive(Default)]
pub(super) struct Catalog {
    auth: Option<Result<String, String>>,
}

impl Catalog {
    pub(super) fn display(&mut self, title: &str, artist: &str) -> Value {
        let result = self
            .auth
            .get_or_insert_with(token)
            .as_ref()
            .map_err(Clone::clone)
            .and_then(|auth| search(title, artist, auth));
        match result {
            Ok(items) => json!({"provider":"Spotify","tracks":items}),
            Err(code) => {
                if matches!(code.as_str(), "http_401" | "http_403" | "http_429") {
                    self.auth = Some(Err(code.clone()));
                }
                json!({"provider":"Spotify","error":code})
            }
        }
    }
}

fn search(title: &str, artist: &str, auth: &str) -> Result<Vec<Value>, String> {
    let body = request(
        "https://api.spotify.com/v1/search",
        &[
            "--get",
            "--data-urlencode",
            &format!("q=track:{title} artist:{artist}"),
            "--data",
            "type=track&limit=10&market=US",
        ],
        Some(auth),
    )?;
    let tracks = body["tracks"]["items"]
        .as_array()
        .ok_or("invalid_response")?;
    Ok(tracks
        .iter()
        .map(|t| {
            json!({
                "name":t["name"], "artists":super::names(&t["artists"]),
                "duration_ms":t["duration_ms"], "url":t["external_urls"]["spotify"],
                "id":t["id"],"isrc":t["external_ids"]["isrc"]
            })
        })
        .collect())
}

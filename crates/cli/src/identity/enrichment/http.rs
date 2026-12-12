use std::io::Write;
use std::process::{Command, Stdio};

use serde_json::Value;

pub(super) fn pipe(mut cmd: Command, input: &[u8]) -> Result<Vec<u8>, String> {
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "tool_unavailable")?;
    let written = child
        .stdin
        .take()
        .ok_or("stdin_unavailable")?
        .write_all(input);
    let result = child.wait_with_output().map_err(|_| "tool_failed")?;
    if !result.status.success() || written.is_err() {
        return Err("request_failed".into());
    }
    Ok(result.stdout)
}

// Fixed HTTPS endpoints only. Disable curl configuration and keep credentials out of argv.
pub(super) fn request(url: &str, params: &[&str], auth: Option<&str>) -> Result<Value, String> {
    let mut cmd = Command::new("/usr/bin/curl");
    cmd.args([
        "-q",
        "--silent",
        "--max-time",
        "20",
        "--max-filesize",
        "12582912",
        "--user-agent",
        "Lattice/0.1.0 (https://github.com/marcelo-cm/lattice)",
        "--write-out",
        "\\n%{http_code}",
        url,
    ])
    .args(params);
    let mut header = String::new();
    if let Some(auth) = auth {
        if auth.contains(['\r', '\n']) {
            return Err("invalid_authorization".into());
        }
        cmd.args(["--header", "@-"]);
        header = format!("Authorization: {auth}\n");
    }
    let bytes = pipe(cmd, header.as_bytes())?;
    let text = std::str::from_utf8(&bytes).map_err(|_| "invalid_response")?;
    let (body, status) = text.rsplit_once('\n').ok_or("missing_status")?;
    if status != "200" {
        return Err(format!("http_{status}"));
    }
    serde_json::from_str(body).map_err(|_| "invalid_response".into())
}

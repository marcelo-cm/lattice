# Optional Spotify catalog access on macOS

[Architecture](../../architecture/data-model.md) · [Documentation](../../README.md)

Lattice runs offline. Skip this page to import sets, inspect the graph or get recommendations. The current CLI has no Spotify commands. The manual check below never opens the library.

## Scope

Use your own registered app for a private installation. The [Client Credentials flow](https://developer.spotify.com/documentation/web-api/tutorials/client-credentials-flow) authenticates an app for eligible catalog requests. It needs no user refresh token. Never distribute a shared secret in a binary. For future user sign-in, evaluate [authorization with PKCE](https://developer.spotify.com/documentation/web-api/tutorials/code-pkce-flow) separately.

The [Spotify Developer Policy, section III](https://developer.spotify.com/policy) restricts analysis and AI ingestion of Spotify content. Keep responses out of model prompts, training, scoring, benchmarks and shared fixtures. Personal use alone does not establish an exception. Review access, display, attribution and retention terms before shipping an adapter. A successful token exchange only verifies connectivity.

## Set up a local check today

1. In the [developer dashboard](https://developer.spotify.com/dashboard), select your app with Web API access. Locate its client ID and secret. If already configured, skip to step 3.
2. Run this command in macOS Terminal. At the hidden password prompt enter the client ID, one colon and the client secret as one line. Repeat if prompted. Leave the final `-w` bare to keep the credential out of shell history and process arguments. Clear the clipboard if used.

```sh
/usr/bin/security add-generic-password -s org.lattice.spotify -a client -l "Lattice Spotify" -T "" -w
```

3. With Python 3 available, paste this entire block into Terminal. Approve just this read if Keychain asks. It checks app authentication and [one catalog request](https://developer.spotify.com/documentation/web-api/reference/get-track). Only status codes are printed.

```sh
python3 - <<'PY'
import base64
import http.client
import json
import subprocess

item = subprocess.run(
    ["/usr/bin/security", "find-generic-password", "-s", "org.lattice.spotify",
     "-a", "client", "-w"], capture_output=True
)
if item.returncode:
    raise SystemExit("Keychain item unavailable or access declined.")
pair = item.stdout.rstrip(b"\r\n")
if pair.count(b":") != 1 or not all(pair.split(b":")):
    raise SystemExit("Expected an ID and secret separated by one colon.")
auth = http.client.HTTPSConnection("accounts.spotify.com", timeout=15)
auth.request("POST", "/api/token", "grant_type=client_credentials", {
    "Content-Type": "application/x-www-form-urlencoded",
    "Authorization": "Basic " + base64.b64encode(pair).decode("ascii"),
})
response = auth.getresponse()
print("Token HTTP", response.status)
if response.status != 200:
    raise SystemExit(1)
token = json.loads(response.read())["access_token"]
api = http.client.HTTPSConnection("api.spotify.com", timeout=15)
api.request("GET", "/v1/tracks/11dFghVXANMlKmJXsNCbNl",
            headers={"Authorization": "Bearer " + token})
response = api.getresponse()
print("Track HTTP", response.status)
raise SystemExit(0 if response.status == 200 else 1)
PY
```

Two 200 responses indicate success. For token rejection, check the pair. For a 403, check app access. For a 429, wait for the provider's retry interval. Keep credentials, headers and raw error bodies out of issues.

Remove the local copy with the command below. This leaves the provider app and other devices unchanged. To rotate, update the provider secret and any other consumers, then replace this item. Configure each Mac separately.

```sh
/usr/bin/security delete-generic-password -s org.lattice.spotify -a client
```

## Proposed CLI behavior

| Proposed command | Result |
| --- | --- |
| `lattice spotify setup` | Require a terminal. Read both fields without echo, verify before saving and ask before replacing an item. Preserve the old item on cancellation or failure. |
| `lattice spotify status` | Inspect local metadata only. Report configured, missing or inaccessible without fetching the password or calling Spotify. |
| `lattice spotify check` | Explicit network check. Read with Keychain consent, use an in-memory token and return sanitized status. |
| `lattice spotify forget` | Confirm deletion of this item only. No library mutation or remote revocation. |

Use macOS Security APIs directly. Preserve the service, account and UTF-8 pair format above. Never accept secrets in flags or save them in config, SQLite, logs or JSON output. Fail closed if Keychain is unavailable. Never prompt during unrelated operations. Agent results may include a stable error code and retry delay.

Before shipping, exercise missing credentials, denied access, failed rotation, offline use, redaction and deletion with synthetic credentials. Keep live provider access outside CI.

"""Screen Git index contents without printing any matched data."""
import json
import os
import re
import subprocess
import sys
from pathlib import Path

AUDIO = {".mp3", ".wav", ".aif", ".aiff", ".flac", ".m4a", ".ogg", ".aac", ".opus"}
PRIVATE = re.compile(
    rb"/(?:Users|home)/[^/\s]+/|-----BEGIN (?:[A-Z0-9 ]+ )?PRIVATE KEY-----"
    rb"|(?:gh[pousr]_|github_pat_)[A-Za-z0-9_]{36,}|AKIA[A-Z0-9]{16}"
)


def problem(path, data):
    if path.suffix.lower() in AUDIO or data.startswith((b"ID3", b"fLaC", b"OggS")):
        return "audio"
    if data.startswith(b"SQLite format 3\0"):
        return "SQLite database"
    if PRIVATE.search(data):
        return "home path or credential"
    if data.lstrip().startswith(b"{"):
        try:
            doc = json.loads(data)
        except (ValueError, UnicodeError):
            return None
        if {"primary_source", "sources", "entries"} <= doc.keys():
            return "set export"
    return None


def main():
    args = (["diff", "--cached", "--name-only", "--diff-filter=ACMRT"]
            if "--staged" in sys.argv else ["ls-files", "--cached"])
    paths = subprocess.check_output(["git", *args, "-z"]).split(b"\0")
    failed = False
    for raw in filter(None, paths):
        name = os.fsdecode(raw)
        path = Path(name)
        reason = problem(path, b"")
        if not reason:
            data = subprocess.check_output(["git", "cat-file", "blob", ":" + name])
            reason = problem(path, data)
        if reason:
            print(f"{name!r}: possible {reason}. Unstage it or use a synthetic example.",
                  file=sys.stderr)
            failed = True
    return int(failed)


if __name__ == "__main__":
    if "--staged" not in sys.argv:
        sample = b'{"primary_source":"a","sources":{},"entries":[]}'
        if not problem(Path("renamed.txt"), sample) or problem(Path("example.md"), b"Example\n" + sample):
            sys.exit("Privacy check must distinguish raw exports from documented examples")
    sys.exit(main())

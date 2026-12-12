#!/bin/sh
set -eu
file=$(mktemp)
trap 'rm -f "$file"' EXIT
printf '%s\n' 'fix(cli): preserve ordering' > "$file"
.githooks/commit-msg "$file"
for subject in 'unknown(cli): example' 'fix(unknown): example' 'fix(cli): ' 'feat(): example'; do
    printf '%s\n' "$subject" > "$file"
    if .githooks/commit-msg "$file" 2>/dev/null; then
        echo "Hook accepted invalid subject $subject" >&2
        exit 1
    fi
done

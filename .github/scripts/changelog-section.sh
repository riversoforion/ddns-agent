#!/usr/bin/env bash
# Prints the CHANGELOG.md body for a released version and fails if the section
# is missing, undated (e.g. "Unreleased"), or empty.
# Usage: changelog-section.sh 1.0.0 [CHANGELOG.md]
set -euo pipefail

version="${1:?usage: $0 <version> [changelog]}"
file="${2:-CHANGELOG.md}"
date_re='[0-9]{4}-[0-9]{2}-[0-9]{2}'

if ! grep -Eq "^## \[${version//./\\.}\] - ${date_re}\$" "$file"; then
  echo "error: $file needs a heading '## [$version] - YYYY-MM-DD' (not 'Unreleased')" >&2
  exit 1
fi

body=$(awk -v h="## [$version] - " '
  index($0, h) == 1 { on = 1; next }
  on && /^## / { exit }
  on && /^\[[^]]+\]: / { exit }
  on { print }
' "$file")

if [ -z "$(printf '%s' "$body" | tr -d '[:space:]')" ]; then
  echo "error: changelog section for $version is empty" >&2
  exit 1
fi
printf '%s\n' "$body"

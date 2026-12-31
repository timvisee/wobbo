#!/usr/bin/env bash
# Prints what CHANGELOG.md says about a version, for its release on GitHub.
set -euo pipefail
cd "$(dirname "$0")/.."
text=$(awk -v version="$1" '/^## /{found = $2 == version; next} found' CHANGELOG.md)
[[ -n ${text//[[:space:]]/} ]] || { echo "::error::CHANGELOG.md has nothing about $1" >&2; exit 1; }
# Links to files work from the repository, but not from the page of a release.
sed -E "s#\]\(docs/#](https://github.com/timvisee/wobbo/blob/v$1/docs/#g" <<< "$text"

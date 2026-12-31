#!/usr/bin/env bash
# Puts the files of a release into out/ and signs the update packages: assemble.sh <Build's run>
# Needs VERSION, GH_TOKEN and the updater's signing key.
set -euo pipefail
run=$1
here=.github/scripts
mkdir -p out
for part in windows mac; do gh run download "$run" --name "Perecix-Scripts-$part" --dir "raw/$part"; done
# GitHub changes the spaces of the names to dots
find raw -type f | while read -r f; do mv "$f" "out/$(basename "$f" | tr ' ' .)"; done
for f in out/*-setup.exe out/*.app.tar.gz; do app/node_modules/.bin/tauri signer sign --app-version "$VERSION" "$f" > /dev/null; done
node "$here/latest.mjs" out "$VERSION" "https://github.com/$GITHUB_REPOSITORY" .github/release-notes.md
ls -l out

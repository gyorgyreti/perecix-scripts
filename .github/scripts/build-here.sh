#!/usr/bin/env bash
# Makes the Mac's installer of the current commit on this Mac and runs the tests that need no clean machine. Perecix Deploy
# starts it with --no-hand and hands the installer over to the Build workflow, which tries and signs it on a clean Mac
# (.github/scripts/mac-trial.sh). No signing key is needed here. The installer is only made here, never started.
# Never run it on someone else's pull request: it runs what is in it.
#
# Everything it needs is in ~/.perecix-build (PERECIX_BUILD to change it): rustup, cargo and google_client.json; and Node,
# jq and Python 3.13.
set -euo pipefail
[ "$(uname)" = Darwin ] || { echo "Only on a Mac; on Windows it is build-here-windows.sh."; exit 1; }
[ "$*" = --no-hand ] || { echo "Only with --no-hand: handing over is the work of Perecix Deploy."; exit 2; }
[ "${PERECIX_PART:-mac}" = mac ] || exit 2
repo=$(git rev-parse --show-toplevel); cd "$repo"
name=perecix-scripts
T=${PERECIX_BUILD:-$HOME/.perecix-build}; W=$T/$name; mkdir -p "$W"
began=$SECONDS
say() { printf '%4d s  %s\n' $((SECONDS - began)) "$*"; }
[ -z "$(git status --porcelain)" ] || { echo "Commit first: the files have to come from a commit."; exit 1; }
for f in rustup cargo/bin/cargo google_client.json; do [ -e "$T/$f" ] || { echo "$T/$f is missing."; exit 1; }; done
export RUSTUP_HOME=$T/rustup CARGO_HOME=$T/cargo npm_config_cache=$T/npm CI=true PYTHONUTF8=1
for n in $(ls -d "$HOME"/.nvm/versions/node/v* 2> /dev/null | sort -V | tail -1); do PATH=$n/bin:$PATH; done  # the newest one
PATH=$T/cargo/bin:$PATH:/opt/homebrew/bin
# The scripts need Python 3.13: the tests run with one like theirs.
PERECIX_TEST_PYTHON=$(python3.13 -c 'import sys; print(sys.executable)') || { echo "Python 3.13 is missing."; exit 1; }
export PERECIX_TEST_PYTHON
GOOGLE_CLIENT_JSON=$(cat "$T/google_client.json"); export GOOGLE_CLIENT_JSON

commit=$(git rev-parse HEAD)
trap '[ "$(readlink "$T/running" 2> /dev/null)" != $$ ] || rm -f "$T/running"' EXIT
# One at a time on this computer, of all our apps.
told=
until ln -s $$ "$T/running" 2> /dev/null; do
  if ! kill -0 "$(readlink "$T/running")" 2> /dev/null; then rm -f "$T/running"; continue; fi
  [ -n "$told" ] || say "waiting for another build here"; told=yes; sleep 5
done

# What was compiled earlier stays in this copy.
C=$W/mac
[ -d "$C/.git" ] || git clone -q --no-checkout "$repo" "$C"
git -C "$C" fetch -q --force "$repo" "$commit"
git -C "$C" checkout -q --force --detach "$commit"
cd "$C"
[ "$(git rev-parse HEAD)" = "$commit" ] || exit 1
if ! cmp -s app/package-lock.json app/node_modules/.made-from; then (cd app && npm ci); cp app/package-lock.json app/node_modules/.made-from; fi
mkdir -p "$W/out"; find "$W/out" -type f -delete

say "the installer"
(cd app && npm run check -- --threshold error)
.github/scripts/mac-installer.sh
export PERECIX_TEST_UV=$C/app/src-tauri/parts/uv-universal-apple-darwin
say "the tests"
# Perecix Deploy shows the percentage from the PROGRESS lines: how many tests and checks are done.
progress() { echo "PROGRESS tests $(grep -cE '^(test .* [.][.][.] ok|ok: |.*: ok$)' "$W/tests.log")"; }
: > "$W/tests.log"
(last=; while sleep 2 && kill -0 $$ 2> /dev/null; do now=$(progress); [ "$now" = "$last" ] || echo "$now"; last=$now; done) & watch=$!
result=0
.github/scripts/tests-mac.sh > "$W/tests.log" 2>&1 || result=$?
{ kill $watch; wait $watch; } 2> /dev/null || true
[ $result = 0 ] || { tail -40 "$W/tests.log"; exit $result; }
progress
cp target/mac/*.dmg target/mac/*.app.tar.gz "$W/out/"
jq -n --arg commit "$commit" '{commit: $commit}' > "$W/out/ready.json"
say "made and tried: $(ls "$W/out" | tr '\n' ' ')"

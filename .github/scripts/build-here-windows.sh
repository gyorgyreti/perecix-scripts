#!/usr/bin/env bash
# Makes the Windows installer of the current commit on this PC and runs the tests that need no clean machine. Perecix Deploy
# starts it with --no-hand and hands the installer over to the Build workflow, which tries it on a clean Windows
# (app/test/windows-trial.ps1). No signing key is needed here. The installer is only made here, never started.
# Never run it on someone else's pull request: it runs what is in it.
#
#   & "$env:ProgramFiles\Git\bin\bash.exe" .github/scripts/build-here-windows.sh --no-hand     from PowerShell
#
# Everything it needs is in ~/.perecix-build (PERECIX_BUILD to change it): rustup, cargo, jq in bin, and google_client.json, the
# Google client of the sync; and Python 3.13.
set -euo pipefail
case $(uname) in MINGW* | MSYS* | CYGWIN*) ;; *) echo "Start it with Git's bash on Windows."; exit 1 ;; esac
[ "$*" = --no-hand ] || { echo "Only with --no-hand: handing over is the work of Perecix Deploy."; exit 2; }
[ "${PERECIX_PART:-windows}" = windows ] || exit 2
repo=$(git rev-parse --show-toplevel); cd "$repo"
name=perecix-scripts
T=$(cygpath -m "${PERECIX_BUILD:-$HOME/.perecix-build}"); W=$T/$name; mkdir -p "$W"
began=$SECONDS
say() { printf '%4d s  %s\n' $((SECONDS - began)) "$*"; }
[ -z "$(git status --porcelain)" ] || { echo "Commit first: the files have to come from a commit."; exit 1; }
for f in rustup cargo/bin/cargo.exe bin/jq.exe google_client.json; do [ -e "$T/$f" ] || { echo "$T/$f is missing, see the README."; exit 1; }; done
export RUSTUP_HOME=$T/rustup CARGO_HOME=$T/cargo npm_config_cache=$T/npm CI=true PYTHONUTF8=1
PATH=$(cygpath -u "$T")/bin:$(cygpath -u "$T")/cargo/bin:$PATH
# The scripts need Python 3.13: the tests run with one like theirs.
PERECIX_TEST_PYTHON=$(python -c 'import sys; assert sys.version_info[:2] == (3, 13), sys.version; print(sys.executable)' | tr -d '\r')
export PERECIX_TEST_PYTHON
# Gets into the app, never into the output.
GOOGLE_CLIENT_JSON=$(cat "$T/google_client.json"); export GOOGLE_CLIENT_JSON

commit=$(git rev-parse HEAD)
trap '[ "$(cat "$T/running/pid" 2> /dev/null)" != $$ ] || rm -rf "$T/running"' EXIT
# One at a time on this computer, of all our apps. (A folder, as Git's bash makes copies instead of links.)
told=
until mkdir "$T/running" 2> /dev/null; do
  other=$(cat "$T/running/pid" 2> /dev/null || true)
  if [ -n "$other" ] && ! kill -0 "$other" 2> /dev/null; then rm -rf "$T/running"; continue; fi
  [ -n "$told" ] || say "waiting for another build here"; told=yes; sleep 5
done
echo $$ > "$T/running/pid"

# What was compiled earlier stays in this copy.
C=$W/windows
[ -d "$C/.git" ] || git clone -q --no-checkout -c core.autocrlf=false -c core.longpaths=true "$repo" "$C"
git -C "$C" fetch -q --force "$repo" "$commit"
git -C "$C" checkout -q --force --detach "$commit"
cd "$C"
[ "$(git rev-parse HEAD)" = "$commit" ] || exit 1
if ! cmp -s app/package-lock.json app/node_modules/.made-from; then (cd app && npm ci); cp app/package-lock.json app/node_modules/.made-from; fi
mkdir -p "$W/out"; find "$W/out" target/release/bundle target/release/nsis -type f -delete 2> /dev/null || true
export CARGO_TARGET_DIR=$C/target

say "the installer"
(cd app && npm run check -- --threshold error && npx tauri build --bundles nsis --config src-tauri/installer.json --config '{"bundle":{"useLocalToolsDir":true}}')
export PERECIX_TEST_UV=$C/app/src-tauri/parts/uv.exe
say "the tests"
# Perecix Deploy shows the percentage from the PROGRESS lines: how many tests and checks are done.
progress() { echo "PROGRESS tests $(grep -cE '^(test .* [.][.][.] ok|ok: )' "$W/tests.log")"; }
: > "$W/tests.log"
(last=; while sleep 2 && kill -0 $$ 2> /dev/null; do now=$(progress); [ "$now" = "$last" ] || echo "$now"; last=$now; done) & watch=$!
result=0
.github/scripts/tests-windows.sh > "$W/tests.log" 2>&1 || result=$?
{ kill $watch; wait $watch; } 2> /dev/null || true
[ $result = 0 ] || { tail -40 "$W/tests.log"; exit $result; }
progress
cp target/release/bundle/nsis/*-setup.exe "$W/out/"
jq.exe -n --arg commit "$commit" '{commit: $commit}' > "$W/out/ready.json"
say "made and tried: $(ls "$W/out" | tr '\n' ' ')"

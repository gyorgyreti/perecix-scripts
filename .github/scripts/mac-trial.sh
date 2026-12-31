#!/usr/bin/env bash
# The Mac's app on a clean machine, as a user meets it: mac-trial.sh <the .app.tar.gz>. A script is approved and started with a
# real mouse, and works in the window of another program; then the app starts with the computer, and an update keeps everything.
# Only for a machine that is thrown away. How the pages work inside: app/test/drive.py.
set -eo pipefail
[ "${GITHUB_ACTIONS:-}" = true ] || { [ "${PERECIX_GUEST:-}" = 1 ] && [ -f /etc/perecix-disposable ]; } || { echo "Requires a disposable desktop"; exit 1; }
mkdir -p screenshots
fail() { screencapture -x screenshots/error.png || true; echo "::error title=Trial::$1"; exit 1; }
ok() { echo "::notice title=Trial::$1"; }
until_() { local n=$1; shift; for _ in $(seq $((n * 2))); do if "$@" > /dev/null 2>&1; then return 0; fi; sleep 0.5; done; return 1; }

APP="/Applications/Perecix Scripts.app"; EXE="$APP/Contents/MacOS/perecix-scripts"
DATA="$HOME/Library/Application Support/Perecix Scripts"; FILES="$HOME/Perecix Scripts"
OUT="$RUNNER_TEMP/perecix-trial.txt"; T="$RUNNER_TEMP/trial"
[ ! -e "$APP" ] && [ ! -e "$DATA" ] || fail "it is already on this computer"
swiftc -O -o "$T" app/test/mac-trial.swift
# What this starts has the same permission as this itself, so the app does not have to ask for it here.
"$T" trusted || fail "this machine does not let the trial use other programs (Accessibility)"

tar -xzf "$1" -C /Applications
codesign --verify --deep --strict "$APP" || fail "its signature is not good"
for f in perecix-scripts perecix-scripts-mcp uv; do lipo "$APP/Contents/MacOS/$f" -verify_arch arm64 x86_64 || fail "$f was not built for both processor types"; done
[ -f "$APP/Contents/Resources/uv-LICENSE.txt" ] || fail "the licence of uv is missing"

mkdir -p "$FILES"
cat > "$FILES/fill.py" <<'S'
# /// script
# requires-python = ">=3.13"
# dependencies = []
#
# [tool.perecix]
# name = "Fill in"
# description = "Trial"
# version = 1
# systems = ["macos"]
# uses = ["ui:Perecix trial window", "clipboard"]
# ///

from perecix import clipboard, result, step, ui

with step("Writing"):
    w = ui.window("Perecix trial window")
    # A Cmd key after an arrow, and one after Delete: these have marks of their own, which must not stay on.
    w.field("Name").type("to be deleted")
    w.press("Left")
    w.press("Cmd+A")
    w.press("Delete")
    if w.field("Name").text:
        raise ValueError("Cmd+A did not choose all of it")
    w.field("Name").type("Árvíztűrő 12")
    clipboard.set("pasted űrlap")
    w.field("Other").clear().paste()

with step("Saving"):
    w.button("Save").click()

result(window=w.title)
S

"$EXE" & pid=$!
until_ 60 test -S "$DATA/ai.sock" || fail "the app did not start"
"$EXE" & second=$!
sleep 8
! kill -0 $second 2> /dev/null || fail "a second one is running"
kill -0 $pid || fail "the app has quit"
[ "$(stat -f %Lp "$DATA")" = 700 ] && [ "$(stat -f %Lp "$DATA/ai.sock")" = 600 ] || fail "others can get into its folder"
until_ 150 "$SHELL" -c "ls '$DATA'/python/versions/*/bin/python3.13" || fail "it has not downloaded its Python"
screencapture -x screenshots/1-started.png || true
ok "it has started, only the user can open its folder, its own Python is there"

"$T" window "$OUT" & form=$!
sleep 2
press() { "$T" click $pid "$1" || fail "it is not in the window: $1"; }
press "For approval"
press "Fill in"
sleep 2
screencapture -x screenshots/2-review.png || true
[ ! -e "$OUT" ] || fail "it ran without being approved"
press "Approve"
press "=Start"   # the list beside it has "Start: <name>" for each script
# Only made-up texts are in this window and on the clipboard of this machine.
lost() { screencapture -x screenshots/lost.png || true; cat "$OUT.log" || true; "$T" why $form || true; fail "$1"; }
until_ 60 test -s "$OUT" || lost "the script has not done its work"
[ "$(cat "$OUT")" = "Árvíztűrő 12|pasted űrlap" ] || lost "the script has written: $(cat "$OUT")"
"$T" free || lost "a key has stayed held"
sleep 2
screencapture -x screenshots/3-done.png || true
kill $form
ok "a script writes, pastes and clicks in another window"

press "Settings"
press "Start with the computer"
agent() { grep -l perecix-scripts "$HOME"/Library/LaunchAgents/*.plist; }
until_ 10 agent || fail "it would not start with the computer"
ok "it starts with the computer"

# The updater of the app puts the new one in the place of the old one, and starts it.
approved=$(find "$DATA/approved" -type f | wc -l)
[ "$approved" -gt 0 ] || fail "nothing is approved"
kill $pid; until_ 10 "$SHELL" -c "! kill -0 $pid" || fail "it does not quit"
rm -rf "$APP"; tar -xzf "$1" -C /Applications
"$EXE" & pid=$!
sleep 5
kill -0 $pid || fail "it did not start after the update"
[ "$(find "$DATA/approved" -type f | wc -l)" = "$approved" ] || fail "the approved scripts are gone after the update"
agent > /dev/null || fail "it does not start with the computer after the update"
"$T" windows $pid
screencapture -x screenshots/4-updated.png || true
kill $pid
ok "the approvals were kept after an update"

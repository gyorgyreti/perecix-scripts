# Perecix Scripts

[Magyarul](README.hu.md)

Runs your routine jobs on your computer: it starts programs, clicks, types, calls web services, and hands over to you or to
your AI where a person or some thinking is needed. A script is one short Python file; you see its steps as a picture, and
nothing runs until you have approved its exact content. For Windows. Available in English and Hungarian.

- `crates/scripts-core`: the folder of the scripts, approval, inputs (JSON Schema), runs, statistics (Rust, with tests)
- `crates/scripts-desk`: what a script can do on the desktop: windows, fields, keys, the clipboard, the copy buttons of
  Perecix Safe, web requests
- `crates/scripts-mcp`: the small program the AIs start (MCP); it only passes the questions on to the running app. Its
  `src/guide.md` tells an AI, and you, how to write a script
- `python/perecix`: what a script imports: steps, turns, waiting, windows
- `app/src-tauri`: the app (Tauri 2): rights, tray icon, hotkeys, windows
- `app/src`: the interface (Svelte + TypeScript)
- [perecix-common](https://github.com/gyorgyreti/perecix-common): what the Perecix apps have in common (the tab at the edge of
  the screen, the parts of the main window and the settings, the logo, the colours) is in a repository of its own

## Safety first: it runs as administrator

A script may have to click in windows that belong to an administrator, such as Windows' own window for a password. Windows
allows that only to a program that is one itself, so **the app and every script in it run as administrator, and can do
anything on the computer that you can**. This is what stands between that and trouble:

- **Only what you have approved runs.** You see the code, what has changed since the last time, and what the script says it
  uses. The app keeps the approved content in a folder only administrators can write (`%ProgramData%\Perecix Scripts`), and
  runs that. If the file changes, the script stops being approved.
- **An AI can never approve.** It can suggest a script, start one if you have allowed that for that script, and take its
  own turn in it. A new AI program gets in only after you have let it.
- **Passwords stay in Perecix Safe.** The script presses the copy button of the Safe, and pastes. The password does not get
  into the script, the log or the AI, and it is cleared from the clipboard after it.
- **Ctrl+Alt+Esc stops everything,** together with what the scripts have started.
- What a script says it uses (`uses`) is checked by the functions of the `perecix` module. Python itself could do more, so
  read the code before you approve it. Do not approve a script you do not understand.

## Installing

The easiest way is the [Perecix app](https://github.com/gyorgyreti/perecix-app), from version 0.1.7. Or by hand:

1. Download `Perecix.Scripts_…_x64-setup.exe` from the **Releases** page
   (https://github.com/gyorgyreti/perecix-scripts/releases/latest) and start it. The app is not signed, so Windows
   (SmartScreen) warns the first time: **More info → Run anyway**.
2. It asks for administrator rights, because it is installed into `Program Files`, where other programs cannot change it.
3. At the first start it downloads its own Python (about 25 MB) with [uv](https://github.com/astral-sh/uv), which comes with
   the app. It does not touch the Python you may already have.

Windows asks for your permission each time you start it by hand. If you turn on **Start with the computer** in the settings,
it starts without asking.

## Using it

- **A new script:** the + button, or put a `.py` file into `Perecix Scripts` in your user folder. The file next to it named
  `<name>.schema.json` describes its inputs, and the app makes a form from it.
- **Trying it:** *Try step by step* stops before each step.
- **An AI:** Settings → AIs (MCP) copies a message: paste it to the AI, which then sets up the connection for itself. Where
  the `claude` or `codex` command is available in the terminal, a command to copy does it too. Other programs that know MCP work
  too: the command is `perecix-scripts-mcp.exe` in the app's folder.
- **The same scripts on all your computers:** Settings → Sync signs in with Google, and keeps the scripts in a hidden folder of your
  own Drive. You choose which ones go up. What arrives runs only after you approve it on that computer too; approvals, runs
  and statistics stay where they were made.
- **The tab** at the edge of the screen starts your favourites, and the small bar at the top tells when it is your turn.

## Development

Needs Rust, Node 22 and Python 3.13.

```
cargo test -p scripts-core -p scripts-desk -p scripts-mcp
cargo test -p perecix-scripts --features drive
python -m unittest discover -s python/tests
cd app && npm ci && npm run check
npm run installer        # the installer; downloads uv, checked by its hash
```

`PERECIX_TEST_PYTHON` names a Python 3.13 for the tests, `PERECIX_TEST_UV` a uv for the one about packages. The feature `drive` makes an app without administrator rights,
with its own empty folder, that can be operated from outside: `app/test/drive.py` tries every page with made-up scripts,
`app/test/sync.py` the sync with a made-up Google. A build signs in with the Google client in the environment variable
`GOOGLE_CLIENT_JSON` (a desktop client's JSON); without it the app works, but can't sync.

Releases go through Perecix Deploy. It runs `.github/scripts/build-here-windows.sh` on our own PC, then the Build workflow tries that
very installer on a clean Windows (`app/test/windows-trial.ps1`): installed as administrator, a script approved and started with a real
mouse, update, uninstall. The Release workflow signs it for the updater.

## Licence

MIT, see [LICENSE](LICENSE). The installer carries uv (MIT or Apache 2.0, Astral Software Inc.).

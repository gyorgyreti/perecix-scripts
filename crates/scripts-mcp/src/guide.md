# Writing a script for Perecix Scripts

A script is one Python file (Python 3.13). The user reads and approves its exact content before it can run, so keep it short
and plain. Write the names of the steps and the texts for the user in the user's language; everything else in English.

```python
# /// script
# requires-python = ">=3.13"
# dependencies = []
#
# [tool.perecix]
# name = "Weekly report"
# description = "Builds the report and puts it into the shared folder"
# version = 1
# systems = ["windows", "macos"]
# uses = ["run:git", "net:api.example.com", "ui:Report", "safe:Report server"]
#
# [[tool.perecix.programs]]
# name = "Git"
# version = ">=2.40"
# url = "https://git-scm.com/downloads"
# ///

from perecix import ai, inputs, result, run, step, you

with step("Getting the changes", timeout=120, retry=1):
    log = run("git log --oneline -20", cwd=inputs.folder)

summary = ai.turn("Summary", f"Summarise these changes in five sentences:\n{log}", returns={"text": "the summary"})

you.turn("Check it", f"Read the summary, and correct it if needed:\n{summary.text}")

result(summary=summary.text)
```

## The head

- `systems`: where it runs: `windows`, `macos`, or both. Name only what it really works on: the app does not start it on the other.
  In the script `sys.platform` tells them apart (`win32`, `darwin`).
- `uses`: everything the script touches. What is not listed is refused while it runs.
  `safe:<entry of Perecix Safe>`, `ui:<title of a window>`, `password-window` (Windows' own window for a password; a Mac does not let other programs use its own),
  `run:<program>`, `net:<host>`, `script:<id of another script>`, `clipboard`.
- `programs`: what has to be installed. Give the maker's own https address for the download.
- `dependencies`: Python packages, by name and version. Use the standard library if it is enough.
- `version`: a whole number, one more at every change.

## Steps

- `with step("Name", timeout=60, retry=2, returns={"id": "what it is"}, task="…") as s:` is a step. Put what it leaves behind
  into `s.result.id = …`. If it fails and the tries are over, the user, or an AI if the user has allowed that, can finish it
  and give the same `returns`; `task` tells them what to do if the name does not say enough.
- Everything that does something belongs in a step. A step that must not happen twice (sending, publishing) has no `retry`.
- `with together():` runs the steps in it beside each other, `with first():` until one of them is done, `with background():`
  beside the rest of the script, and `with later() as job:` until `job.wait()`.
- `ai.turn(name, task, returns={…})` gives the AI a task and waits. `you.turn(name, text, returns={…})` does the same with the
  user. Both give back an object with the named values.
- `result(name=value)` is what the script gives back. Never a password.

## What a step can do

- `run("program arguments", "one more argument", cwd=…, env=…, check=True)`: `.text`, `.lines()`, `.json()`, `.code`. There is no
  shell. Pass anything that comes from an input as an argument of its own, never inside the command.
- `keep("npm run dev", cwd=…)`: a program that goes on until the run is stopped. `launch("server", cwd=…, output="server.log")` starts
  one that goes on after the script too, and gives back its process id. Both need `run:<program>`, by the name of its file.
- `http("GET", url, json=…, headers=…, auth="<Safe entry>")`: `.status`, `.json`, `.text`. With `auth`, the password goes with the
  request, and the script never sees it. This is the best way to use a token. The entry can be a password, or one of the type Keys with a single key in it (from Safe 1.4.1).
- `w = ui.open("Title")` starts the program if needed; `ui.window("Title")` waits for a window; `ui.password_window()` waits for the one in which Windows asks for a password, also for that of a work or school account (a web page: its field may come later, so `w.password().wait(timeout=30)` first).
  Then `w.button("Save").click()`, `w.field("Name").type("…")`, `.paste()`, `.clear()`, `.wait()`, `.exists()`, `.text`,
  `w.password()`, `w.item("…").double_click()`, `w.press("Ctrl+S")` (on a Mac `"Cmd+S"`), `w.wait_closed()`, `w.wait_connected()` for a remote desktop (Windows only).
- `.type("…")` and `.paste()` read the field back, and it is an error if the text is not in it. `check=False` is for a field that
  turns it into something else. A password can't be read back: at most it is seen that the field is not empty.
- `safe.get("<entry>", "password")` (or `"username"`, `"code"`, or the name of the entry's own field) gives the value to the
  script. It needs Perecix Safe 1.3.0 connected by the user in this app under Settings › Safe, and the user allows it there for this script and entry; if
  the script changes, they are asked again. Use it only where `http(auth=…)` and `safe.copy` can't do it, never put the value into a
  command line, a file or an address, and don't change its form: the app takes it out of the log, the results and the errors only
  as it is, or in its usual writings (JSON, base64, in a web address).
- `safe.copy("<entry>", "password")` (or `"username"`, `"code"`) presses the copy button of Perecix Safe; then `.paste()`. A step
  that uses the Safe never goes to an AI.
- `script.run("<id>", input=…)`, `wait(seconds)`, `wait_file(path)`, `notify(text)`, `clipboard.set/get/clear`, `log(…)`.

## A window of the script's own

Where a form or a table says more than a text, the script can show a page of its own (from Perecix Scripts 0.6.0):

```python
from perecix import page, step

HTML = """
<h1>Shopping</h1>
<table><tbody></tbody></table>
<button class="btn primary">Done</button>
<script>
  for (const r of perecix.data.rows) {
    const input = Object.assign(document.createElement('input'), { className: 'input', value: r });
    document.querySelector('tbody').insertRow().insertCell().append(input);
  }
  document.querySelector('.btn').addEventListener('click', () => perecix.done([...document.querySelectorAll('input')].map((i) => i.value)));
</script>"""

with step("Looking it through"):
    rows = page.show(HTML, {"rows": ["Apple", "Pear"]}, width=640, height=420)   # None: the user has closed the window
```

- `page.show(html, data)` works inside a step, and waits for the user. `html` is what stands in the body: plain HTML, CSS and
  JavaScript, nothing that has to be built first. The page finds the data as `perecix.data`; `perecix.done(value)` gives the value back to the
  script, `perecix.close()` is the same as closing the window. None means that the user wants nothing to be done: respect it.
- After `done` the window stays there, covered, until the next `page.show` of the script changes what is in it, or the script is
  over. So check what has come back, show it again with what is wrong, and show what has been done at the end.
- The page has the colours and the light or dark look of the app. Use `btn`, `btn primary`, `btn small`, `btn danger`, `icon-btn`, `input` (also on a
  `select`), `box`, `pill`, `pill ok`, `pill warn`, `error`, `muted`, and the colours `var(--surface)`, `--surface-2`, `--border`, `--text`, `--muted`, `--accent`,
  `--accent-soft`, `--ok-bg`, `--ok-ink`, `--warn-bg`, `--warn-ink`, `--danger`.
- It is shut in: it can load nothing from the net, pictures only as `data:` addresses, and it reaches neither files nor the Safe.
  Only the `<script>`s of `html` run, so `onclick="…"` does not: use `addEventListener`. Never put data into `html`, give it in
  `data`, and write it into the page with `textContent` or `value`.
- Put `Perecix Scripts`, `>=0.6`, `https://perecix.hu/scripts/` among the `programs`: an older one then tells what is missing.

## Inputs

The schema is JSON Schema 2020-12, with `"type": "object"` at its top. The app draws a form from it, checks the inputs with it,
and you start the script by it. `title` is the label, `description` the help under it, `default` the first value. `oneOf` with a
`const` in each choice gives a choice with its own fields. `$ref` works only inside the file. Besides the usual formats (`date`,
`time`, `email`, `uri`) there are `"file"`, `"folder"`, `"multiline"`, and `"safe-entry"` for one of the entries in `uses`. A password
is never an input.

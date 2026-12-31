"""Pasting with the real keyboard and clipboard, by a script in the real app: into a window of Windows, into Windows' own window
for a password, and into a web page. Only for a machine that is thrown away: .github/workflows/notepad.yml

python app/test/paste.py target/debug/perecix-scripts.exe <python 3.13> [folder for the pictures]
"""
import json, os, pathlib, shutil, subprocess, sys, tempfile, time

from drive import App, script

assert os.environ.get("GITHUB_ACTIONS") == "true", "it uses the clipboard and the keyboard: only on a machine that is thrown away"
WORD = "Not-a-real-1 ű"

PAGE = """<!doctype html><meta charset=utf-8><title>Perecix page</title>
<label>Name <input id=n></label> <label>Password <input id=p type=password></label>
<label>Stubborn <input id=s onpaste="event.preventDefault()"></label>
<button onclick="document.title = 'Perecix page got ' + [n.value == 'Name 2', p.value == '""" + WORD + """', n.value.length, p.value.length]">Check</button>"""

WINDOW, PASSWORD, WEB = "ui:Perecix trial window", "password-window", "ui:Perecix page"


def one(name, body, *uses):
    return script(name, "Trial", "from perecix import clipboard, result, step, ui, wait\n\n" + body, uses=", ".join(json.dumps(u) for u in ("clipboard", *uses)))


SCRIPTS = {
    "fill": one("Fill in", f"""with step("Writing"):
    w = ui.window("Perecix trial window", timeout=60)
    w.field("Name").type("Name 1")
    clipboard.set({WORD!r})
    w.field("Other").clear().paste()
    w.button("Save").click()
""", WINDOW),
    "sign": one("Sign in", f"""with step("Signing in"):
    ui.window("Perecix trial window").button("Sign in").click()
    w = ui.password_window()
    w.field().type("made-up")
    clipboard.set({WORD!r})
    w.password().paste()
    w.press("Enter")
    w.wait_closed()
""", WINDOW, PASSWORD),
    "web": one("Web page", f"""with step("Signing in"):
    w = ui.window("Perecix page", timeout=60)
    w.password().wait(timeout=30)
    clipboard.set("Name 2")
    w.field("Name").paste()
    clipboard.set({WORD!r})
    w.password().paste()
    w.button("Check").click()
    wait(1)
result(title=ui.window("Perecix page").title)
""", WEB),
    "lost": one("Lost", f"""with step("Pasting"):
    clipboard.set({WORD!r})
    ui.window("Perecix page").field("Stubborn").paste()
""", WEB),
}


def main():
    here = pathlib.Path(__file__).resolve().parent
    started = []
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        folder = pathlib.Path(tmp)
        files = folder / "home" / "Perecix Scripts"
        files.mkdir(parents=True)
        for id_, source in SCRIPTS.items():
            (files / f"{id_}.py").write_text(source, encoding="utf-8")
        page = folder / "page.html"
        page.write_text(PAGE, encoding="utf-8")
        edge = shutil.which("msedge") or next(p for v in ("ProgramFiles(x86)", "ProgramFiles") if (p := pathlib.Path(os.environ[v], "Microsoft/Edge/Application/msedge.exe")).exists())
        app = App(folder)

        def run(id_):
            app.call("approve_script", id=id_, content=app.call("get_script", id=id_)["content"], lock="", proposal=None)
            n = app.call("start_script", id=id_, inputs={})
            r = app.until(f"the end of {id_}", lambda: (r := app.call("get_run", id=n)) and (r["ended"] or r["state"] in ("ai", "you")) and r, 120)
            told = [line.get("text") for line in r["log"]]
            error = " ".join([r["error"], *(s["error"] for s in r["steps"])]).strip()
            assert WORD not in json.dumps([r["log"], error], ensure_ascii=False), "what was pasted is in the log"
            return r["state"], told, error, r["result"]

        try:
            app.until("the page", lambda: app.js("!!document.querySelector('nav')"), 60)
            out = folder / "out"
            started.append(subprocess.Popen(["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", str(here / "window.ps1"), "-Out", str(out)]))
            state, told, error, given = run("fill")
            saved = folder / "out-saved.txt"
            assert state == "done" and "paste-unknown" not in told, (state, told, error, given)
            assert saved.read_text(encoding="utf-8") == f"Name 1|{WORD}", saved.read_text(encoding="utf-8")
            print("ok: into an ordinary field, and seen there", flush=True)

            state, told, error, given = run("sign")
            assert state == "done" and "paste-unknown" in told, (state, told, error, given)
            signed = folder / "out-signed.txt"
            app.until("what the window was given", signed.exists)
            time.sleep(.5)
            assert signed.read_text(encoding="utf-8") == f"made-up|{WORD}", signed.read_text(encoding="utf-8")
            print("ok: into Windows' own window for a password, which does not tell", flush=True)

            started.append(subprocess.Popen([str(edge), f"--user-data-dir={folder / 'edge'}", "--no-first-run", "--no-default-browser-check", f"--app={page.as_uri()}"]))
            state, told, error, given = run("web")
            assert state == "done" and "paste-unknown" in told, (state, told, error, given)
            assert "got true,true," in given["title"], given
            print("ok: into the field for a password of a web page, which does not tell", flush=True)

            state, told, error, given = run("lost")
            assert state != "done" and "did not get into the field" in error, (state, told, error, given)
            print("ok: what does not get there is an error", flush=True)
        finally:
            app.p.stdin.close()
            for p in started:
                p.kill()
            try:
                app.p.wait(10)
            except subprocess.TimeoutExpired:
                app.p.kill()


if __name__ == "__main__":
    sys.exit(main())

"""The real app tried from outside, with its own empty folder, beside the user's own running one: scripts are approved and
run, an AI takes its turns through the real MCP program, and pictures are made of the pages.

cargo build -p scripts-mcp -p perecix-scripts --features perecix-scripts/drive,tauri/custom-protocol
python app/test/drive.py target/debug/perecix-scripts <python 3.13> [folder for the pictures]
python app/test/drive.py target/debug/perecix-scripts --uv <uv>     its own Python, downloaded
(On Windows the programs end in .exe.)
"""
import base64, json, os, pathlib, socket, struct, subprocess, sys, tempfile, threading, time, urllib.request

EXE, PYTHON, SHOTS = [*sys.argv[1:], None, None][:3]
WINDOWS = sys.platform == "win32"
MCP = pathlib.Path(EXE).with_name("perecix-scripts-mcp" + (".exe" if WINDOWS else ""))
PIPE = rf"\\.\pipe\perecix-scripts-trial-{os.getpid()}" if WINDOWS else f"/tmp/perecix-scripts-trial-{os.getpid()}.sock"
HERE, ELSEWHERE = ("windows", "macos") if WINDOWS else ("macos", "windows")

NAME = "Trial AI"      # of the AI program

HEAD = '''# /// script
# requires-python = ">=3.13"
# dependencies = []
#
# [tool.perecix]
# name = "{name}"
# description = "{description}"
# version = {version}
# systems = [{systems}]
# uses = [{uses}]
{more}# ///

'''


def script(name, description, body, version=1, systems=f'"{HERE}"', uses="", more=""):
    return HEAD.format(name=name, description=description, version=version, systems=systems, uses=uses, more=more) + body


RELEASE = script("Teljes kiadás", "Összeállítás, ellenőrzés, végül az összefoglaló elküldése.", '''from perecix import ai, background, inputs, log, notify, result, step, together, wait, you

with together():
    with step("Összeállítás"):
        wait(0.3)
        log("Elkészült: " + inputs.version)
    with step("Ellenőrzés"):
        wait(1)

text = ai.turn("Összefoglaló megírása", "Írd le öt mondatban, mi változott.", returns={"text": "az összefoglaló"})

with step("Mentés", returns={"id": "a mentés száma"}) as s:
    raise RuntimeError("A kiszolgáló nem válaszolt (503)")

you.turn("Elküldés", "Nézd át, és küldd el:\\n" + text.text)

with background():
    with step("Értesítés a végéről"):
        notify("Elkészült a kiadás")
        wait(0.2)

result(version=inputs.version, saved=s.result.id)
''', version=3, uses='"net:api.example.com", "run:git"')

RELEASE_SCHEMA = {
    "type": "object", "required": ["version", "day", "project", "kind"],
    "properties": {
        "version": {"type": "string", "title": "Verzió", "pattern": "^\\d+\\.\\d+"},
        "day": {"type": "string", "format": "date", "title": "Kiadás napja"},
        "project": {"enum": ["Alma", "Körte", "Szilva", "Barack", "Meggy", "Cseresznye"], "title": "Projekt"},
        "hurry": {"enum": ["Normál", "Sürgős"], "title": "Fajta", "default": "Normál"},
        "parts": {"type": "array", "items": {"type": "string"}, "title": "Érintett részek", "default": ["Web", "Mobil"]},
        "notes": {"type": "string", "format": "file", "title": "Kiadási jegyzet"},
        "text": {"type": "string", "format": "multiline", "title": "Leírás"},
        "kind": {"title": "Hová", "oneOf": [{"$ref": "#/$defs/test"}, {"$ref": "#/$defs/live"}]},
        "tell": {"type": "object", "title": "Értesítés", "properties": {
            "to": {"type": "array", "items": {"type": "string", "format": "email"}, "title": "Címzettek"},
            "minutes": {"type": "integer", "title": "Meddig várjon (perc)", "minimum": 1, "maximum": 60, "default": 30},
            "end": {"type": "boolean", "title": "Szóljon, ha kész", "default": True}}},
    },
    "$defs": {
        "test": {"title": "Próbahely", "type": "object", "required": ["type"], "properties": {"type": {"const": "test"}}},
        "live": {"title": "Éles", "type": "object", "required": ["type", "issue"], "properties": {"type": {"const": "live"}, "issue": {"type": "string", "title": "Jegy"}, "restart": {"type": "boolean", "title": "Újraindítás kell"}}}},
}
CLEAN = script("Régi ágak törlése", "Megkeresi, ami már nem kell.", '''from perecix import result, step

with step("Keresés"):
    old = ["a", "b"]

result(found=len(old))
''')
CLEAN_NEW = script("Régi ágak törlése", "Megkeresi és törli, ami már nem kell.", '''from perecix import result, run, step

with step("Keresés"):
    old = run("git branch --merged main").lines()

with step("Törlés"):
    for name in old:
        run("git branch -d", name)

result(deleted=len(old))
''', version=2, uses='"run:git"')
SERVER = script("Fejlesztői szerver", "Addig megy, amíg le nem állítod.", '''from perecix import step, wait

with step("Szerver"):
    wait(600)
''')
UNZIP = script("Letöltések rendezése", "Kicsomagol, és mappákba rendez.", '''from perecix import step

with step("Rendezés"):
    pass
''', systems='"windows", "macos"', more='#\n# [[tool.perecix.programs]]\n# name = "Nincs Ilyen Program"\n# version = ">=24"\n# url = "https://example.com/letoltes"\n')
OTHER = script("Esti mentés", "Csak a másik gépen.", "from perecix import step\n", systems=f'"{ELSEWHERE}"')


class Pictures:
    """The pages through the browser's own debugging line; without a library for it."""

    def __init__(self, port):
        self.port, self.lines = port, {}

    def line(self, view):
        if view not in self.lines:
            pages = json.load(urllib.request.urlopen(f"http://127.0.0.1:{self.port}/json", timeout=5))
            url = next(p["webSocketDebuggerUrl"] for p in pages if p["type"] == "page" and f"#{view}" in p["url"])
            s = socket.create_connection(("127.0.0.1", self.port), 10)
            s.sendall(f"GET {url.split(str(self.port), 1)[1]} HTTP/1.1\r\nHost: 127.0.0.1:{self.port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {base64.b64encode(os.urandom(16)).decode()}\r\nSec-WebSocket-Version: 13\r\n\r\n".encode())
            f = s.makefile("rb")
            while f.readline().strip():
                pass
            self.lines[view] = s, f
        return self.lines[view]

    def ask(self, view, method, **params):
        s, f = self.line(view)
        data, mask = json.dumps({"id": 1, "method": method, "params": params}).encode(), os.urandom(4)
        size = bytes([0x80 | len(data)]) if len(data) < 126 else b"\xfe" + struct.pack(">H", len(data))
        s.sendall(b"\x81" + size + mask + bytes(b ^ mask[i % 4] for i, b in enumerate(data)))
        while True:
            out, last = b"", False
            while not last:
                a, b = f.read(2)
                last, n = bool(a & 0x80), b & 127
                n = struct.unpack(">H", f.read(2))[0] if n == 126 else struct.unpack(">Q", f.read(8))[0] if n == 127 else n
                out += f.read(n)
            m = json.loads(out)
            if m.get("id") == 1:
                return m.get("result", m)


class App:
    def __init__(self, folder, **more):
        with socket.socket() as s:
            s.bind(("127.0.0.1", 0))
            port = s.getsockname()[1]
        env = {**os.environ, "PERECIX_SCRIPTS_DATA": str(folder), **({"PERECIX_SCRIPTS_UV": SHOTS} if PYTHON == "--uv" else {"PERECIX_SCRIPTS_PYTHON": PYTHON}), "PERECIX_SCRIPTS_PIPE": PIPE, "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS": f"--remote-debugging-port={port}", **more}
        self.p = subprocess.Popen([EXE], env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf-8")
        self.pictures = Pictures(port)
        self.answers, self.lock = [], threading.Condition()
        threading.Thread(target=self.read, daemon=True).start()

    def read(self):
        for line in self.p.stdout:
            if line.startswith("DRIVE "):
                with self.lock:
                    self.answers.append(json.loads(line[6:]))
                    self.lock.notify()
            else:
                print("app:", line, end="")

    def ask(self, **what):
        self.p.stdin.write(json.dumps(what) + "\n")
        self.p.stdin.flush()
        with self.lock:
            assert self.lock.wait_for(lambda: self.answers, 15), f"no answer: {what}"
            return self.answers.pop(0)

    def js(self, code, window="main"):
        return self.ask(window=window, js=code)

    def call(self, command, **args):
        """A command of the app, as its page would send it."""
        key = f"r{time.monotonic_ns()}"
        self.js(f"window.{key} = null, window.__TAURI_INTERNALS__.invoke({json.dumps(command)}, {json.dumps(args)}).then(v => {key} = [v ?? null], e => {key} = [null, e]), 1")
        v = self.until(command, lambda: self.js(f"window.{key}"), 30)
        assert len(v) == 1, (command, v[1])
        return v[0]

    def go(self, route):
        self.call("open_main", route=route)

    def text(self, window="main"):
        return self.js("document.body.innerText", window)

    def sees(self, *words, window="main", seconds=15):
        self.until(f"the text {words}", lambda: all(w in (self.text(window) or "") for w in words), seconds)

    def click(self, text, window="main"):
        self.until(f"a button: {text}", lambda: self.js(f"(b => b && (b.click(), true))([...document.querySelectorAll('button, label')].find(b => !b.disabled && b.innerText.trim() == {json.dumps(text)}))", window))

    def write(self, label, value):
        code = "(l => { const i = document.getElementById(l.htmlFor) ?? l.querySelector('input'); i.value = VALUE; i.dispatchEvent(new Event(i.tagName == 'SELECT' ? 'change' : 'input', { bubbles: true })); return true })([...document.querySelectorAll('label')].find(l => l.innerText.startsWith(LABEL)))"
        assert self.js(code.replace("VALUE", json.dumps(value)).replace("LABEL", json.dumps(label))) is True, label

    def until(self, what, f, seconds=15):
        end = time.time() + seconds
        while time.time() < end:
            r = f()
            if r and not (isinstance(r, dict) and set(r) == {"error"}):
                return r
            time.sleep(.05)
        raise AssertionError(f"never happened: {what}; the page: {self.text()}; its errors: {self.js('window.wrong')}")

    def shot(self, name, window="main"):
        if SHOTS and PYTHON != "--uv":
            time.sleep(.4)
            if not WINDOWS:
                tiff = pathlib.Path(SHOTS, f"{name}.tiff")
                assert self.ask(window=window, shot=str(tiff)) is True, name
                subprocess.run(["sips", "-s", "format", "png", tiff, "--out", tiff.with_suffix(".png")], check=True, stdout=subprocess.DEVNULL)
                return tiff.unlink()
            r = self.pictures.ask(window, "Page.captureScreenshot", format="png")
            pathlib.Path(SHOTS, f"{name}.png").write_bytes(base64.b64decode(r["data"]))


class Ai:
    """An AI program: it starts ours, and speaks with it on its input and output."""

    def __init__(self):
        self.p = subprocess.Popen([str(MCP)], env={**os.environ, "PERECIX_SCRIPTS_PIPE": PIPE}, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf-8")
        self.n = 0
        self.ask("initialize", protocolVersion="2025-11-25", capabilities={}, clientInfo={"name": NAME, "version": "1"})

    def ask(self, method, **params):
        self.n += 1
        self.p.stdin.write(json.dumps({"jsonrpc": "2.0", "id": self.n, "method": method, "params": params}) + "\n")
        self.p.stdin.flush()
        r = json.loads(self.p.stdout.readline())
        assert r["id"] == self.n and "result" in r, r
        return r["result"]

    def tool(self, name, good=True, **args):
        r = self.ask("tools/call", name=name, arguments=args)
        text = r["content"][0]["text"]
        assert r["isError"] != good, text
        try:
            return json.loads(text)
        except ValueError:
            return text


def main():
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        folder = pathlib.Path(tmp)
        files = folder / "home" / "Perecix Scripts"
        files.mkdir(parents=True)
        for id_, source in {"release": RELEASE, "clean": CLEAN, "server": SERVER, "unzip": UNZIP, "evening": OTHER}.items():
            (files / f"{id_}.py").write_text(source, encoding="utf-8")
        (files / "release.schema.json").write_text(json.dumps(RELEASE_SCHEMA, ensure_ascii=False, indent=2), encoding="utf-8")
        (folder / "own").mkdir()
        now = int(time.time())
        with open(folder / "own" / "stats.jsonl", "w", encoding="utf-8") as f:
            for day in range(1, 14):
                for k, (id_, name, ms) in enumerate([("tests", "Tesztek futtatása", 400_000), ("deps", "Függőségek frissítése", 150_000), ("login", "Belépés", 40_000), ("clean", "Régi ágak törlése", 70_000), ("x", "Más", 30_000)]):
                    if (day * 7 + k * 3) % 5:
                        f.write(json.dumps({"script": id_, "name": name, "at": now - day * 86400 - k * 600, "work_ms": ms + day * 9000 * (k + 1), "wait_ms": 90_000 if id_ == "login" else 0}, ensure_ascii=False) + "\n")
        app = App(folder)

        def check(name):
            print("ok:", name, flush=True)

        try:
            app.until("the page", lambda: app.js("!!document.querySelector('nav')"))
            app.js("window.wrong = [], addEventListener('error', e => wrong.push(e.message + (e.error?.stack ?? ''))), addEventListener('unhandledrejection', e => wrong.push(String(e.reason?.stack ?? e.reason))), 1")
            app.call("set_settings", patch={"language": "hu", "theme": "light"})
            app.sees("Teljes kiadás", "Esti mentés", "Nincs jóváhagyva")
            check("the scripts of the folder are there, not approved")

            app.go("approval")
            app.sees("Új fájl a scriptek mappájában")
            app.shot("approval-list")
            for id_ in ["release", "clean", "server", "unzip", "evening"]:
                app.go(f"review/{id_}")
                app.sees("Mit használna", {"release": "Összeállítás", "clean": "Keresés", "server": "Szerver", "unzip": "Rendezés", "evening": f'systems = ["{ELSEWHERE}"]'}[id_])
                if id_ == "release":
                    app.shot("review")
                app.click("Jóváhagyom")
                app.sees("Jóváhagyva", "Lépések")
            check("the user approves them")

            app.go("script/unzip")
            app.sees("hiányzik", "Nincs Ilyen Program", "example.com", "Letöltési oldal")
            app.shot("missing")
            app.go("script/release")
            app.sees("Összefoglaló megírása", "egyszerre", "egyirányú", "Nem vár rá")
            app.shot("script")
            check("what is missing, and the picture of the steps")

            app.go("start/release")
            app.sees("Indítás: Teljes kiadás", "Értesítés")
            app.click("Indítás")
            app.sees("4 kötelező mező hiányzik: Verzió, Kiadás napja, Projekt, Hová")
            app.click("Éles")
            app.write("Verzió", "x")
            app.sees("Nem ilyen formájú", "3 kötelező mező hiányzik: Kiadás napja, Projekt, Jegy")
            app.shot("start")
            app.write("Verzió", "2.4.0")
            app.write("Kiadás napja", "2027-01-08")
            app.write("Projekt", 1)
            app.write("Jegy", "MINTA-12")
            app.js("document.querySelector('.foot p').innerText")
            app.until("nothing is wrong", lambda: app.js("document.querySelector('.foot p').innerText === ''"))
            check("the form checks what is written into it")

            prefs = {"ai_start": True, "ai_on_error": True, "favorite": True, "hotkey": "", "paths": {}, "last_inputs": None}
            app.call("set_prefs", id="release", prefs=prefs)
            app.click("Indítás")
            app.sees("Az AI következik.", "Összefoglaló megírása", "Átadás", seconds=30)
            app.sees("Még nincs csatlakoztatva AI", "AI csatlakoztatása")
            app.shot("run-ai")
            check("it runs, and waits for the AI")

            ai = Ai()
            assert [t["name"] for t in ai.ask("tools/list")["tools"]][0] == "list_scripts"
            said = ai.tool("list_scripts", good=False)
            assert "has not decided" in said, said
            app.sees("Trial AI szeretne kapcsolódni.")
            app.shot("ai-asks")
            app.click("Engedélyezem")
            app.until("it is let in", lambda: app.call("get_info")["settings"]["clients"][0]["allowed"])
            app.sees("Az AI magától nem veszi észre", "Üzenet az AI-nak")
            app.shot("run-ai-told")
            scripts = {s["script"]: s for s in ai.tool("list_scripts")}
            assert scripts["release"]["you_may_start_it"] and scripts["release"]["inputs"]["required"] and not scripts["clean"]["you_may_start_it"] and scripts["unzip"]["missing_programs"]
            assert "not allowed" in ai.tool("start_run", good=False, script="clean")
            check("an AI gets in only when the user lets it, and starts only what it may")

            run = ai.tool("list_runs")[0]["run"]
            turn = ai.tool("wait_for_run", run=run)["your_turn"][0]
            assert turn["returns"] == {"text": "az összefoglaló"}, turn
            assert "text" in ai.tool("continue_run", good=False, run=run, step=turn["step"], outcome="done")
            ai.tool("continue_run", run=run, step=turn["step"], outcome="done", result={"text": "Öt mondat."})
            turn = ai.tool("wait_for_run", run=run)["your_turn"][0]
            assert "503" in turn["error"], turn
            app.sees("Egy lépés hibával leállt, az AI átvette.", "503", "a mentés száma")
            app.shot("run-failed")
            app.call("set_settings", patch={"theme": "dark"})
            app.shot("run-dark")
            app.call("set_settings", patch={"theme": "light"})
            ai.tool("continue_run", run=run, step=turn["step"], outcome="done", result={"id": "77"})
            check("the AI does its turn, and finishes what has failed")

            app.sees("Te következel.", "Öt mondat.")
            app.until("the bar is there", lambda: app.ask(windows=True).get("bar", {}).get("visible"))
            app.sees("Rád vár: Elküldés", window="bar")
            app.shot("bar", "bar")
            app.go("you")
            app.sees("Teljes kiadás: Elküldés")
            app.shot("waiting")
            app.click("Kész, mehet tovább")
            r = app.until("it is over", lambda: (r := app.call("get_run", id=run))["ended"] and r)
            assert r["state"] == "done", (r["error"], r["log"][-6:])
            assert r["result"] == {"version": "2.4.0", "saved": "77"}, r["result"]
            app.sees("Elkészült a kiadás", window="bar")
            app.until("the bar has gone", lambda: not app.ask(windows=True)["bar"]["visible"])
            app.go(f"run/{run}")
            app.sees("Kész.", "Eredmény", "77", "Trial AI fejezte be")
            app.shot("run-done")
            check("the user does theirs, on the bar and in the window")

            assert "Line 1" in ai.tool("propose_script", good=False, script="bad", source="if", note="")
            ai.tool("propose_script", script="clean", source=CLEAN_NEW, note="Mostantól törli is őket.")
            app.go("approval")
            app.sees("Trial AI javasolta")
            app.go("proposal/" + app.call("list_proposals")[0]["id"])
            app.sees("új engedély", "Mostantól törli is őket.", "+")
            app.shot("proposal")
            assert not (files / "clean.py").read_text(encoding="utf-8").count("Törlés")
            app.click("Elutasítás")
            app.sees("Nincs jóváhagyásra váró script.")
            check("a proposal only waits, and can be rejected")

            app.go("script/server")
            app.click("Indítás")
            app.sees("Szerver", "Leállítás", "Fut")
            (files / "server.py").write_text(SERVER + "# more\n", encoding="utf-8")
            app.click("Leállítás")
            app.sees("Leállítva.")
            app.go("script/server")
            app.sees("Megváltozott", "Átnézem")
            assert app.js("[...document.querySelectorAll('button')].find(b => b.innerText.trim() == 'Indítás').disabled")
            check("it can be stopped, and does not start once its file has changed")

            app.go("edit/clean")
            app.sees("Amit az app kiolvas belőle", "1 lépés")
            app.shot("editor")
            app.js("(() => { const l = document.querySelector('.cm-activeLine'); document.querySelector('.cm-content').focus(); getSelection().selectAllChildren(l); return 1 })()")
            if WINDOWS:     # On a Mac the trial does not take the keyboard, and without that the editor shows no selection.
                app.until("the selection", lambda: app.js("document.querySelectorAll('.cm-selectionBackground').length"))
            line = app.js("getComputedStyle(document.querySelector('.cm-activeLine')).backgroundColor")
            assert "/ 0.0" in line, line
            app.shot("editor-selection")
            app.js(f"(b => (b.click(), 1))([...document.querySelectorAll('.check input')][{1 if WINDOWS else 0}])")
            app.sees(f'systems = ["{HERE}", "{ELSEWHERE}"]')
            app.click("Mentés")
            app.sees("Elmentve és jóváhagyva.")
            app.until("it is approved", lambda: app.call("get_script", id="clean")["standing"] == "approved")
            app.click("Vissza")
            app.sees("Szerkesztés", "Lépések")
            app.go("edit/release")
            app.click("Bemenetek")
            app.sees("Érvényes séma", "Az űrlap", "Próbahely")
            app.shot("schema")
            check("the editor")

            app.go("now")
            app.sees("Most nem fut semmi.")
            app.js("(b => (b.click(), 1))(document.querySelector('nav button, .nav button'))")
            app.js("(b => (b.click(), 1))(document.querySelector('[aria-label=\"Új script\"]'))")
            app.write("Neve", "Első próbám")
            app.click("Létrehozás")
            app.sees("elso-probam.py", "Első lépés")
            app.click("Próba lépésenként")
            app.sees("A következő:", "Első lépés")
            app.shot("stepwise")
            app.click("Mehet ez a lépés")
            app.sees("Itt tart", "Kész.")
            check("a new script, tried step by step")

            app.go("stats")
            app.sees("Futásidő naponta", "Többi script", "Tesztek futtatása")
            app.shot("stats")
            app.go("runs")
            app.sees("Teljes kiadás", "indító: te")
            app.shot("runs")
            for page in ["general", "ai", "security", "keys", "python", "about"]:
                app.go(f"settings/{page}")
                app.sees("Beállítások")
                app.shot(f"settings-{page}")
                if page == "ai":
                    app.sees("Üzenet az AI-nak", "Hozzáadás paranccsal")
            app.call("set_settings", patch={"theme": "dark", "language": "en"})
            app.go("script/release")
            app.sees("Steps", "at the same time")
            app.shot("script-dark-en")
            app.call("set_settings", patch={"theme": "light", "language": "hu"})
            check("statistics and settings")

            app.until("the tab", lambda: app.ask(windows=True).get("tab", {}).get("visible"))
            app.js("window.__TAURI_INTERNALS__.invoke('tab_toggle'), 1", "tab")
            app.until("the panel", lambda: app.ask(windows=True).get("tab-panel", {}).get("visible"))
            # The installed app has the key while it runs beside the trial.
            taken = "stop" in app.call("get_info")["hotkeys_taken"]
            app.sees("Teljes kiadás", "Mind leállítása" if taken else "Minden leállítása: " + ("Ctrl+Alt+Esc" if WINDOWS else "⌃⌥Esc"), window="tab-panel")
            app.shot("panel", "tab-panel")
            check("the tab and its panel")
            assert not app.js("wrong"), app.js("wrong")
        finally:
            app.p.stdin.close()
            try:
                app.p.wait(10)
            except subprocess.TimeoutExpired:
                app.p.kill()


def with_uv():
    """What the installed app does at its first start. (Packages: the test in scripts-core/src/python.rs.)"""
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        folder = pathlib.Path(tmp).resolve()
        app = App(folder)
        try:
            app.until("the page", lambda: app.js("!!document.querySelector('nav')"), 60)
            app.call("set_settings", patch={"language": "hu"})
            app.until("its own Python", lambda: app.call("get_info")["python"]["ready"], 80)
            assert list((folder / "python" / "versions").iterdir())
            print("ok: its own Python is downloaded", flush=True)
        finally:
            app.p.stdin.close()
            try:
                app.p.wait(10)
            except subprocess.TimeoutExpired:
                app.p.kill()


if __name__ == "__main__":
    with_uv() if PYTHON == "--uv" else main()

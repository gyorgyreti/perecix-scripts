"""Scripts that read from Perecix Safe: the real app with the real Safe, each with an empty folder and made-up passwords, beside the
user's own running ones. The Safe's own question window is answered here as the user would.

cargo build -p george-safe --features drive,tauri/custom-protocol                                  (in perecix-safe, from 1.4.0)
cargo build -p scripts-mcp -p perecix-scripts --features perecix-scripts/drive,tauri/custom-protocol
python app/test/safe.py target/debug/perecix-scripts <python 3.13> <george-safe> <folder of perecix-safe>
"""
import http.server, importlib.util, json, os, pathlib, sys, tempfile, threading, time

SAFE, SAFE_REPO = sys.argv[3:5]
del sys.argv[3:]
import drive  # noqa: E402

spec = importlib.util.spec_from_file_location("safe_drive", pathlib.Path(SAFE_REPO, "app", "test", "drive.py"))
vault = importlib.util.module_from_spec(spec)
spec.loader.exec_module(vault)
vault.EXE = str(pathlib.Path(SAFE).resolve())

SECRET, LATER = 'made-up "token" 1', "made-up second 2"
TOKEN = drive.script("Token", "Reads a token.", '''import os
from perecix import http, inputs, result, safe, step, wait, wait_file

URL = "http://127.0.0.1:PORT/"

with step("First"):
    a = http("GET", URL + "first", auth="Sample token")
    p = safe.get("Sample token")
    print("it is", p, [p])
wait_file(r"FILE", timeout=60)
with step("Second", returns={}):
    b = http("GET", URL + "second", auth="Sample token")
    q = safe.get("Sample token")
    print("now", q)
result(first=a.json, second=b.json, secret=q, same=p == q)
''', uses='"safe:Sample token", "net:127.0.0.1"')
OTHER = drive.script("Other", "Reads one it was not told about.", '''from perecix import result, safe, step

with step("Read"):
    result(x=safe.get("Sample token"))
''', uses='"safe:Sample token"')


class Web(http.server.BaseHTTPRequestHandler):
    seen = []

    def do_GET(self):
        self.seen.append((self.path, self.headers.get("Authorization", "").encode("latin-1").decode("utf-8")))
        out = json.dumps({"path": self.path, "echo": self.seen[-1][1]}, ensure_ascii=False).encode()
        self.send_response(200)
        self.send_header("Content-Length", str(len(out)))
        self.end_headers()
        self.wfile.write(out)

    def log_message(self, *_):
        pass


def main():
    web = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Web)
    threading.Thread(target=web.serve_forever, daemon=True).start()
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        tmp = pathlib.Path(tmp).resolve()
        go, files = tmp / "go", tmp / "scripts" / "home" / "Perecix Scripts"
        files.mkdir(parents=True), (tmp / "safe").mkdir()
        (files / "token.py").write_text(TOKEN.replace("PORT", str(web.server_port)).replace("FILE", str(go)), encoding="utf-8")
        (files / "other.py").write_text(OTHER, encoding="utf-8")
        (tmp / "safe" / "settings.json").write_text(json.dumps({"version": 5, "language": "en", "apps_enabled": False, "autolock_minutes": 0, "lock_on_screen_lock": False}))
        (tmp / "caller.txt").write_text("scripts")
        at = rf"\\.\pipe\perecix-safe-apps-trial-{os.getpid()}" if drive.WINDOWS else str(tmp / "apps.sock")
        os.environ |= {"PERECIX_SAFE_APPS": at, "PERECIX_SAFE_CALLER": str(tmp / "caller.txt"), "PERECIX_SAFE_CHANNEL": at + "-ai"}
        safe = vault.App(tmp / "safe")
        app = drive.App(tmp / "scripts")
        check = lambda name: print("ok:", name, flush=True)
        page = lambda code: safe.js("editor", code)
        shown = lambda text: safe.until(text, lambda: text in (page("document.body.innerText") or ""))
        press = lambda text: safe.until(f"the button {text}", lambda: page(f"(b => !!b && !b.disabled && (b.click(), true))([...document.querySelectorAll('button')].find(b => b.textContent.trim() === {json.dumps(text)}))"))
        start = lambda id_: app.call("start_script", id=id_, inputs={})
        run = lambda id_: app.call("get_run", id=id_)
        event = lambda r, what: any(l["level"] == "event" and l["text"] == what for l in r["log"])

        def waits(id_, what):
            return app.until(f"it waits: {what}", lambda: any((s["turn"] or {}).get("text") == what for s in run(id_)["steps"]))

        def over(id_):
            return app.until("it is over", lambda: (r := run(id_))["ended"] and r, 40)

        try:
            safe.until("a page", lambda: safe.ask(windows=True).get("tab") and safe.js("tab", "!!document.querySelector('.tab')"))
            app.until("the page", lambda: app.js("!!document.querySelector('nav')"))
            app.js("window.wrong = [], 1")
            app.call("set_settings", patch={"language": "hu"})
            app.go("settings/safe")
            app.sees("A Perecix Safe-ben még nincs széf")
            safe.call("create_vault", password=vault.PASSWORD)
            app.sees("Nincs összekötve", "Ezzel az Alkalmazások kapcsolót is bekapcsolod")
            app.click("Összekötés")
            app.sees("Válaszolj a Safe ablakában")
            shown("Connect this app: Perecix Scripts?"), press("Decline")
            app.sees("A Safe-ben elutasítottad")
            app.click("Összekötés")
            shown("Connect this app: Perecix Scripts?")
            app.click("Mégse")
            app.sees("A Safe megkérdez")
            safe.until("the question is gone", lambda: "Connect this app" not in page("document.body.innerText"), 20)
            safe.call("lock")
            app.click("Összekötés")
            shown("This is waiting for you to unlock the vault")
            safe.call("unlock", password=vault.PASSWORD)
            shown("Connect this app: Perecix Scripts?"), press("Connect")
            app.sees("Össze van kötve a Perecix Safe-fel", "Nem jár le", "A scriptek még semmit nem olvashatnak.")
            safe.call("lock")
            app.sees("A Perecix Safe zárva van")
            safe.call("unlock", password=vault.PASSWORD)
            app.sees("Össze van kötve a Perecix Safe-fel")
            safe.call("apps_revoke", key=safe.call("apps_list")["apps"][0]["key"])
            app.sees("Nincs összekötve")
            app.click("Összekötés")
            shown("Connect this app: Perecix Scripts?"), press("Connect")
            app.sees("Össze van kötve a Perecix Safe-fel")
            check("the app is connected from its own settings, which follow what happens in the Safe")
            entry = safe.call("save_entry", input={"entry": {**vault.ENTRY, "title": "Sample token", "password": SECRET}})
            for id_ in ("token", "other"):
                app.go(f"review/{id_}")
                app.sees("Mit használna", "Jelszó ebből a bejegyzésből")
                app.click("Jóváhagyom")
                app.sees("Jóváhagyva", "Lépések")

            one = start("token")
            waits(one, "safe-allow")
            shown("Token: may it read from the vault?"), press("Allow")
            app.until("the first step is done", lambda: event(run(one), "step-done"))
            assert Web.seen == [("/first", f"Bearer {SECRET}")], Web.seen
            check("the script waits until the user allows it in the Safe, then the token goes with the request")

            app.go("settings/safe")
            app.sees("Mit olvashatnak a scriptek?", "Token → Sample token", "jelszó · Lejár: ")
            safe.call("lock")
            go.write_text("")
            r = over(one)
            assert r["state"] == "done" and r["result"]["same"] is True and r["result"]["secret"] == "•••", r
            assert event(r, "safe-kept") and Web.seen[-1] == ("/second", f"Bearer {SECRET}"), r
            kept = "".join(p.read_text(encoding="utf-8") for p in (tmp / "scripts").rglob("*.json*")) + json.dumps(r, ensure_ascii=False)
            assert "made-up" not in kept, [l["text"] for l in r["log"]]
            check("locked meanwhile, it goes on with what it has read, and nothing of it gets into what is kept of the run")

            go.unlink()
            two = start("token")
            waits(two, "safe")
            shown("This is waiting for you to unlock the vault")
            n = len(Web.seen)
            time.sleep(2)
            assert len(Web.seen) == n, "what another run has read was used"
            safe.call("unlock", password=vault.PASSWORD)
            app.until("the first step is done", lambda: event(run(two), "step-done"))
            check("a new run waits until the Safe is unlocked")

            safe.call("save_entry", input={"entry": {**safe.call("get_entry_for_edit", id=entry), "password": LATER}})
            go.write_text("")
            r = over(two)
            assert r["state"] == "done" and r["result"]["same"] is False and not event(r, "safe-kept") and Web.seen[-1][1] == f"Bearer {LATER}", r
            check("a changed password is used from the next reading on")

            go.unlink()
            three = start("token")
            app.until("the first step is done", lambda: event(run(three), "step-done"))
            grants = safe.call("apps_list")
            safe.call("apps_revoke", key=grants["grants"][0]["app"], grant=grants["grants"][0]["id"])
            safe.call("lock")
            n = len(Web.seen)
            go.write_text("")
            waits(three, "safe")
            safe.call("unlock", password=vault.PASSWORD)
            waits(three, "safe-allow")
            shown("Token: may it read from the vault?"), press("Decline")
            app.until("it has failed", lambda: "declined in Perecix Safe" in json.dumps(run(three)["steps"]))
            assert len(Web.seen) == n
            app.call("stop_run", id=three)
            check("what was taken back is not used, not even from the memory")

            four = start("other")
            waits(four, "safe-allow")
            shown("Other: may it read from the vault?"), press("Decline")
            app.until("it has failed", lambda: "declined in Perecix Safe" in json.dumps(run(four)["steps"]))
            app.call("stop_run", id=four)
            check("another script is asked about apart")

            # Nothing is in the password field.
            whole = safe.call("get_entry_for_edit", id=entry)
            safe.call("save_entry", input={"entry": {**whole, "password": ""}})
            none = start("other")
            app.until("it has failed", lambda: 'the Password field of the entry \\"Sample token\\" is empty' in json.dumps(run(none)["steps"]))
            app.call("stop_run", id=none)
            safe.call("save_entry", input={"entry": whole})
            check("it says which field of which entry is empty")

            # The same script, with a key under the same name.
            safe.call("entry_action", id=entry, action="trash")
            safe.call("save_entry", input={"entry": {**vault.ENTRY, "title": "Sample token", "username": "", "password": "", "kind": "keys", "custom_fields": [{"name": "API", "value": SECRET, "hidden": True}]}})
            key = start("other")
            shown("API (key)"), press("Allow")
            r = over(key)
            assert r["state"] == "done" and r["result"] == {"x": "•••"}, r
            check("a token kept as a key is read by the same script")


            safe.call("set_settings", settings={**safe.call("get_settings"), "apps_enabled": False})
            time.sleep(1)
            five = start("other")
            app.until("it has failed", lambda: "1.3.0 or newer" in json.dumps(run(five)["steps"]))
            app.call("stop_run", id=five)
            app.go("settings/safe")
            app.sees("Nincs összekötve", "Ezzel az Alkalmazások kapcsolót is bekapcsolod")
            check("it says so if the Safe is too old or this is turned off in it")
            for a in (app, safe):
                a.p.stdin.close()
                a.p.wait(15)
        except BaseException:
            print("the Safe:", page("document.body.innerText"), "\nthe runs:", json.dumps(app.call("list_runs"), ensure_ascii=False)[:3000])
            raise
        finally:
            app.p.kill(), safe.p.kill()


if __name__ == "__main__":
    main()

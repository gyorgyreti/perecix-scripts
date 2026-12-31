"""The syncing of the real app with a made-up Google on this computer, which stands for signing in and for Drive. The real
Google is never asked, and the sign-in is kept in the folder of the trial. After each other two computers use the same account.

python app/test/sync.py target/debug/perecix-scripts.exe <python 3.13> [folder for the pictures]
"""
import base64, hashlib, json, pathlib, tempfile, threading, time, urllib.parse, urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

import sealed
from drive import App, script

SCOPE = "https://www.googleapis.com/auth/drive.appdata"
MAIL = "minta@example.com"


class Google:
    def __init__(self):
        self.files, self.n, self.challenge, self.scopes, self.access, self.refused, self.asked, self.code, self.gone = {}, 0, None, [f"openid email {SCOPE}"], 0, False, 0, "", []
        google = self

        class Answer(BaseHTTPRequestHandler):
            def log_message(self, *_):
                pass

            def say(self, code, body=None, **headers):
                data = body if isinstance(body, bytes) else json.dumps(body).encode()
                self.send_response(code)
                for k, v in headers.items():
                    self.send_header(k, v)
                self.send_header("Content-Length", str(len(data)))
                self.end_headers()
                self.wfile.write(data)

            def do(self):
                url = urllib.parse.urlsplit(self.path)
                q = dict(urllib.parse.parse_qsl(url.query))
                body = self.rfile.read(int(self.headers.get("Content-Length") or 0))
                if url.path == "/auth":
                    assert SCOPE in q["scope"] and q["code_challenge_method"] == "S256" and q["access_type"] == "offline"
                    google.challenge, google.redirect = q["code_challenge"], q["redirect_uri"]
                    return self.say(302, b"", Location=f"{q['redirect_uri']}/?{urllib.parse.urlencode({'state': q['state'], 'code': '4/made up'})}")
                if url.path == "/token":
                    f = dict(urllib.parse.parse_qsl(body.decode()))
                    if f["grant_type"] == "authorization_code":
                        assert base64.urlsafe_b64encode(hashlib.sha256(f["code_verifier"].encode()).digest()).rstrip(b"=").decode() == google.challenge
                        assert (f["code"], f["redirect_uri"]) == ("4/made up", google.redirect)
                    elif google.refused or f["refresh_token"] != "refresh":
                        return self.say(400, {"error": "invalid_grant"})
                    google.access += 1
                    who = base64.urlsafe_b64encode(json.dumps({"email": MAIL}).encode()).rstrip(b"=").decode()
                    scope = google.scopes.pop(0) if len(google.scopes) > 1 else google.scopes[0]
                    return self.say(200, {"access_token": f"a{google.access}", "expires_in": 3600, "refresh_token": "refresh", "scope": scope, "id_token": f"x.{who}.y"})
                google.asked += 1
                if self.headers["Authorization"] != f"Bearer a{google.access}":
                    return self.say(401, {})
                id_ = url.path.rpartition("/")[2]
                if url.path == "/files":
                    assert q["spaces"] == "appDataFolder" and "scripts.json" in q["q"]
                    return self.say(200, {"files": [{"id": i, "version": str(v)} for i, (v, _) in google.files.items()]})
                if self.command == "DELETE":
                    google.gone.append(id_)
                    del google.files[id_]
                    return self.say(204, b"")
                if id_ not in google.files and self.command != "POST":
                    return self.say(404, {})
                if self.command == "GET":
                    return self.say(200, google.files[id_][1])
                if self.command == "POST":
                    mark = b"--" + self.headers["Content-Type"].partition("boundary=")[2].encode()
                    meta, body = [p.partition(b"\r\n\r\n")[2].removesuffix(b"\r\n") for p in body.split(mark)[1:3]]
                    assert json.loads(meta)["parents"] == ["appDataFolder"]
                    id_ = f"file{google.n + 1}"
                google.put(id_, body)
                self.say(200, {"id": id_, "version": str(google.n)})

            do_GET = do_POST = do_PATCH = do_DELETE = do

        self.server = ThreadingHTTPServer(("127.0.0.1", 0), Answer)
        self.at = f"http://127.0.0.1:{self.server.server_port}"
        threading.Thread(target=self.server.serve_forever, daemon=True).start()

    def put(self, id_, body):
        self.n += 1
        self.files[id_] = self.n, body

    @property
    def raw(self):
        """What Drive sees."""
        return "".join(b.decode() for _, b in self.files.values())

    @property
    def text(self):
        """What the computers see with the code."""
        if len(self.files) != 1 or not self.raw.startswith('{"format":2'):
            return self.raw
        return sealed.open_(self.code, self.raw)

    @property
    def scripts(self):
        return json.loads(self.text)["scripts"] if self.files and self.code else {}

    def change(self, **scripts):
        """What another computer does."""
        (id_, (_, body)), = self.files.items()
        doc = json.loads(sealed.open_(self.code, body))
        for name, source in scripts.items():
            doc["scripts"][name] = {"updated": int(time.time() * 1000) + 5, "source": source, "schema": ""}
        self.put(id_, sealed.seal(self.code, json.dumps(doc)))


def check(name):
    print("ok:", name, flush=True)


def one(name, body="1"):
    return script(name, "Kitalált próbascript.", f"from perecix import result\n\nresult(n={body})\n")


def follow(app, folder):
    """The user's browser, which goes where the app sends it."""
    f = folder / "opened.txt"
    app.until("the browser", f.exists)
    url = f.read_text(encoding="utf-8")
    f.unlink()
    assert "?" not in url and "=" not in url, "the Explorer does not take it"
    return urllib.request.urlopen(url, timeout=10).read().decode()


def start(folder, google):
    app = App(folder, PERECIX_SCRIPTS_GOOGLE=google.at)
    app.until("the page", lambda: app.js("!!document.querySelector('nav')"))
    app.js("window.wrong = [], addEventListener('error', e => wrong.push(e.message)), addEventListener('unhandledrejection', e => wrong.push(String(e.reason?.stack ?? e.reason))), 1")
    app.call("set_settings", patch={"language": "hu", "theme": "light"})
    return app


def end(app):
    app.p.stdin.close()
    app.p.wait(15)


def type_code(app, code):
    app.js("(i => (i.value = " + json.dumps(code) + ", i.dispatchEvent(new Event('input', { bubbles: true })), 1))(document.querySelector('.code input'))")
    app.click("Tovább")


def approve(app, id_):
    app.call("approve_script", id=id_, content=app.call("get_script", id=id_)["content"], lock="", proposal=None)


def standing(app, id_):
    s = app.call("get_script", id=id_)
    return s and s["standing"]


def main():
    google = Google()
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as a, tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as b:
        first, second = pathlib.Path(a), pathlib.Path(b)
        files = first / "home" / "Perecix Scripts"
        files.mkdir(parents=True)
        for id_, source in {"mentes": one("Mentés"), "rendezes": one("Rendezés"), "titkos": one("Titkos dolog")}.items():
            (files / f"{id_}.py").write_text(source, encoding="utf-8")

        # 0.2.0 has left a readable one there.
        google.put("old", json.dumps({"format": 1, "scripts": {"regi": {"updated": 5, "source": one("Régi dolog"), "schema": ""}}}).encode())
        app = start(first, google)
        try:
            approve(app, "mentes")
            app.go("settings/sync")
            app.sees("Scriptek a Google Drive-on", "rejtett mappájába")
            app.shot("sync-out")
            google.scopes.insert(0, "openid email")
            app.click("Bejelentkezés Google-fiókkal")
            follow(app, first)
            assert "Bejelentkeztél" in follow(app, first), "asked again for the access to Drive"
            app.sees(MAIL, "Még semmi nem került fel", "Titkos dolog")
            time.sleep(2.5)
            assert not google.asked and list(google.files) == ["old"]
            app.shot("sync-choose")
            check("signing in, and nothing goes up before the user has chosen")

            app.js("(l => (l.querySelector('input').click(), 1))([...document.querySelectorAll('label')].find(l => l.innerText.startsWith('Titkos dolog')))")
            app.sees("Csak ezen a gépen")
            app.click("Szinkronizálás indítása")
            app.sees("Szinkronban, utoljára", "Kód a többi gépedhez")
            google.code = app.call("get_sync_code")
            assert set(google.scripts) == {"mentes", "rendezes", "regi"}
            assert "Titkos" not in google.text and "titkos" not in google.text
            assert google.gone == ["old"] and standing(app, "regi") == "new"
            assert not any(w in google.raw for w in ("mentes", "perecix", "source", "Rég", google.code)), google.raw
            assert app.js("!document.body.innerText.includes('" + google.code + "')")
            app.click("Megmutatás")
            app.sees(google.code)
            app.shot("sync-on")
            app.click("Elrejtés")
            check("only what may go goes up, encrypted, and the readable one of 0.2.0 is deleted")

            app.call("new_script", name="Friss ötlet", content={"source": one("Friss ötlet"), "schema": ""})
            app.go("script/friss-otlet")
            app.sees("Felmehet a Google Drive-ra")
            app.call("sync_now")
            time.sleep(2.5)
            assert "friss-otlet" not in google.scripts
            app.shot("sync-ask")
            app.go("settings/sync")
            app.sees("Még nem döntöttél róla")
            app.go("script/friss-otlet")
            app.click("Felmehet")
            app.until("it goes up", lambda: "friss-otlet" in google.scripts)
            app.until("the question is gone", lambda: app.js("!document.body.innerText.includes('Felmehet a Google')"))
            app.call("delete_script", id="friss-otlet")
            app.go("settings/sync")
            check("a new script goes up only after the user has said so")

            google.change(mentes=one("Mentés", "2"), masik=one("Másik gépről"))
            app.click("Szinkronizálás most")
            app.until("the new one", lambda: standing(app, "masik") == "new" and standing(app, "mentes") == "changed")
            assert "n=1" in app.call("get_script", id="mentes")["approved"]["source"]
            app.go("script/masik")
            app.sees("Másik gépről", "Nincs jóváhagyva")
            app.until("its button is off", lambda: app.js("[...document.querySelectorAll('button')].some(b => b.innerText.trim() == 'Indítás' && b.disabled)"))
            app.js("window.said = null, window.__TAURI_INTERNALS__.invoke('start_script', { id: 'masik', inputs: {} }).then(() => said = 'started', e => said = e.code), 1")
            assert app.until("a refusal", lambda: app.js("said")) == "not-approved"
            check("what arrives does not run until it is approved here")

            (files / "rendezes.py").write_text(one("Rendezés", "7"), encoding="utf-8")
            app.until("the change goes up", lambda: "n=7" in google.scripts["rendezes"].get("source", ""))
            google.access += 1
            app.call("set_local_only", id="rendezes", on=True)
            app.until("it leaves Drive", lambda: google.scripts["rendezes"].get("gone") == "withdrawn")
            assert "n=7" not in google.text and (files / "rendezes.py").exists()
            app.go("script/rendezes")
            app.sees("Csak ezen a gépen")
            app.go("edit/rendezes")
            app.sees("Google Drive-on is")
            app.call("delete_script", id="masik")
            app.until("the deletion", lambda: google.scripts["masik"].get("gone") == "deleted")
            check("changes, switching one off, deleting; also after the access has expired early")
            assert not app.js("wrong"), app.js("wrong")
        finally:
            end(app)

        app = start(second, google)
        try:
            app.go("settings/sync")
            app.click("Bejelentkezés Google-fiókkal")
            follow(app, second)
            app.sees("Még semmi nem került fel")
            app.click("Szinkronizálás indítása")
            app.sees("Írd be a kódot")
            assert not app.call("list_scripts") and not app.call("get_sync_code")
            app.shot("sync-code")
            type_code(app, google.code[:-1] + ("0" if google.code[-1] != "0" else "1"))
            app.sees("Ez a kód elírás")
            type_code(app, "3JNW-7M8R-ZGQ8-ZPX8-EKBD-M1HZ-FTCC")
            app.sees("Ez egy másik kód")
            before = google.raw
            type_code(app, google.code.lower().replace("-", " "))
            app.until("the scripts", lambda: standing(app, "mentes") == "new")
            app.sees("Szinkronban, utoljára")
            assert [s["id"] for s in app.call("list_scripts")] == ["mentes", "regi"] and google.raw == before
            check("another computer gets them with the code, not approved")

            google.refused, google.access = True, google.access + 1
            app.click("Szinkronizálás most")
            app.sees("lejárt vagy visszavonták", MAIL)
            google.refused = False
            app.click("Bejelentkezés Google-fiókkal")
            follow(app, second)
            app.sees("Szinkronban, utoljára")
            app.call("set_settings", patch={"theme": "dark", "language": "en"})
            app.sees("Which scripts may go up?")
            app.shot("sync-dark-en")
            app.click("Sign out")
            app.sees("Sign in with Google")
            assert standing(app, "mentes") == "new" and "Mentés" in google.text and not list((second / "own").glob("trial-*"))
            check("signing in again when it is refused, and signing out")

            app.click("Sign in with Google")
            follow(app, second)
            app.click("Start syncing")
            app.sees("None of your computers has the code?")
            app.click("Start again")
            app.sees("deleted for good")
            app.shot("sync-again-en")
            app.js("([...document.querySelectorAll('dialog button')].at(-1).click(), 1)")
            app.sees("In sync, last time")
            new = app.call("get_sync_code")
            assert new != google.code and len(google.files) == 1
            google.code = new
            assert {"mentes", "regi"} <= set(google.scripts)
            check("starting again when the code is lost")
            assert not app.js("wrong"), app.js("wrong")
        finally:
            end(app)


if __name__ == "__main__":
    main()

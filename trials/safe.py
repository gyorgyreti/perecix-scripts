"""The copy buttons of Perecix Safe pressed by our own code, in a trial Safe with a vault of its own. Its page only
writes down what it would copy, so the clipboard of whoever works on this computer is not touched.

    cargo build -p george-safe --features drive,tauri/custom-protocol      (in perecix-safe)
    cargo build -p scripts-desk --example safe
    python trials/safe.py <george-safe.exe> <safe.exe>
"""
import json
import pathlib
import subprocess
import sys
import tempfile
import time

SAFE, OURS = sys.argv[1:3]
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[2] / "perecix-safe" / "app" / "test"))
import drive  # noqa: E402

drive.EXE = SAFE


def ours(*args, **more):
    return subprocess.Popen([OURS, *args], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding="utf-8", **more)


def main():
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        language = sys.argv[3] if len(sys.argv) > 3 else "en"
        (pathlib.Path(tmp) / "settings.json").write_text(json.dumps({**drive.OLD, "language": language, "autolock_minutes": 0}))
        app = drive.App(tmp)
        try:
            app.until("a page", lambda: app.ask(windows=True).get("tab") and app.js("tab", "document.readyState") == "complete")
            app.call("create_vault", password=drive.PASSWORD)
            for title, user, password in (("Sample", "someone", "first"), ("Sample two", "another", "second"), ("Short", "two", "x"), ("Short two", "", "y"), ("Odd", "Password", "z"), ("Password", "third", "third one"), ("Twice", "a", "a"), ("Twice", "b", "b"), ("No user", "", "x")):
                app.call("save_entry", input={"entry": {**drive.ENTRY, "title": title, "username": user, "password": password}})
            app.call("open_editor")
            app.until("the window", lambda: app.visible("editor"))

            app.until("its page", lambda: app.js("editor", "!!window.__TAURI_INTERNALS__"))
            # Our own listener is the first, and the page never gets the press of a copy button.
            spy = """(window.copied = [], window.addEventListener('click', (e) => {
                const b = e.target.closest?.('button');
                if (!b || !/^(Copy|Másolás)$/.test(b.textContent.trim())) return;
                e.stopImmediatePropagation(); e.preventDefault();
                window.copied.push([document.querySelector('h1').textContent, b.closest('.f').querySelector('.l').textContent.trim()]);
            }, true), 'spying')"""
            assert app.js("editor", spy) == "spying"
            labels = {"username": ("Username", "Felhasználónév"), "password": ("Password", "Jelszó")}

            def check(entry, field, expected):
                app.js("editor", "(window.copied = [], 1)")
                out = ours(entry, field).communicate(timeout=60)[0].strip()
                assert expected in out, (entry, field, out, ours().communicate(timeout=30)[0])
                copied = app.js("editor", "window.copied")
                if expected == "pressed":
                    assert len(copied) == 1 and copied[0][0] == entry and copied[0][1] in labels[field], copied
                else:
                    assert not copied, copied
                print("ok:", entry, field, "->", out, flush=True)

            check("Sample", "password", "pressed")
            check("Sample", "username", "pressed")
            check("Sample two", "password", "pressed")
            check("Password", "password", "pressed")
            check("Password", "username", "pressed")
            check("Short", "password", "pressed")
            check("Short two", "password", "pressed")
            check("Odd", "password", "pressed")
            check("Odd", "username", "pressed")
            check("Twice", "password", "more than one")
            check("No user", "username", "has no username")
            check("Nothing", "password", "no such entry")
            app.call("lock")
            time.sleep(1)
            p = ours("Sample two", "username")
            time.sleep(4)
            assert p.poll() is None, p.communicate()
            app.call("unlock", password=drive.PASSWORD)
            out = p.communicate(timeout=60)[0]
            assert "waiting" in out and "pressed" in out, out
            print("ok: it waits while the Safe is locked")
        finally:
            app.p.stdin.close()
            try:
                app.p.wait(10)
            except subprocess.TimeoutExpired:
                app.p.kill()


main()

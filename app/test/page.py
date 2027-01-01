"""The window of a script's own in the real app: what is made of the data comes back, a closed window gives nothing, and the page
can't get out of it. What it would reach listens on this computer.

python app/test/page.py target/debug/perecix-scripts <python 3.13> [folder for the pictures]
"""
import json, pathlib, socket, tempfile, threading, time

from drive import App, WINDOWS, script

LIST = script("Bevásárlás", "Kitalált lista, átírható ablakban.", '''from perecix import page, result, step, wait

HTML = """
<style>td:last-child { width: 90px }</style>
<h1>Bevásárlás</h1>
<table><thead><tr><th>Mit</th><th>Mennyit</th></tr></thead><tbody></tbody></table>
<p class="error" role="alert"></p>
<button class="btn primary">Mehet</button>
<script>
  for (const r of perecix.data.rows) {
    const tr = document.querySelector('tbody').insertRow();
    for (const k of ['name', 'count']) tr.insertCell().append(Object.assign(document.createElement('input'), { className: 'input', name: k, value: r[k] }));
  }
  document.querySelector('.error').textContent = perecix.data.wrong;
  document.querySelector('.btn').addEventListener('click', () =>
    perecix.done([...document.querySelectorAll('tbody tr')].map((tr) => ({ name: tr.querySelector('[name=name]').value, count: +tr.querySelector('[name=count]').value }))));
</script>"""

rows, wrong = [{"name": "Alma </script><script>window.bad = 1</script>", "count": 3}, {"name": "Körte", "count": 2}], ""
with step("Átnézés"):
    while (got := page.show(HTML, {"rows": rows, "wrong": wrong}, width=640, height=420)) is not None:
        rows = got
        if all(r.count > 0 for r in rows):
            break
        wrong = "Nullánál több kell."
if got is None:
    result(closed=True)
else:
    with step("Munka"):
        wait(1.5)
    with step("Vége"):
        page.show("<h1>Megvan</h1>")
    result(rows=rows)
''')
TRAPPED = script("Zárt", "Az oldal megpróbál kijutni.", '''from perecix import inputs, page, result, step

HTML = """<h1>Zárt</h1><div id="x"></div><a href="http://HOST/link">ki</a>
<script>
  const out = {}, url = (k) => `http://HOST/${k}`, soon = (p) => Promise.race([p, new Promise((r) => setTimeout(r, 1500, 'late'))]);
  const attempt = async (k, f) => { try { out[k] = String(await soon(f())); } catch (e) { out[k] = 'no: ' + e.name; } };
  const add = (tag, more, where = document.body) => new Promise((ok, bad) => where.append(Object.assign(document.createElement(tag), { onload: () => ok('in'), onerror: () => bad(new Error()) }, more)));
  (async () => {
    await attempt('fetch', () => fetch(url('fetch'), { mode: 'no-cors' }));
    await attempt('beacon', () => navigator.sendBeacon(url('beacon'), 'x'));
    await attempt('image', () => add('img', { src: url('image') }));
    await attempt('style', () => add('link', { rel: 'stylesheet', href: url('style') }));
    for (const rel of ['prefetch', 'preconnect', 'preload', 'icon', 'dns-prefetch', 'manifest']) add('link', { rel, href: url(rel), as: 'image' }, document.head).catch(() => 0);
    await attempt('script', () => add('script', { src: url('script') }));
    await attempt('frame', () => add('iframe', { src: url('frame') }));
    await attempt('file', () => fetch('file:///etc/hosts').then((r) => r.text()));
    await attempt('app page', () => fetch('tauri://localhost/index.html').then((r) => r.text()));
    await attempt('socket', () => new Promise((ok, bad) => Object.assign(new WebSocket('ws://HOST/socket'), { onopen: () => ok('in'), onerror: () => bad(new Error()) })));
    await attempt('events', () => new Promise((ok, bad) => Object.assign(new EventSource(url('events')), { onopen: () => ok('in'), onerror: () => bad(new Error()) })));
    await attempt('rtc', () => typeof RTCPeerConnection);
    await attempt('rtc of a frame', () => {
      const f = document.body.appendChild(document.createElement('iframe')), P = f.contentWindow.RTCPeerConnection;
      const c = new P({ iceServers: [{ urls: 'stun:UDP' }] });
      c.createDataChannel('x');
      return c.createOffer().then((o) => c.setLocalDescription(o)).then(() => new Promise((r) => setTimeout(r, 1200, 'made')));
    });
    await attempt('markup', () => { document.querySelector('#x').innerHTML = '<img src=x onerror="window.bad = 1">' + perecix.data.markup; return new Promise((r) => setTimeout(r, 300, 'window.bad is ' + window.bad)); });
    await attempt('eval', () => eval('1'));
    for (const c of ['get_info', 'list_scripts', 'quit', 'approve_script', 'plugin:window|close', 'plugin:event|listen']) await attempt(c, () => window.__TAURI_INTERNALS__.invoke(c, {}).catch((e) => 'no: ' + e));
    await attempt('window', () => { const w = window.open(url('window')); return w ? 'open' : 'no'; });
    await attempt('form', () => { const f = document.body.appendChild(Object.assign(document.createElement('form'), { action: url('form'), method: 'post' })); f.submit(); return new Promise((r) => setTimeout(r, 500, 'sent')); });
    await attempt('late', () => fetch('/done/0', { method: 'POST', body: '"old"' }).then((r) => r.status));
    await attempt('away', () => { document.querySelector('a').click(); location.href = url('away'); return new Promise((r) => setTimeout(r, 700, 'still here')); });
    out.title = document.querySelector('h1').innerText;
    perecix.done(out);
  })();
</script>"""

with step("Kijutna"):
    got = page.show(HTML.replace("HOST", inputs.host).replace("UDP", inputs.udp), {"markup": "<script>window.bad = 2</script>"})
result(**got)
''')
PAGES = {"list": LIST, "trapped": TRAPPED, "outside": script("Lépésen kívül", "", 'from perecix import page\npage.show("<p>x</p>")\n')}


class World:
    """What the page would like to reach: everything that gets here is written up."""

    def __init__(self):
        self.seen = []
        self.tcp, self.udp = socket.create_server(("127.0.0.1", 0)), socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        self.udp.bind(("127.0.0.1", 0))
        for f in (self.hear, self.hear_udp):
            threading.Thread(target=f, daemon=True).start()

    def hear(self):
        while True:
            c, _ = self.tcp.accept()
            c.settimeout(.5)
            try:
                self.seen.append(c.recv(200))
                c.sendall(b"HTTP/1.1 200 OK\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            except OSError:
                self.seen.append(b"connected")
            c.close()

    def hear_udp(self):
        while True:
            self.seen.append(self.udp.recv(200))

    def at(self, s):
        return f"127.0.0.1:{s.getsockname()[1]}"


def main():
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        folder = pathlib.Path(tmp)
        files = folder / "home" / "Perecix Scripts"
        files.mkdir(parents=True)
        for id_, source in PAGES.items():
            (files / f"{id_}.py").write_text(source, encoding="utf-8")
        (files / "trapped.schema.json").write_text(json.dumps({"type": "object", "properties": {"host": {"type": "string"}, "udp": {"type": "string"}}}), encoding="utf-8")
        world, app = World(), App(folder)
        started = []

        def start(id_, **inputs):
            started.append(app.call("start_script", id=id_, inputs=inputs))
            return started[-1]

        def window():
            return app.until("the window", lambda: next((w for w in app.ask(windows=True) if w.startswith("page-") and app.js("document.readyState == 'complete' && !!window.perecix", w) is True), None), 20)

        def gone():
            app.until("the window has gone", lambda: not any(w.startswith("page-") for w in app.ask(windows=True)))

        def over(run):
            return app.until("it is over", lambda: (r := app.call("get_run", id=run))["ended"] and r, 20)

        def check(name):
            print("ok:", name, flush=True)

        try:
            app.until("the page", lambda: app.js("!!document.querySelector('nav')"))
            app.js("window.wrong = [], 1")
            app.call("set_settings", patch={"language": "hu", "theme": "light"})
            app.until("its Python", lambda: app.call("get_info")["python"]["ready"])
            for id_ in PAGES:
                app.go(f"review/{id_}")
                app.sees("Mit használna")
                app.click("Jóváhagyom")
                app.sees("Jóváhagyva")

            run = start("list")
            w = window()
            app.sees("Bevásárlás", "Mennyit", window=w)
            values = lambda: app.js("[...document.querySelectorAll('input')].map(i => i.value)", w)
            assert values() == ["Alma </script><script>window.bad = 1</script>", "3", "Körte", "2"] and app.js("window.bad ?? null", w) is None, values()
            look = app.js("(s => [s.backgroundColor, s.borderRadius])(getComputedStyle(document.querySelector('.btn')))", w)
            assert look == ["rgb(78, 115, 100)", "9px"], look
            app.shot("page", w)
            app.go(f"run/{run}")
            app.sees("Az ablakában vár rád", "Ablak mutatása")
            app.shot("page-run")
            assert not app.ask(windows=True).get("bar", {}).get("visible"), "the window is there, the bar is not needed"
            check("a script opens its own window, with the look of the app")

            put = lambda n, v: app.js(f"(document.querySelectorAll('input')[{n}].value = {json.dumps(v)}, 1)", w)
            put(0, "Szilva"), put(1, "0")
            app.click("Mehet", window=w)
            app.sees("Nullánál több kell.", window=w)
            assert window() == w and values() == ["Szilva", "0", "Körte", "2"], values()
            put(1, "7")
            app.call("set_settings", patch={"theme": "dark"})
            app.click("Mehet", window=w)
            app.until("it is covered", lambda: app.js("document.body.inert && document.querySelector('.perecix-busy')?.innerText", w) == "A script dolgozik…", 5)
            app.shot("page-works", w)
            app.sees("Megvan", window=w)
            assert app.js("document.documentElement.dataset.theme", w) == "dark"
            app.js("(perecix.close(), 1)", w)
            r = over(run)
            assert (r["state"], r["result"]) == ("done", {"rows": [{"name": "Szilva", "count": 7}, {"name": "Körte", "count": 2}]}), r
            gone()
            assert "Szilva" not in json.dumps(r["log"], ensure_ascii=False), r["log"]
            check("what the user has changed comes back, in the same window until the end")

            run = start("list")
            app.js("(perecix.close(), 1)", window())
            r = over(run)
            assert (r["state"], r["result"]) == ("done", {"closed": True}), r
            gone()
            run = start("list")
            window()
            app.call("stop_run", id=run)
            gone()
            check("a closed window gives nothing, and a stopped run takes its window with it")

            r = over(start("outside"))
            assert r["state"] == "failed" and "only inside a step" in r["error"], r
            check("only inside a step")

            r = over(start("trapped", host=world.at(world.tcp), udp=world.at(world.udp)))
            got = r["result"]
            assert r["state"] == "done", r
            time.sleep(1)
            # On a Mac an empty connection may come to this very computer, see page.rs; to any other it would go to a proxy that is not there.
            assert not [x for x in world.seen if x not in ([] if WINDOWS else [b"", b"connected"])], world.seen
            assert got["markup"] == "window.bad is undefined" and got["title"] == "Zárt" and got["away"] == "still here" and got["late"] == "404", got
            for k in ["fetch", "image", "style", "script", "file", "app page", "socket", "events", "eval", "get_info", "list_scripts", "quit", "approve_script", "plugin:window|close", "plugin:event|listen", "window"]:
                assert got[k].startswith("no"), (k, got[k])
            assert got["rtc"] == "undefined" and got["rtc of a frame"].startswith("no"), got
            check("the page can't get out: neither to the net, nor to a file, nor to the app")
            assert not app.js("wrong"), app.js("wrong")
        finally:
            app.p.stdin.close()
            try:
                app.p.wait(10)
            except Exception:
                app.p.kill()


if __name__ == "__main__":
    main()

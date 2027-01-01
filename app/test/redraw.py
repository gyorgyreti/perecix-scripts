"""A window that never stops changing: little windows of its own come and go all the time, so at many moments it can't be read.
A script in the real app still finds its button every time, and every press counts once. Uses neither the keyboard, the mouse
nor the clipboard, so it can run on a desktop that is not shown.

cargo build -p scripts-mcp -p perecix-scripts --features perecix-scripts/drive,tauri/custom-protocol
python app/test/redraw.py target/debug/perecix-scripts.exe <python 3.13> [folder for the pictures]
"""
import pathlib, subprocess, tempfile

from drive import App, script

ROUNDS = 60
WINDOW = """
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$form = New-Object Windows.Forms.Form -Property @{ Text = "Perecix redrawn window"; ClientSize = "420,150" }
$add = New-Object Windows.Forms.Button -Property @{ Text = "Add"; Left = 12; Top = 12; Width = 120 }
$count = New-Object Windows.Forms.TextBox -Property @{ AccessibleName = "Count"; Text = "0"; ReadOnly = $true; Left = 12; Top = 60 }
$add.Add_Click({ $count.Text = [string]([int]$count.Text + 1) })
$form.Controls.AddRange(@($add, $count))
$script:small = @()
$timer = New-Object Windows.Forms.Timer -Property @{ Interval = 15 }
$timer.Add_Tick({
  if ($script:small.Count) { $script:small | ForEach-Object { $_.Close() }; $script:small = @() }
  else { $script:small = 1..4 | ForEach-Object { $f = New-Object Windows.Forms.Form -Property @{ Text = "small $_"; Width = 90; Height = 60 }; $f.Show($form); $f } }
})
$timer.Start()
[void]$form.ShowDialog()
"""
SCRIPT = script("Redrawn", "A window that keeps changing.", f'''from perecix import result, step, ui

with step("Open", timeout=30):
    w = ui.window("Perecix redrawn window")

with step("Press", timeout=150):
    seen = 0
    for i in range({ROUNDS}):
        w.button("Add").click()
        seen += w.button("Add").exists()
        w.item("Add").wait()
    missing = w.button("Nothing like this").exists()

result(count=w.field("Count").text, seen=seen, missing=missing)
''', uses='"ui:Perecix redrawn window"')
NOTHING = script("Nothing", "A button that is not there.", '''from perecix import step, ui

with step("Press", timeout=60):
    ui.window("Perecix redrawn window").button("Nothing like this").click()
''', uses='"ui:Perecix redrawn window"')
CLOSED = script("Closed", "A window that is not there any more.", '''from perecix import result, step, ui

with step("Open", timeout=30):
    w = ui.window("Perecix redrawn window")
with step("Gone", timeout=60):
    w.wait_closed(timeout=40)
    there = w.button("Add").exists()

result(there=there)
''', uses='"ui:Perecix redrawn window"')


def main():
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        folder = pathlib.Path(tmp)
        files = folder / "home" / "Perecix Scripts"
        files.mkdir(parents=True)
        (files / "redrawn.py").write_text(SCRIPT, encoding="utf-8")
        (files / "nothing.py").write_text(NOTHING, encoding="utf-8")
        (files / "closed.py").write_text(CLOSED, encoding="utf-8")
        window = subprocess.Popen(["powershell", "-NoProfile", "-Command", WINDOW])
        app = App(folder)

        def start(id_):
            app.call("approve_script", id=id_, content=app.call("get_script", id=id_)["content"], lock="", proposal=None)
            return app.call("start_script", id=id_, inputs={})

        def over(n):
            r = app.until("the end", lambda: (r := app.call("get_run", id=n)) and (r["ended"] or r["state"] in ("ai", "you")) and r, 200)
            assert r["state"] == "done", (r["state"], r["error"], [s["error"] for s in r["steps"]])
            return r["result"]

        try:
            app.until("the page", lambda: app.js("!!document.querySelector('nav')"), 60)
            r = over(start("redrawn"))
            assert r == {"count": str(ROUNDS), "seen": ROUNDS, "missing": False}, r
            print("ok: it is read every time, and every press counts once", flush=True)
            n = start("nothing")
            app.until("it has stopped", lambda: app.call("get_run", id=n)["state"] == "you")
            app.go(f"run/{n}")
            app.sees("Az ablakban nincs ilyen gomb: Nothing like this. Nézd meg, mi van a képernyőn")
            assert "there is no such" not in app.text()
            app.shot("error")
            app.call("stop_run", id=n)
            print("ok: an error is told in the language of the app, with what to do", flush=True)
            n = start("closed")
            app.until("it waits", lambda: len(app.call("get_run", id=n)["steps"]) == 2)
            window.kill()
            assert over(n) == {"there": False}
            print("ok: nothing is in a window that has been closed", flush=True)
        finally:
            window.kill()
            app.p.stdin.close()


main()

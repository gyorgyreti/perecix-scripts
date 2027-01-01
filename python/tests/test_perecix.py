"""`python -m unittest discover python/tests`: runs little scripts with a made-up app at the other end of the line."""

import json
import os
import subprocess
import sys
import tempfile
import textwrap
import threading
import time
import unittest
from pathlib import Path

START = os.path.join(os.path.dirname(__file__), "..", "start.py")


def describe(source):
    r = subprocess.run([sys.executable, "-I", START, "describe"], input=textwrap.dedent(source).encode(), capture_output=True, check=True)
    return json.loads(r.stdout)


class App:
    """`answer(message)` gives the value for what the script asks; an Exception is an error."""

    def __init__(self, answer=lambda m: None):
        self.answer, self.seen, self.lock = answer, [], threading.Lock()

    def run(self, source, inputs=None, uses=()):
        p = subprocess.Popen([sys.executable, "-I", "-u", START, "run"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        self.send(p, {"name": "script.py", "source": textwrap.dedent(source), "inputs": inputs or {}, "uses": list(uses)})
        guard = threading.Timer(30, p.kill)
        guard.start()
        for line in p.stdout:
            m = json.loads(line)
            self.seen.append(m)
            if "id" in m:
                threading.Thread(target=self.reply, args=(p, m)).start()
            if m["t"] == "over":
                break
        p.stdin.close()
        p.wait()
        guard.cancel()
        self.stderr = p.stderr.read().decode()
        p.stdout.close(), p.stderr.close()
        return self

    def reply(self, p, m):
        v = self.answer(m)
        if v is None and m["t"] == "fail":
            v = {"do": "fail"}
        self.send(p, {"id": m["id"], "error": str(v), "code": getattr(v, "code", "")} if isinstance(v, Exception) else {"id": m["id"], "value": v})

    def send(self, p, m):
        try:
            with self.lock:
                p.stdin.write((json.dumps(m) + "\n").encode())
                p.stdin.flush()
        except (OSError, ValueError):
            pass

    def of(self, kind):
        return [m for m in self.seen if m["t"] == kind]

    @property
    def result(self):
        return {k: v for m in self.of("result") for k, v in m["values"].items()}

    @property
    def error(self):
        return self.of("over")[-1]["error"]


HEAD = "from perecix import *\n"


class Flow(unittest.TestCase):
    def test_the_steps_are_read_without_running_it(self):
        steps = describe("""
            from perecix import step, together, background, ai, you, safe, script
            raise SystemExit("this must not run")
            def login():
                safe.copy("Remote desktop")
            with together():
                with step("Release"):
                    r = script.run("jira-release", version="1")
                with step("Login", timeout=20, retry=1):
                    login()
            ai.turn("Finishing", "do it")
            if x:
                with step("Only sometimes"):
                    pass
            else:
                you.turn("Yours")
            for name in names:
                with step(f"One: {name}"):
                    pass
            with background():
                with step("Telling"):
                    pass
        """)["steps"]
        self.assertEqual([s["kind"] for s in steps], ["together", "ai", "if", "loop", "background"])
        a, b = steps[0]["children"]
        self.assertEqual((a["name"], a["secret"], a["scripts"]), ("Release", False, ["jira-release"]))
        self.assertEqual((b["name"], b["secret"], b["timeout"], b["retry"]), ("Login", True, 20, 1))
        self.assertEqual((steps[2]["children"][0]["name"], steps[2]["otherwise"][0]["name"]), ("Only sometimes", "Yours"))
        self.assertEqual(steps[3]["children"][0]["name"], "One: …")

    def test_steps_in_functions_are_where_they_are_called(self):
        steps = describe("""
            from perecix import step
            def build(what):
                with step("Building"):
                    pass
                build(what)
            with step("First"):
                pass
            build(1)
        """)["steps"]
        self.assertEqual([s["name"] for s in steps], ["First", "Building"])

    def test_a_mistake_is_told_with_its_line(self):
        r = describe("a = 1\nb = = 2\n")
        self.assertEqual(r["line"], 2)
        self.assertIn("syntax", r["error"])


class Run(unittest.TestCase):
    def test_steps_inputs_result_and_log(self):
        app = App().run(HEAD + """
with step("One", timeout=5) as s:
    print("árvíztűrő", inputs.version)
    s.result = {"n": 3}
result(n=s.result["n"], first=inputs["list"][0].a)
""", {"version": "2.4", "list": [{"a": 1}]})
        self.assertEqual((app.error, app.result), (None, {"n": 3, "first": 1}), app.stderr)
        self.assertEqual([m["t"] for m in app.seen], ["begin", "log", "end", "result", "over"])
        self.assertEqual((app.seen[1]["text"], app.seen[1]["step"]), ("árvíztűrő 2.4", app.seen[0]["step"]))
        self.assertEqual(app.seen[2]["result"], {"n": 3})

    def test_the_numbers_are_those_of_the_picture(self):
        source = HEAD + "with together():\n    with step('A'):\n        pass\n    with step('B'):\n        pass\nyou.turn('C')\n"
        drawn = describe(source)["steps"]
        app = App().run(source)
        self.assertIsNone(app.error)
        self.assertEqual({m["name"]: m["node"] for m in app.seen if "node" in m}, {"A": drawn[0]["children"][0]["id"], "B": drawn[0]["children"][1]["id"], "C": drawn[1]["id"]})

    def test_a_window_of_its_own(self):
        answers = [{"data": [{"n": 2}]}, {"data": None}, None]
        app = App(lambda m: answers.pop(0) if m["t"] == "act" else None).run(HEAD + """
with step("Look"):
    a = page.show("<p>", {"rows": [1]}, width=500)
    b, c = page.show("<b>"), page.show("<i>")
result(a=a[0].n, b=b, c=c)
""")
        self.assertEqual((app.error, app.result), (None, {"a": 2, "b": None, "c": None}), app.stderr)
        self.assertEqual({k: v for k, v in app.of("act")[0].items() if k not in ("id", "step")}, {"t": "act", "what": "page.show", "html": "<p>", "data": {"rows": [1]}, "width": 500, "height": 740})

    def test_it_tries_again_by_itself(self):
        app = App().run(HEAD + "n = 0\nwith step('Shaky', retry=1):\n    n += 1\n    if n < 2: raise ValueError('not yet')\nresult(n=n)\n")
        self.assertEqual((app.error, app.result), (None, {"n": 2}))
        self.assertEqual([m["t"] for m in app.seen], ["begin", "retry", "begin", "end", "result", "over"])

    def test_somebody_else_finishes_the_failed_step(self):
        app = App(lambda m: {"do": "result", "result": {"name": "v1"}} if m["t"] == "fail" else None)
        app.run(HEAD + "with step('Release', returns={'name': 'its name'}, task='make it') as s:\n    raise ScriptError('503')\nresult(name=s.result.name)\n")
        self.assertEqual((app.error, app.result), (None, {"name": "v1"}))
        f = app.of("fail")[0]
        self.assertEqual((f["error"], f["returns"], f["task"]), ("503", {"name": "its name"}, "make it"))

    def test_the_user_lets_it_try_again_then_it_fails_for_good(self):
        answers = iter([{"do": "retry"}, {"do": "fail"}])
        app = App(lambda m: next(answers) if m["t"] == "fail" else None).run(HEAD + "with step('Bad'):\n    1 / 0\nprint('never')\n")
        self.assertEqual(app.error, "ZeroDivisionError: division by zero")
        self.assertEqual((len(app.of("begin")), len(app.of("log"))), (2, 0))

    def test_time_limit(self):
        start = time.monotonic()
        app = App().run(HEAD + "with step('Slow', timeout=0.3):\n    while True: pass\n")
        self.assertIn("0.3 seconds", app.error)
        self.assertLess(time.monotonic() - start, 5)

    def test_together_shares_the_names_and_runs_beside_each_other(self):
        app = App().run(HEAD + """
import time
t = time.monotonic()
with together():
    with step("A"):
        wait(0.6); a = 1
    with step("B"):
        wait(0.6); b = 2
result(sum=a + b, quick=time.monotonic() - t < 1.1)
def inside():
    with together():
        with step("C"): c = 3
        with step("D"): d = 4
    return c + d
result(inner=inside())
""")
        self.assertEqual((app.error, app.result), (None, {"sum": 3, "quick": True, "inner": 7}), app.stderr)

    def test_groups_in_each_other(self):
        app = App().run(HEAD + "with together():\n    with together():\n        with step('A'): a = 1\n        with step('B'): b = 2\n    with step('C'): c = 3\nresult(s=a+b+c)\n")
        self.assertEqual((app.error, app.result), (None, {"s": 6}))

    def test_first_stops_the_others(self):
        app = App().run(HEAD + "with first():\n    with step('Quick'):\n        who = 'quick'\n    with step('Slow'):\n        wait(20); who = 'slow'\nresult(who=who)\n")
        self.assertEqual((app.error, app.result), (None, {"who": "quick"}))
        self.assertEqual(len(app.of("skip")), 1)

    def test_later_and_background(self):
        app = App().run(HEAD + "with later() as job:\n    with step('L'):\n        wait(0.2); v = 5\nwith background():\n    raise ValueError('nobody minds')\njob.wait()\nresult(v=v)\n")
        self.assertEqual((app.error, app.result), (None, {"v": 5}))
        self.assertTrue(any("nobody minds" in m["text"] for m in app.of("log")))

    def test_a_loop_around_a_step(self):
        app = App().run(HEAD + "seen = []\nfor i in range(5):\n    with step(f'Round {i}'):\n        seen.append(i)\n        if i == 2: break\nresult(seen=seen)\n")
        self.assertEqual((app.error, app.result), (None, {"seen": [0, 1, 2]}))

    def test_programs_only_what_it_may(self):
        code = HEAD + f"o = run([{sys.executable!r}, '-c', 'import sys; print(\"ű\", sys.argv[1])'], 'a & b')\nresult(lines=o.lines())\n"
        python = Path(sys.executable).stem if os.name == "nt" else Path(sys.executable).name
        env = os.environ.pop("PYTHONUTF8", None)
        app = App().run(code, uses=[f"run:{python}"])
        self.assertEqual(app.error, None)
        self.assertTrue(app.result["lines"][0].endswith("a & b"))
        self.assertIn(f'"run:{python}" is not in', App().run(code).error)
        if env:
            os.environ["PYTHONUTF8"] = env
        failing = App().run(HEAD + f"run([{sys.executable!r}, '-c', 'print(\"no luck\"); raise SystemExit(4)'])\n", uses=[f"run:{python}"])
        self.assertIn("ended with 4. no luck", failing.error)

    def test_what_is_launched_is_not_waited_for(self):
        python = Path(sys.executable).stem if os.name == "nt" else Path(sys.executable).name
        with tempfile.TemporaryDirectory() as d:
            to = os.path.join(d, "out.txt")
            began = time.monotonic()
            code = f"launch([{sys.executable!r}, '-c', 'import time; time.sleep(2); print(\"late\")'], output={to!r})\n"
            app = App().run(HEAD + code, uses=[f"run:{python}"])
            self.assertEqual(app.error, None)
            self.assertLess(time.monotonic() - began, 1.8)
            self.assertIn("is not in the script's uses", App().run(HEAD + code).error)
            end = time.monotonic() + 8
            while not Path(to).read_text() and time.monotonic() < end:
                time.sleep(0.1)
            self.assertEqual(Path(to).read_text().strip(), "late")

    def test_what_a_program_prints_does_not_get_into_the_line(self):
        app = App().run("import os, subprocess, sys\nsubprocess.run([sys.executable, '-c', 'print(1)'])\nos.write(1, b'x')\nfrom perecix import result\nresult(ok=1)\n")
        self.assertEqual((app.error, app.result), (None, {"ok": 1}))

    def test_turns_and_actions(self):
        class No(Exception):
            code = "not-allowed"

        def answer(m):
            if m["t"] == "turn":
                return {"subject": "Hi"}
            if m["t"] == "act":
                return No("not in uses") if m["what"] == "safe.copy" else {"id": 7, "title": "Remote"}

        app = App(answer).run(HEAD + """
a = ai.turn("Write", "the letter", returns={"subject": "of the letter"})
w = ui.window("Remote")
try:
    safe.copy("Bank")
except NotAllowed as e:
    result(subject=a.subject, title=w.title, no=str(e))
""")
        self.assertEqual(app.result, {"subject": "Hi", "title": "Remote", "no": "not in uses"})

    def test_everything_in_a_window(self):
        def answer(m):
            if m["t"] == "act":
                return {"id": 7, "title": "Bank"} if m["what"] in ("ui.open", "ui.window", "ui.password_window") else True if m["what"] == "element.exists" else "x"

        app = App(answer).run(HEAD + """
w = ui.open("Bank")
w.field("Name").clear().type("Anna").paste()
w.password().type("made-up")
w.button("Save").wait().click()
w.item("Row").double_click()
result(there=w.item("Row").exists(), text=w.field("Name").text)
w.focus()
w.type("a")
w.press("Enter")
w.wait_connected()
ui.password_window().wait_closed()
clipboard.set("a")
clipboard.get()
clipboard.clear()
safe.copy("Bank")
""")
        self.assertEqual((app.error, app.result), (None, {"there": True, "text": "x"}))
        acts = app.of("act")
        self.assertEqual([m["what"] for m in acts], ["ui.open", "element.clear", "element.type", "element.paste", "element.type", "element.wait", "element.click",
                         "element.double_click", "element.exists", "element.text", "window.focus", "window.type", "window.press", "window.wait_connected",
                         "ui.password_window", "window.wait_closed", "clipboard.set", "clipboard.get", "clipboard.clear", "safe.copy"])
        self.assertEqual([(m["window"], m["kind"], m["name"]) for m in acts if m["what"] == "element.type"], [(7, "field", "Name"), (7, "password", None)])

    def test_an_error_outside_a_step_has_its_line(self):
        self.assertEqual(App().run("a = 1\nraise ValueError('x')\n").error, "ValueError: x (line 2)")


if __name__ == "__main__":
    unittest.main()

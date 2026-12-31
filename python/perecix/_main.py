from __future__ import annotations

import json
import os
import sys
import threading

from . import _do, _flow, _steps
from ._link import Cancelled, capture, link


def main(args: list[str]) -> None:
    if args == ["describe"]:
        source = sys.stdin.buffer.read().decode("utf-8")
        try:
            out = {"steps": _flow.describe(source)}
            _flow.prepare(source, "script")
        except (SyntaxError, ValueError, RecursionError) as e:
            out = {"steps": [], "error": getattr(e, "msg", None) or str(e), "line": getattr(e, "lineno", None)}
        sys.stdout.buffer.write(json.dumps(out).encode())
    elif args == ["run"]:
        run()
    else:
        sys.exit("start.py describe|run")


def run() -> None:
    into = link.open()
    start = json.loads(into.readline())
    link.listen(into)
    capture()
    _do.inputs.update(_steps.Data.of(start["inputs"]))
    _do.uses.extend(start["uses"])
    name = start["name"]
    error = None
    try:
        code = _flow.prepare(start["source"], name)
        exec(code, {"__name__": "__main__", "__file__": name, "__builtins__": __builtins__, "__perecix_tries": _steps.tries, "__perecix_group": _steps.group})
        _steps.finish()
    except SystemExit as e:
        error = None if e.code in (None, 0) else f"ended with {e.code}"
    except (Exception, Cancelled) as e:
        error = _steps.describe(e)
        if not getattr(e, "__perecix_told__", False):
            tb, line = e.__traceback__, None
            while tb:
                if tb.tb_frame.f_code.co_filename == name:
                    line = tb.tb_lineno
                tb = tb.tb_next
            if line:
                error += f" (line {line})"
    sys.stdout.flush()
    link.tell("over", error=error)
    # What it has left running ends here too. (The app ends its other programs.)
    if threading.active_count() > 1:
        os._exit(0)

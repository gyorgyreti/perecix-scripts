"""The line to the app: one JSON in each line. What the script asks has an `id`, and waits for the answer with the same one."""

from __future__ import annotations

import itertools
import json
import os
import signal
import sys
import threading
from typing import Any


class ScriptError(Exception):
    """Something could not be done. Its text is shown to the user."""


class NotAllowed(ScriptError):
    """The script does something that is not in its `uses`."""


class StepTimeout(ScriptError):
    """The step did not finish in its time."""


class GivenUp(ScriptError):
    """Whoever's turn it was could not do it. Nobody is asked about it again."""

    __perecix_told__ = True


class Cancelled(BaseException):
    """Another branch was first, this one is not needed any more."""


ERRORS = {"not-allowed": NotAllowed, "timeout": StepTimeout, "given-up": GivenUp}


class Link:
    def __init__(self) -> None:
        self._out: Any = None
        self._lock = threading.Lock()
        self._ids = itertools.count(1)
        self._waiting: dict[int, tuple[threading.Event, list]] = {}
        self._gone = False

    def open(self) -> Any:
        """Takes the standard input and output for itself. What the script and its programs print goes to the log instead."""
        self._out = os.fdopen(os.dup(1), "w", encoding="utf-8", newline="\n")
        into = os.fdopen(os.dup(0), "r", encoding="utf-8")
        os.dup2(2, 1)
        nothing = os.open(os.devnull, os.O_RDONLY)
        os.dup2(nothing, 0)
        return into

    def listen(self, into: Any) -> None:
        threading.Thread(target=self._listen, args=(into,), daemon=True).start()

    def _listen(self, into: Any) -> None:
        for line in into:
            try:
                m = json.loads(line)
            except ValueError:
                continue
            with self._lock:
                waiting = self._waiting.pop(m.get("id"), None)
            if waiting:
                waiting[1].append(m)
                waiting[0].set()
        # The app is gone: nothing should go on without it.
        self._gone = True
        if os.name != "nt" and os.getpgrp() == os.getpid():
            # With what it has started. (On Windows the job of the app sees to that.)
            os.killpg(0, signal.SIGKILL)
        os._exit(3)

    def tell(self, kind: str, /, **data: Any) -> None:
        line = json.dumps({"t": kind, **data}, ensure_ascii=False, default=str)
        with self._lock:
            if self._out:
                self._out.write(line + "\n")
                self._out.flush()

    def ask(self, kind: str, /, **data: Any) -> Any:
        n = next(self._ids)
        done, answer = threading.Event(), []
        with self._lock:
            self._waiting[n] = (done, answer)
        self.tell(kind, id=n, **data)
        # In short waits, so that the time limit of the step can get in between.
        while not done.wait(0.1):
            pass
        m = answer[0]
        if "error" in m:
            raise ERRORS.get(m.get("code", ""), ScriptError)(m["error"])
        return m.get("value")


link = Link()


class Log:
    """What is printed: every line is a line of the log."""

    encoding, errors = "utf-8", "replace"

    def __init__(self, level: str) -> None:
        self.level, self._rest = level, threading.local()

    def write(self, text: str) -> int:
        from . import _steps

        *lines, self._rest.text = (getattr(self._rest, "text", "") + text).split("\n")
        for line in lines:
            if line.strip():
                link.tell("log", level=self.level, text=line[:200_000], step=_steps.current_id())
        return len(text)

    def flush(self) -> None:
        if getattr(self._rest, "text", ""):
            self.write("\n")

    def isatty(self) -> bool:
        return False

    def writable(self) -> bool:
        return True


def capture() -> None:
    sys.stdout, sys.stderr = Log("info"), Log("error")

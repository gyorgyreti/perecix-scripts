"""The steps of a script, one after the other or beside each other."""

from __future__ import annotations

import ctypes
import itertools
import threading
import time
import traceback
from typing import Any, Callable, Iterator

from ._link import Cancelled, ScriptError, StepTimeout, link

_here = threading.local()
_after: list[threading.Thread] = []
_count = itertools.count(1)


def _stack() -> list["step"]:
    if not hasattr(_here, "stack"):
        _here.stack = []
    return _here.stack


def current() -> "step | None":
    s = _stack()
    return s[-1] if s else None


def current_id() -> str | None:
    s = current()
    return s.run_id if s else None


def _throw(thread: int, what: type | None) -> None:
    ctypes.pythonapi.PyThreadState_SetAsyncExc(ctypes.c_ulong(thread), ctypes.py_object(what) if what else None)


class Data(dict):
    """A dict whose items can be read and set as `result.name` too."""

    def __getattr__(self, name: str) -> Any:
        try:
            return self[name]
        except KeyError:
            raise AttributeError(f"there is no {name!r} here, only: {', '.join(self) or 'nothing'}") from None

    def __setattr__(self, name: str, value: Any) -> None:
        self[name] = value

    @staticmethod
    def of(v: Any) -> Any:
        if isinstance(v, dict):
            return Data({k: Data.of(x) for k, x in v.items()})
        return [Data.of(x) for x in v] if isinstance(v, list) else v


class step:
    """`with step("Creating the release", timeout=60, retry=1) as s:`

    `timeout` is in seconds. `retry`: this many more tries if it fails. `returns`: the names of what it leaves in `s.result`,
    with a description of each; whoever finishes the step instead of the script gives the same. `task`: what they are told to
    do, if the name does not say enough.
    """

    def __init__(self, name: str, *, timeout: float | None = None, retry: int = 0, returns: dict[str, str] | None = None, task: str = "", _id: str = "", _once: bool = False) -> None:
        self.name, self.timeout, self.retry, self.returns, self.task = str(name), timeout, retry, returns or {}, task
        self.id, self.once = _id, _once
        self.run_id = ""
        self.result: Any = Data()
        self.tries = 0
        self.again = True
        self._timer: threading.Timer | None = None
        self._late = threading.Lock()
        self._over = False

    def __enter__(self) -> "step":
        self.tries += 1
        self.again, self._over = False, False
        parent = current()
        self.run_id = self.run_id or f"{self.id}#{next(_count)}"
        try:
            # Paused, or tried step by step: the answer comes when it can go on.
            link.ask("begin", step=self.run_id, node=self.id, name=self.name, tries=self.tries, parent=parent.run_id if parent else None, timeout=self.timeout)
        except BaseException:
            link.tell("skip", step=self.run_id)
            raise
        _stack().append(self)
        if self.timeout:
            me = threading.get_ident()
            self._timer = threading.Timer(self.timeout, self._expire, (me,))
            self._timer.daemon = True
            self._timer.start()
        return self

    def _expire(self, thread: int) -> None:
        with self._late:
            if not self._over:
                self._over = True
                _throw(thread, StepTimeout)

    def __exit__(self, kind: type | None, error: BaseException | None, tb: Any) -> bool:
        if self._timer:
            self._timer.cancel()
            with self._late:
                if self._over and not (kind and issubclass(kind, StepTimeout)):
                    _throw(threading.get_ident(), None)  # it has finished in the last moment
                self._over = True
        try:
            if error is None:
                link.tell("end", step=self.run_id, result=self.result)
                return False
            if not isinstance(error, Exception):
                link.tell("skip", step=self.run_id)
                return False
            text = f"did not finish in {self.timeout:g} seconds" if isinstance(error, StepTimeout) and not str(error) else describe(error)
            if not str(error):
                error.args = (text,)
            if self.tries <= self.retry and not self.once:
                link.tell("retry", step=self.run_id, error=text)
                self.again = True
                time.sleep(min(2 ** (self.tries - 1), 10))
                return True
            if getattr(error, "__perecix_told__", False):
                link.tell("failed", step=self.run_id, error=text)
                return False
            answer = link.ask("fail", step=self.run_id, error=text, trace="".join(traceback.format_exception(error)[-6:]), returns=self.returns, task=self.task, once=self.once)
            if answer["do"] == "retry" and not self.once:
                self.again = True
                return True
            if answer["do"] == "result":
                self.result = Data.of(answer.get("result") or {})
                return True
            error.__perecix_told__ = True  # type: ignore[attr-defined]
            return False
        finally:
            _stack().pop()


def describe(e: BaseException) -> str:
    return str(e) if isinstance(e, ScriptError) else f"{type(e).__name__}: {e}"


def tries(s: step) -> Iterator[step]:
    while s.again:
        yield s


class Job:
    """What runs beside the script since `with later() as job:`."""

    def __init__(self, thread: threading.Thread, failed: list[BaseException]) -> None:
        self._thread, self._failed = thread, failed

    def wait(self) -> None:
        while self._thread.is_alive():
            self._thread.join(0.1)
        if self._failed:
            raise self._failed[0]


def group(kind: str, node: str, parts: list[Callable[[], None]]) -> Job | None:
    parents = list(_stack())
    failed: list[BaseException] = []
    done = threading.Condition()
    finished: list[int] = []

    def one(i: int, f: Callable[[], None]) -> None:
        _here.stack = list(parents)
        error: BaseException | None = None
        try:
            f()
        except BaseException as e:
            error = e
        with done:
            if error is not None and not isinstance(error, Cancelled):
                failed.append(error)
                if kind == "background":
                    link.tell("log", level="error", text=describe(error), step=None)
            if error is None:
                finished.append(i)
            done.notify_all()

    threads = [threading.Thread(target=one, args=(i, f), daemon=True) for i, f in enumerate(parts)]
    for t in threads:
        t.start()
    if kind in ("later", "background"):
        _after.extend(threads)
        return Job(threads[0], failed) if kind == "later" else None

    def over() -> bool:
        return not any(t.is_alive() for t in threads) or bool(kind == "first" and finished)

    with done:
        while not over():
            done.wait(0.1)
    if kind == "first" and finished:
        for t in threads:
            for _ in range(50):
                if not t.is_alive():
                    break
                _throw(t.ident or 0, Cancelled)
                t.join(0.2)
        return None
    if failed:
        raise failed[0]
    return None


def finish() -> None:
    """The end of the script: what it has started and not waited for may still be running."""
    for t in _after:
        while t.is_alive():
            t.join(0.1)


def _only_with(name: str) -> Callable[..., Any]:
    def f(*_: Any, **__: Any) -> Any:
        raise ScriptError(f"{name}() works only as `with {name}():`")

    f.__name__ = name
    return f


together, first, background, later = (_only_with(n) for n in ("together", "first", "background", "later"))


class _Turn:
    def __init__(self, who: str) -> None:
        self._who = who

    def turn(self, name: str, text: str = "", *, returns: dict[str, str] | None = None, _id: str = "") -> Data:
        """Waits until they say that their part is done. `returns`: what they have to give back, with a description of each."""
        parent = current()
        return Data.of(link.ask("turn", who=self._who, node=_id, name=str(name), text=str(text), returns=returns or {}, parent=parent.run_id if parent else None) or {})


ai, you = _Turn("ai"), _Turn("you")

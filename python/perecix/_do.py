"""What a script can do with the computer. Clicking, typing, the clipboard and the Safe are done by the app, which also checks
them against the script's `uses`; a password never gets here."""

from __future__ import annotations

import json
import locale
import os
import shlex
import shutil
import subprocess
import threading
import time
from pathlib import Path
from typing import Any

from ._link import NotAllowed, ScriptError, link
from ._steps import Data, current_id


def _act(what: str, /, **data: Any) -> Any:
    return link.ask("act", what=what, step=current_id(), **data)


# ---- What it was given

inputs: Data = Data()
uses: list[str] = []


def result(**values: Any) -> None:
    """What the script gives back. Never a password."""
    link.tell("result", values=values)


def log(*values: Any) -> None:
    print(*values)


# ---- Programs


class Output:
    def __init__(self, code: int, text: str) -> None:
        self.code, self.text = code, text

    def lines(self) -> list[str]:
        return [x.strip() for x in self.text.splitlines() if x.strip()]

    def json(self) -> Any:
        return Data.of(json.loads(self.text))

    def __str__(self) -> str:
        return self.text.strip()

    def __bool__(self) -> bool:
        return self.code == 0


def _decode(b: bytes) -> str:
    try:
        return b.decode("utf-8")
    except UnicodeDecodeError:
        return b.decode(locale.getpreferredencoding(False), "replace")


def _split(command: str) -> list[str]:
    # A path of Windows is full of what is an escape elsewhere.
    return [p.strip('"') for p in shlex.split(command, posix=False)] if os.name == "nt" else shlex.split(command)


def _name(program: str) -> str:
    """`git` of `C:\\Git\\git.exe`; elsewhere the whole name of the file, as in `python3.13`."""
    return (Path(program).stem if os.name == "nt" else Path(program).name).lower()


def _command(command: str | list[str], args: tuple[Any, ...]) -> list[str]:
    parts = [str(c) for c in command] if isinstance(command, (list, tuple)) else _split(command)
    if not parts:
        raise ScriptError("there is no command to run")
    name = _name(parts[0])
    allowed = [u[4:] for u in uses if u.startswith("run:")]
    if "*" not in allowed and name not in [_name(a) for a in allowed]:
        raise NotAllowed(f'"run:{name}" is not in the script\'s uses')
    found = shutil.which(parts[0])
    if not found:
        raise ScriptError(f"{parts[0]} was not found on this computer")
    return [found, *parts[1:], *map(str, args)]


def _start(command: list[str], cwd: str | None, env: dict[str, str] | None) -> subprocess.Popen:
    hidden = {"creationflags": subprocess.CREATE_NO_WINDOW} if os.name == "nt" else {}
    return subprocess.Popen(
        command, cwd=os.path.expanduser(cwd) if cwd else None, env={**os.environ, **env} if env else None,
        stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, **hidden,
    )


def _read(p: subprocess.Popen, step: str | None, keep: list[bytes]) -> None:
    for line in p.stdout or ():
        keep.append(line)
        shown = _decode(line).rstrip()
        if shown:
            link.tell("log", level="output", text=shown[:4000], step=step)


def run(command: str | list[str], *args: Any, cwd: str | None = None, env: dict[str, str] | None = None, check: bool = True) -> Output:
    """Runs a program and waits for it. What follows the command is passed on as it is, without a shell in between."""
    full = _command(command, args)
    p, out = _start(full, cwd, env), []
    reader = threading.Thread(target=_read, args=(p, current_id(), out), daemon=True)
    reader.start()
    try:
        while p.poll() is None:
            time.sleep(0.02)
        reader.join(2)
    except BaseException:
        p.kill()
        raise
    result = Output(p.returncode, _decode(b"".join(out)))
    if check and p.returncode:
        last = result.lines()[-1:] or [""]
        raise ScriptError(f"{_name(full[0])} ended with {p.returncode}. {last[0]}".strip())
    return result


def keep(command: str | list[str], *args: Any, cwd: str | None = None, env: dict[str, str] | None = None) -> None:
    """Runs a program that goes on until the user stops it, such as a development server."""
    link.tell("keep", step=current_id())
    run(command, *args, cwd=cwd, env=env)


def launch(command: str | list[str], *args: Any, cwd: str | None = None, env: dict[str, str] | None = None, output: str | None = None) -> int:
    """Starts a program and leaves it running: neither the end of the script nor the stop button ends it. (On Windows, if the app
    itself was started in a job that lets nothing out, the program ends with that.) `output`: the file for what it prints. Gives
    back its process id."""
    full = _command(command, args)
    with open(os.path.expanduser(output) if output else os.devnull, "ab") as out:
        def start(**own: Any) -> int:
            return subprocess.Popen(full, cwd=os.path.expanduser(cwd) if cwd else None, env={**os.environ, **env} if env else None, stdin=subprocess.DEVNULL, stdout=out, stderr=out, **own).pid

        if os.name != "nt":
            return start(start_new_session=True)
        try:
            # The job of the app ends with the script, so the program leaves it.
            return start(creationflags=subprocess.CREATE_NO_WINDOW | subprocess.CREATE_BREAKAWAY_FROM_JOB)
        except PermissionError:
            return start(creationflags=subprocess.CREATE_NO_WINDOW)


def http(method: str, url: str, *, json: Any = None, body: str | None = None, headers: dict[str, str] | None = None, auth: str | None = None, user: str | None = None, timeout: float = 30, check: bool = True) -> Data:
    """A web request. `auth`: the Safe entry whose password goes with it, as a bearer token or, with `user`, as that user's password.
    The answer has `status`, `text` and `json`."""
    r = Data.of(_act("http", method=method.upper(), url=url, json=json, body=body, headers=headers or {}, auth=auth, user=user, timeout=timeout))
    if check and r.status >= 400:
        raise ScriptError(f"the server answered {r.status}")
    return r


class _Script:
    def run(self, name: str, /, **values: Any) -> Data:
        """Runs another script and waits for its result."""
        return Data.of(link.ask("script", name=name, inputs=values, step=current_id()) or {})


script = _Script()


# ---- Windows, the Safe, the clipboard


class Element:
    def __init__(self, window: "Window", kind: str, name: str | None) -> None:
        self._window, self._kind, self._name = window, kind, name

    def _do(self, what: str, /, **data: Any) -> Any:
        return _act(f"element.{what}", window=self._window._id, kind=self._kind, name=self._name, **data)

    def click(self) -> "Element":
        self._do("click")
        return self

    def double_click(self) -> "Element":
        self._do("double_click")
        return self

    def paste(self, *, check: bool = True) -> "Element":
        """Puts there what is on the clipboard. If that has come from the Safe, the clipboard is emptied right after it. Looks at
        the field afterwards: if it did not get there, that is an error. `check=False` is for a field that turns it into something
        else. A field that does not tell what is in it, such as one for a password, may only be mentioned in the log."""
        self._do("paste", check=check)
        return self

    def type(self, text: str, *, check: bool = True) -> "Element":
        """Reads the field afterwards: if the text is not in it, that is an error. `check=False` is for a field that turns it
        into something else."""
        self._do("type", text=str(text), check=check)
        return self

    def clear(self) -> "Element":
        self._do("clear")
        return self

    def wait(self, timeout: float = 20) -> "Element":
        self._do("wait", timeout=timeout)
        return self

    def exists(self) -> bool:
        return self._do("exists")

    @property
    def text(self) -> str:
        return self._do("text")


class Window:
    def __init__(self, id: int, title: str) -> None:
        self._id, self.title = id, title

    def field(self, name: str | None = None) -> Element:
        return Element(self, "field", name)

    def password(self) -> Element:
        """Its password field, whatever its name is."""
        return Element(self, "password", None)

    def button(self, name: str) -> Element:
        return Element(self, "button", name)

    def item(self, name: str) -> Element:
        """Anything with this name: a tile, a row of a list, a text."""
        return Element(self, "item", name)

    def press(self, keys: str) -> None:
        """Such as `Enter`, `Ctrl+S`; on a Mac `Cmd+S`."""
        _act("window.press", window=self._id, keys=keys)

    def type(self, text: str) -> None:
        _act("window.type", window=self._id, text=str(text))

    def focus(self) -> None:
        _act("window.focus", window=self._id)

    def wait_closed(self, timeout: float = 20) -> None:
        _act("window.wait_closed", window=self._id, timeout=timeout)

    def wait_connected(self, timeout: float = 60) -> None:
        """Of a remote desktop: until the other computer is seen. If the password is asked for again, that is an error."""
        _act("window.wait_connected", window=self._id, timeout=timeout)


class _Ui:
    def open(self, name: str, *, program: str | None = None, timeout: float = 30) -> Window:
        """The window with this in its title, or the name of its program. If there is none, `program` is started first (by
        default the one of this name in the Start menu or among the apps)."""
        return Window(**_act("ui.open", name=name, program=program, timeout=timeout))

    def window(self, name: str, *, timeout: float = 20) -> Window:
        return Window(**_act("ui.window", name=name, timeout=timeout))

    def password_window(self, *, timeout: float = 30) -> Window:
        """Windows' own window that asks for a name and a password, or for signing in with a work or school account. A Mac does not
        let other programs use its own."""
        return Window(**_act("ui.password_window", timeout=timeout))


class _Safe:
    def copy(self, entry: str, what: str = "password") -> None:
        """Presses the copy button of an entry in Perecix Safe (`username`, `password` or `code`). If the Safe is locked, the user is
        asked to open it."""
        _act("safe.copy", entry=entry, field=what)

    def get(self, entry: str, what: str = "password") -> str:
        """Reads it from Perecix Safe (`username`, `password`, `code`, or the name of the entry's own field), if the user has allowed it
        there for this script. The app takes it out of everything the script prints, returns or fails with."""
        return _act("safe.get", entry=entry, field=what)


class _Clipboard:
    def clear(self) -> None:
        _act("clipboard.clear")

    def set(self, text: str) -> None:
        _act("clipboard.set", text=str(text))

    def get(self) -> str:
        """Not after the Safe: a password stays where it is."""
        return _act("clipboard.get")


class _Page:
    def show(self, html: str, data: Any = None, *, width: float = 1000, height: float = 740) -> Any:
        """A window of the script's own, inside a step. `html` is what stands in its body, with its own `<style>` and `<script>`; the
        page finds `data` as `perecix.data`. Waits until the page calls `perecix.done(value)`, and gives that value back, or None if
        the user has closed the window. The window stays there, and the next `show` goes into it, until the script is over."""
        got = _act("page.show", html=str(html), data=data, width=width, height=height)
        return None if got is None else Data.of(got["data"])


ui, safe, clipboard, page = _Ui(), _Safe(), _Clipboard(), _Page()


def wait(seconds: float) -> None:
    end = time.monotonic() + seconds
    while (left := end - time.monotonic()) > 0:
        time.sleep(min(left, 0.1))


def wait_file(path: str, timeout: float = 60) -> Path:
    p, end = Path(os.path.expanduser(path)), time.monotonic() + timeout
    while not p.exists():
        if time.monotonic() > end:
            raise ScriptError(f"{p.name} did not appear in {timeout:g} seconds")
        time.sleep(0.2)
    return p


def notify(text: str) -> None:
    """A message of the system, for the user."""
    _act("notify", text=str(text))

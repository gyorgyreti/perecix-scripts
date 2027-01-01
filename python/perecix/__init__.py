"""What a Perecix script can use: `from perecix import step, run, result`."""

from ._do import clipboard, http, inputs, keep, launch, log, notify, page, result, run, safe, script, ui, wait, wait_file
from ._link import NotAllowed, ScriptError, StepTimeout
from ._steps import ai, background, first, later, step, together, you

__all__ = [
    "NotAllowed", "ScriptError", "StepTimeout", "ai", "background", "clipboard", "first", "http", "inputs", "keep", "later", "launch",
    "log", "notify", "page", "result", "run", "safe", "script", "step", "together", "ui", "wait", "wait_file", "you",
]

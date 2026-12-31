"""Started by the app: `python -I -u start.py describe|run`. The script comes on the standard input, never from its file, so
what runs is exactly what was approved."""

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from perecix import _main  # noqa: E402

_main.main(sys.argv[1:])

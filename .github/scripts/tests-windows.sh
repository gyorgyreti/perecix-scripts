#!/usr/bin/env bash
# The tests that need no clean Windows: the core, what a script can do, the Python side, and the real app with made-up
# scripts, on a desktop that is not shown. After the interface has been built. Needs PERECIX_TEST_PYTHON and PERECIX_TEST_UV.
set -euo pipefail
export PYTHONUTF8=1
# The app itself starts only as administrator, so its tests are run with the feature made for trials.
cargo test --workspace --features perecix-scripts/drive
(cd python/tests && "$PERECIX_TEST_PYTHON" -m unittest)
cargo build -p scripts-mcp -p perecix-scripts --features perecix-scripts/drive,tauri/custom-protocol
hidden() {
  local log; log=$(mktemp)
  "$PERECIX_TEST_PYTHON" app/test/hidden.py "$(cygpath -m "$log")" "$@" || { cat "$log"; exit 1; }
  cat "$log"
}
hidden cargo test -p scripts-desk -- --ignored
target=$(cygpath -m "${CARGO_TARGET_DIR:-target}")
hidden "$PERECIX_TEST_PYTHON" app/test/drive.py "$target/debug/perecix-scripts.exe" "$PERECIX_TEST_PYTHON"
hidden "$PERECIX_TEST_PYTHON" app/test/redraw.py "$target/debug/perecix-scripts.exe" "$PERECIX_TEST_PYTHON"
hidden "$PERECIX_TEST_PYTHON" app/test/sync.py "$target/debug/perecix-scripts.exe" "$PERECIX_TEST_PYTHON"
hidden "$PERECIX_TEST_PYTHON" app/test/page.py "$target/debug/perecix-scripts.exe" "$PERECIX_TEST_PYTHON"

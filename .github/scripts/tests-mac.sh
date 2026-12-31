#!/usr/bin/env bash
# The tests that need no clean Mac: the core, what a script can do, the Python side, and the real app with made-up scripts. After
# the interface has been built. Needs PERECIX_TEST_PYTHON and PERECIX_TEST_UV.
set -euo pipefail
export PYTHONUTF8=1
cargo test --locked --workspace --features perecix-scripts/drive
(cd python/tests && "$PERECIX_TEST_PYTHON" -m unittest)
cargo build --locked -p scripts-mcp -p perecix-scripts --features perecix-scripts/drive,tauri/custom-protocol
"$PERECIX_TEST_PYTHON" app/test/drive.py "${CARGO_TARGET_DIR:-target}/debug/perecix-scripts" "$PERECIX_TEST_PYTHON"

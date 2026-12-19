#!/usr/bin/env bash
# Called through `mise run setup`, which skips it while nothing changed.
set -euo pipefail

cd "$(dirname "$0")/.."
mise install
cargo fetch --locked
lefthook install
mkdir -p .cache
touch .cache/setup.stamp

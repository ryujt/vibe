#!/bin/sh
set -eu

cd "$(dirname "$0")/.."
cargo build --locked --target-dir target
exec ./target/debug/vibe "$@"

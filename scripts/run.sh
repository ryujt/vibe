#!/bin/sh
set -eu

cd "$(dirname "$0")/.."
target=target
if [ -n "${WSL_DISTRO_NAME:-}" ]; then
  # Build Git on the Linux filesystem. Its Makefile needs symlinks and
  # cannot handle spaces in the absolute path to its build directory.
  checkout=$(printf '%s' "$PWD" | sha256sum | cut -c1-16)
  target="$HOME/.cache/vibe/$checkout"
  if ! command -v cargo >/dev/null 2>&1; then
    echo "Install Rust 1.90 or newer with Cargo in WSL. See README.md." >&2
    exit 127
  fi
  # Accept a Windows drive path for --data as well as a WSL path.
  for arg do
    shift
    case "$arg" in
      [a-zA-Z]:[\\/]*) arg=$(wslpath -u "$arg") ;;
    esac
    set -- "$@" "$arg"
  done
fi
cargo build --locked --target-dir "$target"
exec "$target/debug/vibe" "$@"

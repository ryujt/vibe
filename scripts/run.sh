#!/bin/sh
# Build Vibe and start it in the background. It stops when its window is closed,
# or without a desktop window when its last browser tab is closed.
# --headless keeps it in the foreground. --build-only does not start it.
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
[ "${1:-}" != --build-only ] || exit 0

for arg do
  case "$arg" in
    --headless|--no-open|-no-open|--help|-h|--version|-V) exec "$target/debug/vibe" "$@" ;;
  esac
done

log="$target/vibe.log"
# The log can contain a one-time address, so only its owner may read it.
(umask 077 && : >"$log")
desktop=
[ "$(uname)" != Darwin ] || desktop=1
[ -n "$desktop" ] || set -- --exit-on-close "$@"
nohup "$target/debug/vibe" "$@" </dev/null >>"$log" 2>&1 &
pid=$!

# Report an immediate failure and, without a desktop window, the address to open.
tries=0
while kill -0 "$pid" 2>/dev/null; do
  if [ -n "$desktop" ]; then
    [ "$tries" -lt 2 ] || break
  else
    ! grep -q '/open/' "$log" || break
    if [ "$tries" -ge 60 ]; then
      echo "Vibe did not become ready. See $log" >&2
      kill "$pid"
      exit 1
    fi
  fi
  tries=$((tries + 1))
  sleep 0.5
done
if ! kill -0 "$pid" 2>/dev/null; then
  # Success here means that an instance was already running and was activated.
  status=0
  wait "$pid" || status=$?
  if [ "$status" -ne 0 ]; then
    cat "$log" >&2
    exit "$status"
  fi
fi
[ -n "$desktop" ] || cat "$log"

#!/bin/bash
set -euo pipefail
repo=$(cd "$(dirname "$0")/.." && pwd)
guides=${VIBE_PROJECT_GUIDES:-}
if [[ -z "$guides" ]]; then
  parent=$(dirname "$repo")
  while [[ "$parent" != "/" && ! -f "$parent/project-guides/installer/agent-skills.sh" ]]; do
    parent=$(dirname "$parent")
  done
  guides="$parent/project-guides"
fi
if [[ ! -f "$guides/installer/agent-skills.sh" ]]; then
  echo "project-guides 원본 폴더를 VIBE_PROJECT_GUIDES로 지정해 주세요." >&2
  exit 1
fi
guides=$(cd "$guides" && pwd)
out=${VIBE_DIST_DIR:-"$repo/dist"}
mkdir -p "$out"
out=$(cd "$out" && pwd)
arch=$(uname -m)
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
app="$stage/Vibe.app"
mkdir -p "$stage/src/internal/agent" "$app/Contents/MacOS"
# Build against a fresh guide snapshot without rewriting the development checkout.
cp -R "$repo/src" "$repo/web" "$repo/scripts" "$repo/packaging" "$stage/src/"
cp -R "$repo/internal/agent/skills" "$stage/src/internal/agent/"
cp "$repo/Cargo.toml" "$repo/Cargo.lock" "$repo/build.rs" "$stage/src/"
(
  cd "$stage/src"
  VIBE_PROJECT_GUIDES="$guides" python3 scripts/sync-skills.py
  MACOSX_DEPLOYMENT_TARGET=12.0 cargo build --release --locked --target-dir "$repo/target/package"
)
cp "$repo/target/package/release/vibe" "$app/Contents/MacOS/Vibe"
cp "$repo/packaging/macos/Info.plist" "$app/Contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --strict --deep "$app"
pkgbuild --component "$app" --identifier dev.vibe.local --version 0.2.1 --install-location /Applications "$stage/Vibe.pkg"
mv "$stage/Vibe.pkg" "$out/Vibe-macOS-$arch.pkg"
printf '%s\n' "$out/Vibe-macOS-$arch.pkg"

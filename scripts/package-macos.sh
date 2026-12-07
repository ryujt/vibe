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
mkdir -p "$stage/src" "$app/Contents/MacOS"
# Package from an isolated working copy so parallel builds cannot rewrite a developer's skill snapshot.
cp -R "$repo/internal" "$repo/web" "$repo/scripts" "$repo/go.mod" "$stage/src/"
cp "$repo"/*.go "$stage/src/"
if [[ -f "$repo/go.sum" ]]; then cp "$repo/go.sum" "$stage/src/"; fi
(
  cd "$stage/src"
  VIBE_PROJECT_GUIDES="$guides" python3 scripts/sync-skills.py
  go build -trimpath -o "$app/Contents/MacOS/vibe-server" .
)
cp "$repo/packaging/macos/Info.plist" "$app/Contents/Info.plist"
clang -fobjc-arc -mmacosx-version-min=12.0 -framework Cocoa "$repo/packaging/macos/Launcher.m" -o "$app/Contents/MacOS/Vibe"
codesign --force --sign - "$app/Contents/MacOS/vibe-server"
codesign --force --sign - "$app"
codesign --verify --strict --deep "$app"
pkgbuild --component "$app" --identifier dev.vibe.local --version 0.1.0 --install-location /Applications "$stage/Vibe.pkg"
mv "$stage/Vibe.pkg" "$out/Vibe-macOS-$arch.pkg"
printf '%s\n' "$out/Vibe-macOS-$arch.pkg"

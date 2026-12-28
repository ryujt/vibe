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
  MACOSX_DEPLOYMENT_TARGET=12.0 cargo build --release --locked --target-dir "$repo/target/package" \
    --message-format=json-render-diagnostics > "$stage/build.jsonl"
)
# Use the output of this build even when Cargo retains older build profiles.
git_bin=$(python3 -c '
import json, sys
for line in sys.stdin:
    event = json.loads(line)
    path = dict(event.get("env", [])).get("VIBE_BUNDLED_GIT")
    if event.get("reason") == "build-script-executed" and path:
        print(path)
        break
else:
    sys.exit("Cargo did not report the bundled Git")
' < "$stage/build.jsonl")
git_bundle=$(dirname "$(dirname "$git_bin")")
# An SDK or custom linker configuration must not introduce a machine-local dylib.
otool -L "$git_bin" | awk '
  NR > 1 && $1 !~ /^\/(System\/Library\/|usr\/lib\/)/ {
    print "Git dependency outside macOS: " $0 > "/dev/stderr"
    invalid = 1
  }
  END { exit invalid }
'
cp -R "$git_bundle/Helpers" "$git_bundle/Resources" "$app/Contents/"
cp "$stage/src/packaging/git/build.py" "$stage/src/packaging/git/"*.tar.xz "$app/Contents/Resources/git/"
codesign --force --sign - "$app/Contents/Helpers/git"
if [[ -f "$app/Contents/Helpers/vibe-transcribe" ]]; then
  codesign --force --sign - "$app/Contents/Helpers/vibe-transcribe"
fi
cp "$repo/target/package/release/vibe" "$app/Contents/MacOS/Vibe"
cp "$repo/packaging/macos/Info.plist" "$app/Contents/Info.plist"
codesign --force --sign - --entitlements "$repo/packaging/macos/Entitlements.plist" "$app"
codesign --verify --strict --deep "$app"
pkgbuild --component "$app" --identifier dev.vibe.local --version 0.2.3 --install-location /Applications "$stage/Vibe.pkg"
mv "$stage/Vibe.pkg" "$out/Vibe-macOS-$arch.pkg"
printf '%s\n' "$out/Vibe-macOS-$arch.pkg"

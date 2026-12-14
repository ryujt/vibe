#!/bin/sh
set -eu
if [ "$1" != "-p" ]; then exec "${0%/*}/claude-base" "$@"; fi
/bin/cat > "$VIBE_FIXTURE_LOG"
for phase in search read; do
    if [ -f "$HOME/$phase.json" ]; then
        /bin/mv "$VIBE_FIXTURE_LOG" "$HOME/before-$phase"
        /bin/cat "$HOME/$phase.json"
        /bin/rm "$HOME/$phase.json"
        exit 0
    fi
done
case " $* " in
    *" --dangerously-skip-permissions "*) /bin/cat map.js > "$HOME/direct-source" ;;
esac
/bin/cat "$HOME/response.json"

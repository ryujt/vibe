#!/bin/sh
set -eu
case "$1" in
    --help) echo '--tools --safe-mode --strict-mcp-config --no-session-persistence' ;;
    auth) echo '{"loggedIn":true}' ;;
    -p)
        input=$(/bin/cat)
        if [ -f "${0%/*}/answer.json" ]; then
            /bin/cat "${0%/*}/answer.json"
            exit 0
        fi
        case "$input" in *"name: project-guides"*"name: vibe-workflow"*"service smoke"*) ;; *) exit 2 ;; esac
        echo called >> "$VIBE_FIXTURE_LOG"
        echo '{"result":"{\"reply\":\"fixture completed\",\"files\":[{\"path\":\"index.html\",\"content\":\"<!doctype html><title>Vibe smoke</title>\"}]}","is_error":false}'
        ;;
    *) exit 2 ;;
esac

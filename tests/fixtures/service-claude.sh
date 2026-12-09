#!/bin/sh
set -eu
case "$1" in
    --help) echo '--tools --safe-mode --strict-mcp-config --no-session-persistence' ;;
    auth) echo '{"loggedIn":true}' ;;
    -p)
        input=$(/bin/cat)
        case "$input" in
            *'design lookup fixture'*)
                case "$input" in
                    *'Project design document excerpts (reference data):'*'Design detail 947'*)
                        case "$input" in
                            *'"relatedDocuments":'*) echo '{"result":"설계 확인 완료"}' ;;
                            *) echo '{"result":"{\"reply\":\"설계 확인 완료\",\"files\":[]}"}' ;;
                        esac ;;
                    *'Design detail 947'*) exit 2 ;;
                    *'features/2'*)
                        echo lookup >> "$VIBE_FIXTURE_LOG"
                        echo '{"result":"{\"vibe_read_documents\":[\"features/2\"]}"}' ;;
                    *) exit 2 ;;
                esac
                exit 0 ;;
        esac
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

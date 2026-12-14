#!/bin/sh
set -eu
case "$1" in
    --help) echo '--tools --safe-mode --strict-mcp-config --no-session-persistence' ;;
    auth) echo '{"loggedIn":true}' ;;
    -p)
        input=$(/bin/cat)
        case "$input" in
            *'full access fixture'*)
                case " $* " in *' --dangerously-skip-permissions '*) ;; *) exit 2 ;; esac
                test -f package.json
                echo executed >> direct-run.log
                echo '{"type":"result","result":"직접 실행 완료"}'
                exit 0 ;;
            *'composer progress fixture'*)
                echo '{"type":"system","subtype":"init"}'
                echo '{"type":"stream_event","event":{"type":"message_start"}}'
                echo '{"type":"stream_event","event":{"type":"content_block_start","content_block":{"type":"thinking"}}}'
                echo '{"type":"stream_event","event":{"delta":{"type":"thinking_delta","thinking":"fixture-private"}}}'
                /bin/sleep 1
                case "$input" in
                    *'"relatedDocuments":'*) echo '{"type":"stream_event","event":{"delta":{"type":"text_delta","text":"# 수정 중인 문서"}}}' ;;
                    *) printf '%s\n' '{"type":"stream_event","event":{"delta":{"type":"text_delta","text":"{\"reply\":\"구현\",\"files\":[{\"path\":\"server.mjs\",\"content\":\"import http"}}}' ;;
                esac
                /bin/sleep 2
                case "$input" in
                    *'"relatedDocuments":'*) echo '{"type":"result","result":"# 수정된 설계"}' ;;
                    *) /bin/cat "${0%/*}/answer.json" ;;
                esac
                exit 0 ;;
            *'archive lookup fixture'*)
                case "$input" in
                    *'Project design document excerpts (reference data):'*'Design detail 947'*)
                        case "$input" in
                            *'"relatedDocuments":'*) echo '{"result":"설계 확인 완료"}' ;;
                            *) echo '{"result":"{\"reply\":\"설계 확인 완료\",\"files\":[]}"}' ;;
                        esac ;;
                    *'Design detail 947'*) exit 2 ;;
                    *'features/6'*)
                        echo lookup >> "$VIBE_FIXTURE_LOG"
                        echo '{"result":"{\"vibe_read_documents\":[\"features/6\"]}"}' ;;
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

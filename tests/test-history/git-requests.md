# Vibe 프로젝트의 로컬 Git 이력

2026-12-10 KST · macOS arm64. 배포 바이너리, Git 저장소 처리, 독립 검증을 세 에이전트가 맡았다. 통합 담당은 프로젝트별 요청 처리와 앱 재시작 복구를 연결하고 최종 빌드 및 서비스 검증 결과를 대조했다.

- [내장 Git 배포 검증](git-binary.md)에는 공식 소스 검증, 첫 빌드 실패와 수정, 설치 패키지에서 추출한 앱의 서명·재배치·가짜 시스템 Git 환경 시험이 있다.
- [Git 엔진 검증](git-engine.md)에는 변경·삭제·빈 커밋, 다른 브랜치·스테이징 상태 보존과 인덱스 저장 중단 복구 시험이 있다.
- [서비스 통합 검증](git-integration.md)에는 동시 요청과 재전송, 일반·모든 권한 채팅, 문서 저장과 앱 종료 직후의 복구 시험이 있다.

| 명령 또는 검증 | 최종 결과 |
| --- | --- |
| `cargo test --locked --offline` | 단위 22건, 서비스 9건 통과 |
| `cargo test --locked --offline --test service -- --include-ignored --test-threads=1` | 서비스 13건 통과. 실제 macOS WebKit의 설정·삭제·채팅·문서 작업 4건 포함 |
| `cargo test --locked --offline agent::tests::installed_cli_wire -- --ignored --exact` | 로컬 모델 대역으로 설치된 Claude Code, Gemini CLI, Codex CLI가 각각 두 차례 요청 완료 |
| `git_history::new_main_records_each_request_and_replays_chat_and_document_once` 확장 후 재실행 | 재시작 후 같은 실행 요청으로 접속 가능한 새 미리보기 URL 반환, 커밋 수 유지. 다음 빌드 실패가 독립 커밋으로 기록됨 |
| `cargo fmt --all -- --check`, `cargo clippy --locked --offline --all-targets -- -D warnings`, `git diff --check` | 통과 |
| Apple Silicon 설치본 | 내장 Git 2.56.1로 생성·채팅·재전송 확인. 최종 파일 SHA-256은 `8165bc0cfe5a27d559473cf0fa1248e30fc7376954d98111e51bce872844fe58` |

작업 폴더에 사용자가 저장한 변경도 커밋 시점의 스냅샷에 포함된다. 이력 저장이 실패하면 다음 프로젝트 작업에서 다시 기록하며, 그 사이 외부에서 바뀐 파일은 복구 시점의 내용으로 기록된다.

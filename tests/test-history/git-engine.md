# 프로젝트 Git 기록 엔진 검증

2026-12-10 15:16 KST, macOS arm64에서 Rust 1.99.1과 Vibe 동봉 Git 2.56.1로 실행했다. 각 시험은 별도의 임시 프로젝트에서 실제 Git 커밋, 트리, 인덱스와 브랜치를 읽어 결과를 확인한다.

```sh
cargo test --offline --locked --bin vibe history::tests
```

| 시험 | 확인한 결과 |
| --- | --- |
| `snapshots_capture_sources_deletions_and_empty_requests` | 한국어 문서, 줄바꿈이 든 파일명, 숨김 파일, 삭제·이름 변경을 기록했다. 의존성, 빌드 결과, 자격 증명과 프로젝트가 무시한 파일을 제외했다. 변경 없는 새 요청은 별도 커밋을 만들었고, 이전 요청을 재시도한 뒤에도 총 커밋은 3개였다. |
| `staged_and_in_progress_or_non_main_projects_are_preserved` | 기존 main 연결 시 커밋을 추가하지 않았다. 스테이징한 내용과 작업 파일의 내용이 서로 다른 경우 두 버전을 보존했다. 다른 브랜치와 병합 중 상태에서 작업을 거부하고 기존 브랜치 참조를 보존했다. |
| `nested_project_is_independent_and_linked_git_is_rejected` | 상위 저장소 안의 독립 프로젝트를 초기화해도 상위 main은 움직이지 않았다. 상위 프로젝트의 기록에서도 중첩 저장소를 제외했다. 외부 저장소를 가리키는 .git 파일과 심볼릭 링크는 거부했다. |
| `user_hooks_and_filters_cannot_execute_and_concurrent_retries_commit_once` | 외부 필터가 설정된 저장소는 사전 검증에서 중단했다. 사용자 훅과 커밋 서명 설정이 있어도 내장 작성자 정보로 기록했다. 네 스레드가 같은 요청을 동시에 저장한 뒤 새 커밋은 하나였다. |
| `interrupted_index_publication_recovers_and_foreign_locks_survive` | main 갱신과 인덱스 발행 사이에서 저장을 중단한 다음 같은 요청을 재실행했다. 기존 커밋을 찾아 인덱스를 복구했다. 갱신 전 중단한 자체 잠금을 정리했고, 다른 Git 작업의 잠금은 그대로 보존했다. |
| `checkout_before_index_lock_is_revalidated` | 사전 검증 직후 Git에서 다른 브랜치로 전환하고 커밋을 시도했다. 인덱스를 잠근 뒤 현재 브랜치를 다시 확인했고 main과 작업 브랜치를 모두 보존했다. |

6개 시험이 모두 통과했다. 각 요청의 스냅샷에는 작업 시점의 프로젝트 소스와 문서가 들어간다. 기존에 추적한 자격 증명은 과거 버전에 그대로 남으며, Vibe는 해당 파일의 변경 내용을 새로 수집하지 않는다.

# 프로젝트 공통 참조 자료 검증

2026-12-14 KST, macOS 27.2.1 arm64, Rust 1.99.1, 동봉 Git 2.56.1. 기준은 main `ab32f8a` 및 이번 요청의 작업 트리다. 과거 [Git 엔진](git-engine.md)·[요청 및 복구](git-requests.md)·[통합](git-integration.md)에서 빈 커밋, 실패, 외부 변경까지 기록된 점과 [RWS-06](rust-workspace-site.md)의 파일 경계 검사를 반영했다. 기존 이력에는 여섯 경로의 공통 전달 범위를 검사한 실행은 없었다.

- 책임 범위는 workspace의 저장된 기록, history의 읽기 전용 Git 정보, context의 요청별 자료 구성, agent의 제한된 조회, turns의 응답 적용이다. 저장 형식과 API는 유지한다.
- 실제 로컬 서비스와 임시 프로젝트를 사용한다. 모델 응답만 격리된 CLI로 대체해 원격 전송 없이 호출 내용을 판정한다. 임시 원문은 실행 종료 후 폐기한다. 외부 모델의 판단 품질이나 공식 도구 다운로드는 검증 대상에서 제외했다.

| ID | 시각 | 실행과 결과 |
| --- | --- | --- |
| PC01 | 16:34:19–16:35:58 | 동봉 Git 임시 저장소로 16:34:19 일반 로그, 16:34:39 병합, 16:35:45 같은 시각 순서, 16:35:58 무시 규칙을 각각 확인했다. 정리 명령이 든 첫 셸 스크립트는 실행 전 차단되어 Python TemporaryDirectory로 대체했다. `git log --format=%x00%H%x09%cI%x09%s -z --name-only --root --diff-merges=first-parent refs/heads/main --`에 --date-order를 추가하고 `ls-files --cached --others --exclude-standard`에서 추적 후 무시한 파일도 빼야 했다. |
| PC02 | 16:35:17, 16:35:34, 16:36:31, 16:37:02 | 각 시점의 CLI 대역과 서비스 테스트에 `/bin/sh -n tests/fixtures/context-claude.sh` 및 `rustfmt --edition 2021 --check tests/cases/project_context.rs` 모두 통과했다. 순서대로 첫 구현, 모든 권한 직접 읽기, 검색 2건 추가, 무시 파일 추가 시점이다. |
| PC03 | 16:35:33–16:35:34 | `cargo test --offline --locked --bin vibe history::tests::context -- --nocapture` 2건 중 1건 실패. 같은 커밋 시각에 부모가 먼저 나온 문제를 PC01에 따라 수정했다. |
| PC04 | 16:35:37–16:35:44 | 기존 요청 조립으로 `cargo test --locked --offline --test service project_context:: -- --nocapture` 1건 실패. [통합 테스트](../cases/project_context.rs)에서 채팅 3종과 문서 3종에 걸쳐 오래된 대화, 5 KB 문서 끝, 문서 요청, Git 제목·삭제 경로 등 56개 확인 지점이 빠졌다. 프로젝트 분리, .env 제외, 모든 권한 파일 접근은 정상이다. |
| PC05 | 16:36:27–16:36:28 | PC03 재시도. 병렬 변경 도중 기존 turns에서 document_types 재노출을 참조해 E0425로 빌드 중단. 통합 후 재검증한다. |
| PC06 | 16:36:49–16:36:50, 16:37:54–16:37:55 | history 및 git_binary와 Cargo 의존성을 임시 `rustc --edition 2021 --test`로 빌드하고 `history::tests --nocapture` 각각 9/9 통과. 두 번째에는 중첩 저장소 보호 추가 후 rustfmt 및 선택 파일 git diff --check도 통과했다. |
| PC07 | 16:37:29, 16:37:57 | 동봉 Git init, fast-import, read-tree main 및 임시 bench로 커밋 1,024개와 경로 1,024개 조회, 경로 생략 표시 확인. 각각 기록+경로 약 64+31ms, 55+31ms. 단일 로컬 표본이다. |
| PC08 | 16:38:28–16:38:37 | `cargo fmt --all` 및 PC04 재실행. [서비스 테스트](../cases/project_context.rs) 3/3 통과. 여섯 경로 누락 해소, 오래된 대화 검색 후 문서 저장과 부분 원문 덮어쓰기 거부 확인. |
| PC09 | 16:39:46 | `rustfmt --edition 2021 --check tests/cases/smartmd.rs`, [생성 화면](../fixtures/create-document-browser.js) Node 비동기 함수 파싱, 해당 Rust 파일의 git diff --check 모두 통과. |
| PC10 | 16:40:14–16:40:15 | `cargo fmt --all && cargo test --locked --offline --test service -- --include-ignored` 중 context의 닫는 괄호 누락으로 형식 검사 실패. 테스트 실행 전 중단되어 PC11에서 수정 후 재시도했다. |
| PC11 | 16:40:17–16:40:36 | PC10 재실행. 서비스 18/18 통과. [WebKit 생성 시험](../cases/smartmd.rs)에서 빈 프로젝트는 CLI를 호출하지 않고, 긴 이전 채팅이 있으면 새 지시와 이전 대화가 분리됐다. |
| PC12 | 16:40:47–16:40:49 | `cargo clippy --locked --offline --all-targets -- -D warnings` 통과. |
| PC13 | 16:41:26–16:41:30 | `cargo fmt --all && cargo test --locked --offline --bin vibe` 29건 통과, 4건 기본 제외. PC03·PC05의 Git 검사와 [대용량 한글, 제어 문자, 검색·순서·권한](../../src/context/tests.rs) 검사 통과. 실제 CLI 시험은 PC14로 분리했다. |
| PC14 | 16:41:44–16:42:19 | [AG-06](go-agent.md)을 참고해 `cargo test --locked --offline --bin vibe agent::tests::installed_cli_wire -- --exact --ignored --nocapture` 실행. 임시 홈·합성 키·루프백 모델로 Claude, Gemini 통과. Codex CLI 0.177.4에서 `unexpected tool message_user`로 실패. |
| PC15 | 16:42:14–16:42:23 | PC08 재실행, 4/4 통과. 원문 일곱 구간 전달 후에만 교체, 소스만 있는 프로젝트 생성, 충돌 초안 제외, 잘못된 JSON·경로 거부, 중첩 저장소 쓰기 거부 확인. |
| PC16 | 16:42:25–16:42:32 | `codex --version`과 `codex features list` 확인. Codex 전용 로컬 진단의 첫 셸 명령은 here-document 종결부 구문 오류로 실행 전 중단. |
| PC17 | 16:42:32–16:42:35 | [CLI 대역](../../src/agent/wire_fixture.py)의 임시 진단에서 Codex만 실행하고 예상 밖 도구의 선언을 확인했다. message_user는 기존에 허용한 질문 함수 request_user_input 하나만 담고 있었다. 원래 도구 제한은 유지하고 이 단일 함수 포장 형식만 허용했다. |
| PC18 | 16:42:51–16:43:06 | `cargo fmt --all` 후 PC14 재실행. 실제 설치된 세 CLI가 각각 스킬 가이드 → 프로젝트 검색 → 구간 원문 → 최종 응답 네 번의 호출을 정확히 수행했다. Claude의 임시 프로젝트 명령·백그라운드 완료 시험도 통과했다. |
| PC19 | 16:43:45–16:43:46 | `cargo fmt --all --check`, `cargo clippy --locked --offline --all-targets -- -D warnings`, `node --check`로 web/workspace.js와 web/projects.js, `/bin/sh -n`으로 두 CLI 셸 대역, `git diff --check` 통과. |
| PC20 | 16:43:46–16:43:59 | `cargo test --locked --offline --bin vibe && cargo test --locked --offline --test service -- --include-ignored` 단위 29건, 서비스 19건 모두 통과. 기본 제외 4건 중 실제 CLI 전송과 자식 클라이언트는 PC18에서 별도 실행했다. 기존 Go 실행 파일 이관과 공식 Node 다운로드 2건은 범위 밖이다. |
| PC21 | 16:44:27 | 최종 git diff --check와 Python을 통한 신규 파일 8개 줄 끝 공백·개행, 이력 링크와 실행 ID 연속성 검사 통과. |

## 설계 판단과 독립 검토

전체 이력을 매번 전송하면 길이에 따라 입력 비용과 누락 위험이 커진다. 영구 요약은 외부 편집과 충돌 복구 때 최신 상태를 반영하기 어렵다. 요청마다 저장된 현재 자료를 모으고 큰 자료에만 검색·구간 조회를 제공하기로 했다. 실행 중인 작업, 저장 실패 초안, HTTP 응답 캐시, 과거 Git 파일 원문은 자동 전송에서 제외했다. 저장 형식과 기존 개정 검사는 유지했다.

에이전트 4개가 공통 기능과 통합, Git 조회, 격리 서비스 및 WebKit 검증, 독립 반례 검토를 분담했다. 같은 기본 모델을 사용했다. 최초 설계 검토, 구현 검토, 수정 후 재검토에서 아래 결과를 확인했다.

| ID | 위치와 반례 | 판단 및 재검증 |
| --- | --- | --- |
| R1 | workspace와 turns에서 채팅 20개, 본문 2,000바이트와 문서 미리보기 4,000바이트로 과거 요구사항이 사라졌다. | 필수. 방별 기록과 상태가 있는 개정 이력을 모으고 같은 프로젝트 안에서 검색하도록 했다. PC04 실패 후 PC08·PC20 통과. |
| R2 | web/workspace.js가 마지막으로 연 채팅방에서 과거 사용자 입력을 잘라 새 지시로 사용했다. | 필수. 생성 요청과 근거를 분리하고 빈 프로젝트 및 소스만 있는 프로젝트를 구분했다. PC11·PC15·PC20 통과. |
| R3 | agent에서 코드 펜스로 감싼 조회나 잘못된 JSON이 문서 전체로 저장될 수 있었다. 가이드 조회까지 합산하면 원문을 읽을 기회도 부족했다. | 필수. 조회 형식 검증 및 조회 횟수 분리. PC13·PC15·PC18 통과. |
| R4 | context와 site에서 파일의 일부만 봤거나 다른 Git 저장소 경로에 새 파일을 만들 때 프로젝트 경계가 약해졌다. | 필수. Git 허용 목록, 모든 구간 전달 확인, 상위 폴더 검사 및 원래 스냅샷 충돌 검사를 적용했다. PC06·PC15·PC20 통과. |
| R5 | 긴 최신 답변, 페이지 경계의 한글, 같은 문서의 반복 일치와 과도한 색인 크기 때문에 필요한 원문에 접근하기 어려웠다. | 권장. 최근 항목에 원문 위치와 발췌를 남기고 구간마다 검색하며 첫 전달 크기를 제한했다. PC13·PC20 통과. |

[제품 안내](../../README.md#에이전트가-참고하는-자료)에 자료별 범위와 한도를 기록했다. 검증한 것은 자료를 조회하고 전달하고 저장하는 동작이다. 실제 원격 모델이 어떤 근거를 선택할지, 프로젝트의 모든 기록을 한 번에 검토할지는 보장하지 않는다. 이력 자체에는 원문 자격 증명이나 사용자 데이터가 없다.

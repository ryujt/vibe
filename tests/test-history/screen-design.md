# 화면 설계와 설계 요청의 관련 자료 검증

2026-12-28 KST, macOS. [PC18–20](project-context.md)의 자료 조회·격리와 [SM-WK-04](smartmd-webkit.md)의 WebKit 문서 표시를 회귀 범위에 넣었다. 화면별 편집은 첫 검증이다. 임시 프로젝트와 실제 Vibe 서비스, 번들 Git, WKWebView를 사용했다. 생성 결과는 시험 CLI로 고정하고 실제 요청과 저장 파일을 검사했다. 원격 모델의 답변 품질과 설치 패키지는 범위 밖이다.

| ID | 시각 | 실행과 결과 |
| --- | --- | --- |
| SD01 | 21:02:51–58 | 서비스의 설계 목록과 문서 생성·저장 시험 1건 통과. 기존 문서 위치와 화면 설계 추가 확인. |
| SD02 | 21:03:51–59 | [화면 WebKit 시험](../fixtures/screens-browser.js) 1건 통과. 선택, 입력 초안 분리, 미리보기 위치와 편집 결과를 검사했다. |
| SD03 | 21:04:22–26 | 서비스와 WebKit의 `screen_` 2건 통과. WKWebView의 본문 검색으로 변경 문구를 확인했다. 잘린 응답·중복 이름·오래된 개정 거부와 격리 정책도 확인했다. |
| SD04 | 21:05:01–18 | `cargo clippy --locked --offline --all-targets -- -D warnings` 통과. |
| SD05 | 21:06:59–21:07:08 | 설계 공통 경로에 참조 수집을 연결한 후 SD03 재실행 2건 통과. |
| SD06 | 21:07:30–36 | `cargo test --locked --offline --test service design_ -- --include-ignored` 5건 통과. 빈 프로젝트 생성, 화면 추가, 좁은 창, 편집과 [관련 자료 전달](../cases/project_context.rs)을 검사했다. |
| SD07 | 21:08:10–26 | `cargo test --locked --offline` 단위 29건, 서비스 15건과 SD04 통과. 기본 제외 11건은 별도 시험 대상이다. 검색어 없는 생성·일반 업데이트와 개별 수정의 자료 전달, Git 무시 경로·숨김 파일·심볼릭 링크 제외를 확인했다. |
| SD08 | 21:08:18–35 | `cargo test --locked --offline --bin vibe installed_cli_wire -- --ignored` 통과. Claude·Gemini·Codex CLI가 로컬 시험 서버와 가이드 조회·검색·원문 조회·응답을 완료했다. |
| SD09 | 21:08:26–39 | 서비스의 WebKit 별도 시험 6건 통과, 1건 실패. 기존 SmartMD 시험이 설계 메뉴 5개만 예상했다. |
| SD10 | 21:08:58–21:09:01 | [기대 목록](../fixtures/smartmd-browser.js)에 여섯 번째 화면 설계를 추가하고 `chat_and_documents_render_in_webkit` 재실행 통과. |
| SD11 | 21:09:39–21:10:04 | 다른 화면을 이름으로 참조하는 수정과 복수 HTML 문서 응답 거부를 추가했다. SD04, `cargo fmt --check`, 변경한 웹 모듈 3개의 Node 구문 검사, `git diff --check` 통과. `cargo test --locked --offline --bin vibe` 단위 29건과 `cargo test --locked --offline --test service -- --include-ignored` 서비스 22건 모두 통과. WebKit 7건을 포함한다. 별도 CLI 검사는 SD08에서 실행했다. 이번 변경과 무관한 이전 Go 데이터 이관과 공식 Node 다운로드 시험은 실행하지 않았다. |

## 번호가 있는 개별 HTML 파일과 사이드바

같은 날 KST, macOS. SD11의 문서 개정·WebKit 렌더링과 요청별 참조를 회귀 범위로 유지하고 실제 파일 이름·내용·수정 시각 및 기존 Markdown 보존을 추가 검사했다. 시험 CLI의 결과를 로컬 앱에서 저장하고 렌더링했다.

| ID | 시각 | 실행과 결과 |
| --- | --- | --- |
| SF01 | 21:23:51–53 | `screen_edits_are_scoped_and_revision_checked` 컴파일 실패. 기존 문서의 화면 이름을 빌린 상태로 응답 객체를 변경했다. |
| SF02 | 21:23:59–21:24:07 | 소유한 파일 목록으로 변환 여부를 판단하도록 수정 후 SF01 통과. |
| SF03 | 21:25:09–17 | 파일별 원문 저장 경로를 연결하고 SF01 재실행 통과. |
| SF04 | 21:25:35–47 | 서비스 `design_ -- --include-ignored` 5건 및 Clippy 통과. WebKit에서 사이드바, 파일 선택, 개별 입력 초안, 직접 작성과 수정, 기존 문서 변환 및 다른 문서에서 화면 열기를 검사했다. |
| SF05 | 21:26:35–46 | 서비스 `screen_ -- --include-ignored` 3건 통과. 02·10·100의 숫자 순서와 101 추가, 한글 파일명, 외부 변경 감지, 링크 제외 확인. |
| SF06 | 21:27:23–28 | `numbered_screen_creation` 단위 시험 실패. 관리 대상이 아닌 파일이 있는 기존 폴더에서 일괄 생성 시 폴더 교체를 시도해 저장이 차단됐다. |
| SF07 | 21:27:47–49 | 기존 폴더에 새 파일만 추가하고 충돌 시 이번에 연결한 파일만 회수하도록 수정한 뒤 SF06 통과. |
| SF08 | 21:28:29–58 | `cargo test --locked --offline --bin vibe` 단위 30건 통과, SD11과 동일한 별도 시험 4건 제외. `cargo test --locked --offline --test service -- --include-ignored` 서비스 23건 통과(WebKit 7건 포함). 외부에서 작성 중인 파일이 있어도 다른 화면 파일을 수정할 수 있었다. `cargo clippy --locked --offline --all-targets -- -D warnings`, `cargo fmt --check`, 변경한 웹 모듈 3개의 Node 구문 검사와 `git diff --check`도 통과했다. |

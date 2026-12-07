# SmartMD 네이티브 WebKit 회귀 검증

macOS arm64에서 Rust 서비스의 임시 프로젝트와 합성 CLI를 사용했다. 기존 `rust-desktop.md`의 WKWebView 인증 경로를 이용해 실제 앱 HTTP·쿠키·CSP·번들 JavaScript를 거친다. 모델 서비스와 외부 호스팅은 사용하지 않는다.

| 실행 ID | 시각 (2026-12-07 KST) | 범위와 결과 |
| --- | --- | --- |
| SM-WK-01 | 21:19 | 이전 채팅 표시 경로에서 네이티브 WebKit 회귀를 먼저 실행했다. 대화 내용에 Markdown 헤더와 front matter가 원문으로 보였고 SmartMD DOM이 없어 검사가 실패했다. 인증·프로젝트 등록·대화·문서 저장과 WKWebView 로드는 성공했다. |
| SM-WK-02 | 21:20 | 테스트 서비스 공통 초기화를 바꾼 뒤 기존 HTTP 회귀 테스트가 통과했다. 앱 실행부터 HTML 미리보기·재시작 복원까지 확인했다. |
| SM-WK-03 | 21:21 | SmartMD가 연결된 Rust 앱에서 WebKit 검사가 3.14초에 통과했다. 사용자 메시지와 답변·설계 문서에 대한 Markdown, 메타데이터·콜아웃·캡션, 고급 표, 로컬 이미지와 다섯 펜스 유형, 중첩 펜스 원문을 확인했다. 기존 문서의 저장 바이트와 SmartMD 원문도 그대로였다. |
| SM-WK-04 | 21:22 | `cargo test --locked --offline --test service chat_and_documents_render_in_webkit -- --ignored --nocapture` 통과(2.48초). chat·document의 열 개 다이어그램에 실제 크기와 보이는 텍스트가 있었다. 두 이미지의 API 경로와 원본 너비(11px·17px), 표 헤더 치환·너비 40%·오른쪽 정렬, 다이어그램 프레임의 분리된 출처, 프로젝트 밖 이미지 차단, 위험 HTML·URL 제거를 확인했다. |

실행은 macOS 그래픽 세션과 Xcode 명령줄 도구가 필요하다. 설치 PKG와 다른 OS의 브라우저는 이 테스트의 대상 밖이다.

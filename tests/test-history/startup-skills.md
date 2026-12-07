# 시작 화면과 이전 스킬 자동 갱신

2026-12-07 KST, macOS arm64. `rust-desktop.md`와 `smartmd-webkit.md`에서 검증한 임시 Rust 서버, 일회용 접속 쿠키 및 실제 WKWebView를 사용했다. 앱 데이터와 CLI는 각 테스트의 임시 폴더에 두었다.

| 실행 ID | 시각 | 범위와 결과 |
| --- | --- | --- |
| START-01 | 21:25 | 선택 조회와 이전 설치 갱신 HTTP 경로가 통과했다. 최초 설치에서도 프로젝트가 열릴 것으로 설정한 첫 WebKit 기대값은 실패했다. 실제 화면과 확인된 요구는 선택 기록이 없는 최초 실행에서 CLI를 확인하고 설정을 여는 것이다. |
| START-02 | 21:26 | `cargo test --locked --offline --test service startup:: -- --include-ignored --nocapture`에서 2건 통과(2.63초). 실제 WebKit에서 최초 실행은 설정과 CLI 확인, 선택 기록이 있는 상태에서 실행 파일을 제거한 경우와 스킬이 이전 버전인 경우는 CLI 확인 없이 프로젝트 목록을 열었다. 기존 프로젝트와 설정 접근 링크도 확인했다. |
| START-03 | 21:26 | `cargo test --locked --offline --test service -- --include-ignored --nocapture`에서 4건 통과(2.72초). Rust HTTP 테스트는 설치 전 선택 조회의 null, 설치 후 선택한 ID와 이름, 상태 조회 없이 첫 채팅 호출로 설치 갱신, 별도 상태 조회로 갱신을 확인했다. 이전 설치는 이전 스킬 본문과 그 SHA-256을 담은 목록으로 구성했다. 재시작과 재확인 뒤 정상 세대명, 목록과 영수증의 inode·수정 시각이 유지됐다. 공통 WebKit 도구를 사용한 기존 SmartMD와 빌드·실행 테스트, rustfmt 검사도 통과했다. |

모델 응답은 임시 CLI 대역이 반환했다. 운영 계정 로그인이나 외부 모델 호출은 수행하지 않았다.

# Rust 프로젝트 저장·빌드·실행 검증

기준은 Go 구현 3c725e5 위의 Rust 전환 작업 트리, macOS arm64, Rust 1.99.1이다. 이전 검증은 [Go 프로젝트 저장소](go-workspace.md)와 [Go 빌드·실행](go-site.md)에 있다.

| 실행 | 시간 (2026-12-07 KST) | 재현과 결과 |
| --- | --- | --- |
| RWS-01 | 21:05–21:06 | `cargo check --offline`, `cargo test --offline --no-run` 통과. 실제 제품 모듈이 연결된 테스트 실행 파일을 빌드했다. |
| RWS-02 | 21:06–21:07 | 테스트 실행 파일의 `workspace::tests` 2건 통과. 같은 요청을 8개 스레드에서 동시에 기록했을 때 메시지가 두 개였고 재연결은 원래 디렉터리 지문이 일치할 때 성공했다. 외부 문서 편집, 개정 충돌, 저장 중단과 경로 링크를 확인했다. |
| RWS-03 | 21:07 | `site::tests::model_edit_writes_recover_with_receipt`와 `site::tests::preview_checks_live_source_artifact_and_profile` 통과. 실제 파일의 변경·복원, 외부 형식의 작업 일지 해석, 실행 URL 재사용과 HTTP 본문, 소스·산출물·프로필 변화에 따른 실행 거부를 확인했다. |
| RWS-04 | 21:04–21:07 | 기존 Go 바이너리를 격리된 앱 데이터로 실행해 한국어 프로젝트와 요구사항을 등록하고 정적 HTML 빌드를 완료했다. Go 프로세스를 종료한 뒤 `VIBE_GO_FIXTURE=<시험 폴더> <테스트 실행 파일> --ignored real_go_catalog_and_receipt` 통과. Rust가 실제 Go 카탈로그와 폴더 식별자·해시·영수증을 읽고 이전 산출물을 HTTP로 제공했다. |
| RWS-05 | 21:07–21:07:22 | `env PATH=/dev/null <테스트 실행 파일> --ignored official_node_download_and_resume`. 승인 거절·재전송, 설치 중단 후 재확인 및 새 승인, 공식 macOS arm64 Node.js 설치·문법 검사·원 빌드 재개·웹 실행까지 9.46초에 통과했다. 재확인 시 설치기는 호출되지 않았고, 새 승인 뒤 앱 전용 임시 디렉터리에서 버전 v24.23.0을 직접 탐지했다. |
| RWS-06 | 21:07–21:09:14 | 최초 Clippy 실행의 경고 2건을 수정하고 `cargo clippy --offline --all-targets -- -D warnings` 통과. 새 폴더의 권한, 프로젝트 내부 상대 문서 링크, 같은 내용을 가진 대체 폴더에 대한 파일 쓰기 거부를 보강했다. 마지막 `cargo test --offline -- --skip real_go_catalog_and_receipt --skip official_node_download_and_resume`에서 단위 10건과 실제 서버 통합 1건이 통과했다. 선택형 CLI 시험 2건은 별도 실행 대상이다. 필터로 제외한 마이그레이션·다운로드 사례는 RWS-04·05에서 실제 연결을 확인했다. |

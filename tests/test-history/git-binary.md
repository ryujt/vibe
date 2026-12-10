# 내장 Git 빌드와 배포 검증

2026-12-10 KST · macOS arm64 · 26f8e9e 기반 작업 트리. 이전 [macOS 배포 검증](rust-desktop.md)의 실제 패키지 추출·서명 검사를 적용했다. 내장 Git을 검사한 종전 이력은 없었다.

| 실행 ID | 시각 (KST) | 검사와 결과 |
| --- | --- | --- |
| GIT-SOURCE | 15:10 | kernel.org의 Git 2.56.1 배포 파일을 가져와 공식 sha256sums.asc의 SHA-256과 일치함을 확인했다. |
| GIT-DEBUG-1 | 15:12 | 첫 `cargo build --locked` 실패. Cargo의 PROFILE=debug를 upstream make가 -fprofile-use로 해석해 default.profdata를 찾지 못했다. Git 빌드에서 PROFILE 값을 비우고 재검증했다. |
| GIT-DEBUG-2 | 15:12 | `cargo build --locked` 성공. 격리된 HOME과 존재하지 않는 PATH로 Cargo 출력의 Git에서 init, add, 커밋 두 개, diff, log, gc, reset, 한글 경로 복제, fsck가 성공했다. reset 전후 파일 본문과 clone한 HEAD를 대조했다. |
| GIT-PKG-1 | 15:12–15:13 | `./scripts/package-macos.sh`로 arm64 PKG를 생성하고 pkgutil --expand-full로 추출한 뒤 한글과 공백이 있는 경로로 앱을 이동했다. 앱·Git 모두 codesign --verify --strict(앱은 --deep) 통과. 소스 SHA-256, COPYING, build.py 일치. otool -L 결과 시스템 라이브러리만 있었고 otool -l 최소 OS는 12.0이었다. 이동한 앱의 Git으로 GIT-DEBUG-2를 반복해 통과했다. 첫 검사용 셸 정리 명령은 실행 전 차단되어 Python TemporaryDirectory로 재실행했다. 이 시점의 소스 스냅샷은 이력 기능 통합 전이다. |
| GIT-METADATA | 15:13 | Cargo JSON에서 VIBE_BUNDLED_GIT 절대 경로를 확인했다. 동시 개발 중 history 모듈 파일이 아직 없어 해당 cargo build의 Rust 컴파일은 실패했다. Git 경로 검사는 통과했다. |
| GIT-INTEL | 15:13 | clang -target x86_64-apple-macos12로 같은 Git 소스를 빌드했다. lipo에서 x86_64를 확인하고 Apple Silicon의 x86_64 실행 환경에서 GIT-DEBUG-2 절차를 통과했다. Intel 하드웨어에서의 앱 설치는 검사하지 않았다. |
| GIT-SHA | 15:13 | 임시 복사본의 아카이브를 다른 바이트로 바꿨을 때 build.py가 압축 해제 전 Invalid SHA-256으로 종료했다. rustfmt와 git diff --check 통과. |
| GIT-CACHE | 15:15 | macOS 기본 Python 3.9.6으로 동일한 x86_64 빌드를 반복했다. make가 C 객체를 재컴파일하지 않았으며, 이미 실행 중인 cat-file 프로세스에 응답을 받고 원자 교체된 새 Git도 실행했다. 배포 앱 API 검증용 드라이버의 Python 구문 검사를 통과했다. |
| GIT-PKG-2 | 15:16 | 통합된 코드와 로컬 dylib 차단 규칙으로 arm64 PKG를 재생성했다. GIT-PKG-1의 서명·소스·이동 경로·의존성과 기능 검사를 다시 통과했다. 이동한 앱을 임시 HOME과 가짜 CLI만 포함된 PATH에서 --headless로 실행했다. 인증된 API로 만든 프로젝트의 main에 최초 커밋 한 개가 있었다. 모든 권한 채팅의 CLI 대역이 command -v git으로 앱 안의 Helpers/git을 찾고 git --version 결과를 프로젝트 파일에 썼다. Vibe가 해당 파일의 git version 2.56.1을 두 번째 커밋으로 저장했다. 같은 요청을 재전송해 응답과 커밋 수가 유지됐다. PATH에 둔 호출 감시용 가짜 git은 실행되지 않았다. |
| GIT-PKG-FINAL | 15:18 | 최종 통합 소스에서 arm64 PKG(14,615,416바이트)를 새로 생성했다. SHA-256은 `8165bc0cfe5a27d559473cf0fa1248e30fc7376954d98111e51bce872844fe58`이다. PKG를 풀어 앱 이동 후 엄격한 서명, OS 최소 버전·의존성, 소스·라이선스, 격리된 로컬 Git 작업을 재검증했다. GIT-PKG-2의 실제 headless API·CLI·중복 요청 시나리오도 통과했다. |

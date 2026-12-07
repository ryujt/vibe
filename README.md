# Vibe

Vibe는 설치된 Claude Code, Codex CLI 또는 Gemini CLI를 사용해 대화로 정적 웹 앱을 만들고 실행하는 Rust 기반 macOS 메뉴 막대 앱입니다. 상단의 Vibe 아이콘을 클릭해 **작업 공간 열기**, **프로젝트 목록**, **설정…**, **Vibe 종료**를 선택할 수 있습니다. 대화와 문서 편집은 앱 전용 창에서 진행하고, 생성한 웹 앱의 미리보기는 기본 브라우저에서 엽니다.

## macOS 설치본 만들기

Rust 1.90 이상과 Cargo, Python 3, Xcode Command Line Tools와 `project-guides` 작업 폴더가 필요합니다.

```sh
./scripts/package-macos.sh
```

패키징 스크립트는 상위 디렉터리에서 `project-guides`를 찾습니다. 다른 위치에 있으면 `VIBE_PROJECT_GUIDES=/path/to/project-guides ./scripts/package-macos.sh`로 지정하세요. **빌드할 때마다 원본 작업 폴더의 설치기로 스킬을 새로 추출**합니다. 커밋하기 전의 가이드 수정도 반영되며, 원본을 찾지 못하면 빌드를 중단합니다.

현재 Mac의 아키텍처에 맞는 `dist/Vibe-macOS-arm64.pkg` 또는 `dist/Vibe-macOS-x86_64.pkg`가 생성됩니다. 패키지를 열어 설치한 뒤 응용 프로그램의 **Vibe**를 실행하세요. 실행 직후에는 메뉴 막대에 Vibe 아이콘이 나타납니다. 창을 닫아도 앱은 계속 실행되며, 아이콘을 눌러 작업을 이어갈 수 있습니다. 로컬 빌드는 앱에 ad-hoc 서명을 적용합니다. 외부 배포용 Developer ID 서명과 Apple 공증은 별도입니다.

## 처음 사용하기

1. 지원 CLI 하나를 설치하고 제공자 계정에 로그인합니다. 설정에서 저장 폴더와 에이전트를 선택한 뒤 **스킬 설치**를 누릅니다. Vibe는 앱 데이터 폴더에 `project-guides`와 `vibe-workflow` 두 개를 설치하고 각 파일의 해시를 확인합니다.
2. **프로젝트 보기 → 새 프로젝트 만들기**에서 이름을 입력합니다. 기본 위치는 `~/Documents/Vibe/Projects`이며, 실제 폴더 이름은 프로젝트마다 발급되는 UUID입니다. 기존 프로젝트 폴더도 연결할 수 있습니다.
3. 새 채팅에 만들 웹 앱을 설명합니다. Vibe는 선택한 모델 서비스에 요청과 관련 대화·문서·웹 소스 내용을 전달합니다. 에이전트의 HTML·CSS·JavaScript 변경안을 확인하고 프로젝트에 저장하며, 완료된 답변에 변경 파일 목록을 표시합니다.
4. 사이드바에서 요구사항·사용자 흐름·시스템 설계를 열어 생성하거나 수정합니다. 문서 파일은 프로젝트의 `docs/`에 저장됩니다.
5. **빌드하기**를 누른 뒤 목록에서 **실행**을 누릅니다. 지원하는 실행 형식은 프로젝트 루트의 `index.html`을 진입점으로 하는 정적 웹 앱입니다. 외부 JavaScript 파일은 Node.js 22 이상으로 구문을 검사합니다. 지원하는 macOS에서 Node.js가 없으면 설치할 버전과 위치를 확인하고 승인할 수 있습니다. 미리보기는 검증된 산출물을 별도 루프백 주소에서 제공합니다.

## 소스에서 실행하고 검증하기

```sh
./scripts/run.sh
cargo test --locked
cargo clippy --locked --all-targets
```

`scripts/run.sh`는 Rust 바이너리를 빌드한 뒤 실행합니다. UI 없이 검증할 때는 `./scripts/run.sh --headless --data /path/to/data`를 실행하고 출력된 일회용 주소로 접속하세요. 기본 데이터 위치는 `~/Library/Application Support/Vibe`이며 이전 버전의 프로젝트 목록, 대화, 문서와 스킬 설치 기록을 이어서 사용합니다. 개발 실행에는 저장소에 포함된 스킬 스냅샷을 사용합니다. 개발용 스냅샷도 갱신하려면 `python3 scripts/sync-skills.py /path/to/project-guides`를 실행하세요.

[설계 본문](docs/design/20261207-145807/to-be/system-design-to-be.md) · [상태별 인수 기준](docs/design/20261207-145807/to-be/scenario-state-analysis.md) · [검증 이력](tests/test-history/)

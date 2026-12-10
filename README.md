# Vibe

Vibe는 설치된 Claude Code, Codex CLI 또는 Gemini CLI를 사용해 대화로 정적 웹 앱이나 Node.js·React 프로젝트를 만드는 Rust 기반 macOS 데스크톱 앱입니다. 실행하면 작업 창이 열립니다. 같은 창에서 프로젝트를 선택하고, 설정을 바꾸고, 대화와 문서를 편집하고, 빌드한 웹 앱을 미리 볼 수 있습니다.

## macOS 설치본 만들기

Rust 1.90 이상과 Cargo, Python 3, Xcode Command Line Tools와 `project-guides` 작업 폴더가 필요합니다.

```sh
./scripts/package-macos.sh
```

패키징 스크립트는 상위 디렉터리에서 `project-guides`를 찾습니다. 다른 위치에 있으면 `VIBE_PROJECT_GUIDES=/path/to/project-guides ./scripts/package-macos.sh`로 지정하세요. **빌드할 때마다 원본 작업 폴더의 설치기로 스킬을 새로 추출**합니다. 이때 원본 설치기의 `--smartmd` 옵션으로 앱 전용 스킬을 생성합니다. 커밋하기 전의 가이드 수정도 반영되며, 원본을 찾지 못하면 빌드를 중단합니다.

현재 Mac의 아키텍처에 맞는 `dist/Vibe-macOS-arm64.pkg` 또는 `dist/Vibe-macOS-x86_64.pkg`가 생성됩니다. 패키지를 열어 설치한 뒤 응용 프로그램의 **Vibe**를 실행하세요. 처음 실행하면 설정 화면이 열리고, 에이전트 설정을 마친 다음부터는 프로젝트 목록이 열립니다. 작업 창을 닫으면 앱이 종료됩니다. 로컬 빌드는 앱에 ad-hoc 서명을 적용합니다. 외부 배포용 Developer ID 서명과 Apple 공증은 별도입니다.

## 처음 사용하기

1. 지원 CLI 하나를 설치하고 제공자 계정에 로그인합니다. 설정에서 저장 폴더와 에이전트를 선택한 뒤 **스킬 설치**를 누릅니다. Vibe는 앱 데이터 폴더에 `project-guides`와 `vibe-workflow` 두 개를 설치하고 각 파일의 해시를 확인합니다.
2. **프로젝트 보기 → 새 프로젝트 만들기**에서 이름을 입력합니다. 기본 위치는 `~/Documents/Vibe/Projects`이며, 실제 폴더 이름은 프로젝트마다 발급되는 UUID입니다. 기존 프로젝트 폴더도 연결할 수 있습니다.
3. 새 채팅에 만들 웹 앱을 설명합니다. Vibe는 선택한 모델 서비스에 요청과 관련 대화·문서·웹 소스 내용을 전달합니다. Finder에서 파일을 채팅 입력창에 놓으면 전체 경로가 메시지에 추가됩니다. 채팅과 문서 하단 입력창에서 Enter로 전송하고 Shift+Enter로 줄을 바꿉니다. 요청 중에는 자료 조회, 에이전트 응답 수신, 파일 저장 단계를 볼 수 있습니다. 완료된 답변에는 변경 파일 목록이 표시됩니다.
4. 사이드바의 **프로젝트 설계**에서 목표, 기능 목록, 이벤트 목록, 네비게이션 다이어그램, Job Flow를 각각 생성하거나 수정합니다. 이전 버전에서 작성한 요구사항·사용자 흐름·시스템 설계는 **기존 문서**에서 열 수 있습니다. 문서 원문은 프로젝트의 `docs/`에 Markdown으로 저장됩니다. 문서와 채팅의 Markdown은 `tools.camp/cli/mdview`를 기준으로 표시합니다. 예를 들어 `navigation` 코드 블록은 화면 이동도, `state`는 상태도, `jobflow`는 작업 흐름도로 보입니다. 레이아웃, Mermaid, 표 열 너비·정렬, 강조 상자, 그림 설명도 지원합니다. 상대 이미지 경로는 문서에서는 `docs/`, 채팅에서는 프로젝트 루트를 기준으로 읽습니다.
5. **설정 → 모든 권한으로 실행**을 켜면 다음 프로젝트 채팅부터 에이전트가 프로젝트 폴더에서 현재 사용자 권한으로 직접 작업합니다. 채팅에 의존성 설치, 서버 시작 또는 테스트 실행을 요청할 수 있습니다. 초기값은 꺼짐입니다.
6. Node.js·React 프로젝트는 사이드바의 **실행 및 테스트**에서 프로젝트 폴더와 `package.json`에 정의된 npm 명령을 확인하고 터미널에서 실행합니다. 정적 웹 앱은 같은 화면에서 **빌드하기**를 누른 뒤 목록에서 **실행**을 누릅니다. 내장 미리보기는 프로젝트 루트의 `index.html`을 엽니다. 외부 JavaScript 파일은 Node.js 22 이상으로 구문을 검사합니다. 지원하는 macOS에서 Node.js가 없으면 설치할 버전과 위치를 확인하고 승인할 수 있습니다. 미리보기는 검증된 산출물을 별도 루프백 주소에서 제공합니다.

이미 설정을 마쳤다면 앱을 다시 열 때 프로젝트 목록이 먼저 표시됩니다. CLI 로그인 상태가 바뀌어도 기존 프로젝트를 열 수 있습니다. 이전에 설치한 스킬은 설정에서 상태를 확인하거나 에이전트를 사용할 때 앱이 최신 번들로 갱신합니다.

## 소스에서 실행하고 검증하기

```sh
./scripts/run.sh
cargo test --locked
cargo clippy --locked --all-targets
```

`scripts/run.sh`는 Rust 바이너리를 빌드한 뒤 실행합니다. UI 없이 검증할 때는 `./scripts/run.sh --headless --data /path/to/data`를 실행하고 출력된 일회용 주소로 접속하세요. 기본 데이터 위치는 `~/Library/Application Support/Vibe`이며 이전 버전의 프로젝트 목록, 대화, 문서와 스킬 설치 기록을 이어서 사용합니다. 개발 실행에는 저장소에 포함된 스킬 스냅샷을 사용합니다. 개발용 스냅샷도 갱신하려면 `python3 scripts/sync-skills.py /path/to/project-guides`를 실행하세요.

[설계 본문](docs/design/20261207-145807/to-be/system-design-to-be.md) · [상태별 인수 기준](docs/design/20261207-145807/to-be/scenario-state-analysis.md) · [검증 이력](tests/test-history/)

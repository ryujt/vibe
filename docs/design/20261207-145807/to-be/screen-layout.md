# 화면 배치와 장면

아래 HTML은 로컬 예시 데이터로 설계 흐름을 재현한다. 설정과 프로젝트 목록의 첫 화면은 HTML에 포함해 미리보기에서 스크립트를 불러오지 못해도 읽을 수 있다. 선택·설치 진행과 프로젝트 생성은 브라우저에서 모의 실행하며 실제 파일 생성·스킬 설치·빌드·프로그램 실행은 제품 구현 후 검증한다.

| 화면 ID | 페이지 | 제품 경로와 진입 조건 | 시나리오 | 배치와 HTML | 기준 |
| --- | --- | --- | --- | --- | --- |
| setup | 에이전트 선택 | `/setup` · 연결할 도구를 고르거나 최초 설치를 복구 | N1 | [배치](#setup) · [기본](details/screens/setup.html) | 1차 설계 |
| projects | 프로젝트 목록 | `/projects` · 매 시작 시 등록 프로젝트를 조회하고 선택·생성·실행 | N1–N3, N6 | [배치](#projects) · [기본](details/screens/projects.html) | 1차 설계 |
| chat | 프로젝트 대화 | `/projects/{id}/chats/{chatId}` · 프로젝트 선택 또는 생성 후 작업 대화 | N2–N6 | [배치](#chat) · [기본](details/screens/chat.html) | 1차 설계 |
| document | 설계 문서 | `/projects/{id}/documents/{docId}` · 사이드바 트리에서 선택한 문서 | N4, N7–N8 | [배치](#document) · [기본](details/screens/document.html) | 1차 설계 |

<a id="setup"></a>

## 에이전트 선택

```layout
Screen V Header, Setup
Header > Wordmark, SetupLabel
Setup V Title, ProjectRoot, AgentRows, SkillStatus
AgentRows V InstalledAgents, MissingAgents, SkillStatusAndInstall
```

설정에서 새 프로젝트의 저장 루트를 선택한다. macOS 기본값은 `~/Documents/Vibe/Projects`다. HTML 시안에서는 경로 선택 또는 직접 입력으로 저장 위치를 지정한다.

로컬 도구마다 설치 여부를 글자로 표시한다. 대화·파일 내용이 선택한 모델 서비스로 전달될 수 있음을 선택 전에 설명한다. 설치 여부별 소제목 아래에서 사용 가능한 도구 하나를 라디오 버튼으로 고른다. 두 목록 아래에 스킬 설치 상태와 오른쪽의 ‘스킬 설치’ 버튼을 둔다. 설치를 누르면 같은 자리에서 진행과 완료를 표시한다. 설치된 에이전트를 다시 선택하면 프로젝트 목록을 열 수 있다.

| 장면 | 진입 조건 | 표시와 다음 동작 | HTML | 근거 |
| --- | --- | --- | --- | --- |
| `choose` · 도구 선택 | 첫 실행 또는 선택 변경 | 설치된 로컬 도구만 선택할 수 있다. 내장 항목에는 준비 중 상태를 표시한다. | [열기](details/screens/setup.html#choose) | 1차 설계 |
| `all` · 세 도구 모두 설치 | 세 제공자 프로필을 모두 발견 | Claude, Codex, Gemini 중 원하는 도구를 선택한다. | [열기](details/screens/setup.html#all) | 1차 설계 |
| `unavailable` · 연결 요건 미충족 | 도구별 로그인 또는 버전 점검 실패 | 인증 필요, 호환 불가, 사용 가능을 구별한다. | [열기](details/screens/setup.html#unavailable) | 1차 설계 |
| `none` · 로컬 도구 없음 | 재탐색 결과 0개 | 세 도구 모두 미설치로 표시한다. 내장 항목은 준비 중으로 비활성화하며 로컬 CLI 설치 후 다시 확인할 수 있다. | [열기](details/screens/setup.html#none) | 1차 설계 |
| `builtin` · 내장 준비 중 | 준비 중 안내 장면 직접 열기 | 로컬 도구 선택 목록으로 돌아간다. | [열기](details/screens/setup.html#builtin) | 1차 설계 |
| `installing` · 스킬 설치 중 | 로컬 도구 선택 후 스킬 설치 | 제공 스킬 전체 설치 진행을 표시한다. | [열기](details/screens/setup.html#installing) | 1차 설계 |
| `skills` · 설치 완료 | 번들 설치 검증 성공 | 여섯 스킬 확인 후 프로젝트 목록으로 진행한다. | [열기](details/screens/setup.html#skills) | 1차 설계 |
| `skill-error` · 설치 복구 | 쓰기 권한 문제 등으로 일부 설치 실패 | 저장 위치를 확인한 후 설치 다시 시도 또는 도구 재선택. | [열기](details/screens/setup.html#skill-error) | 1차 설계 |

<a id="projects"></a>

## 프로젝트 목록

```layout
Screen V Header, ProjectArea
Header > Wordmark, ActiveAgent
ProjectArea V TitleAndCreate, Result, ProjectList
ProjectList V ProjectRows
ProjectRows > ProjectNameAndStatus, Run
```

생성 화면에는 저장 루트와 표시 이름 입력란이 있다. 내부 폴더명은 무작위 프로젝트 ID이며 목록에는 사용자가 입력한 이름만 표시한다. 이름을 누르면 프로젝트 대화로 이동한다. 실행은 각 행의 맨 끝에 있으며 옆의 상태 문구가 비활성 이유를 알려준다. 새 프로젝트의 이름 입력과 목록의 빈 상태는 같은 영역을 쓴다. 작은 화면에서도 상태 문구는 프로젝트 이름 아래에서 줄바꿈된다.

| 장면 | 진입 조건 | 표시와 다음 동작 | HTML | 근거 |
| --- | --- | --- | --- | --- |
| `list` · 등록 목록 | 정상 재시작 혹은 목록으로 복귀 | 빌드 완료와 빌드 전 프로젝트를 함께 보여준다. | [열기](details/screens/projects.html#list) | 1차 설계 |
| `empty` · 빈 목록 | 등록 프로젝트 없음 | 새 프로젝트 만들기를 첫 동작으로 표시한다. | [열기](details/screens/projects.html#empty) | 1차 설계 |
| `connect` · 기존 폴더 연결 | 빈 목록 또는 기존 목록에서 연결 선택 | OS 폴더 선택기에서 고른 대상의 읽기·쓰기 권한을 검사해 등록하고 대화를 연다. HTML은 예시 폴더로 선택기의 결과를 재현한다. | [열기](details/screens/projects.html#connect) | 1차 설계 |
| `create` · 새 프로젝트 | 새 프로젝트 만들기 클릭 | 이름을 입력해 대화를 열거나 취소해 직전 목록으로 복귀한다. | [열기](details/screens/projects.html#create) | 1차 설계 |
| `running` · 실행 중 | 유효한 빌드의 실행 요청 성공 | 목록에 실행 상태를 표시하고 중복 시작을 막는다. | [열기](details/screens/projects.html#running) | 1차 설계 |
| `stale` · 다시 빌드 필요 | 행 표시 후 소스 변경 또는 산출물 누락 | 실행을 차단하고 대화에서 빌드하는 경로를 표시한다. | [열기](details/screens/projects.html#stale) | 1차 설계 |

<a id="chat"></a>

## 프로젝트 대화

```layout
Screen > Sidebar, Workspace
Sidebar V ProjectListLink, ProjectName, NewChat, History, DesignTree
Workspace V ProjectBar, ThreadTitle, Messages, Suggestions, Composer
Composer > Input, Send
```

대화 영역은 창 너비의 80% 이상을 사용한다. 입력창은 화면 하단에서 한 줄로 시작하며 테두리가 보내기 버튼 앞에서 끝난다. 줄바꿈·붙여넣기·자동 줄바꿈에 따라 위로 커지고 지우면 줄어든다. 높이가 화면의 40%에 도달한 뒤에는 입력창 안에서 스크롤한다. 보내기 버튼은 입력창 오른쪽 아래에 정렬한다.

왼쪽의 새 채팅과 이력은 선택된 프로젝트 안에서 작동한다. 문서 트리는 같은 프로젝트의 문서만 연다. 질문 예시를 누르면 메시지 초안을 채운다. 빌드·문서 생성 같은 동작 버튼은 해당 작업이나 확인 화면을 연다. 작은 화면에서는 메뉴 버튼으로 이력과 문서 트리를 펼친다.

| 장면 | 진입 조건 | 표시와 다음 동작 | HTML | 근거 |
| --- | --- | --- | --- | --- |
| `history` · 이전 대화·결과 | 프로젝트 선택 또는 새 메시지 응답 | 대화 이력과 현재 결과에 맞는 후속 제안을 보여준다. | [열기](details/screens/chat.html#history) | 1차 설계 |
| `working` · 응답 진행 | 메시지 전송 후 처리 중 | 진행 문구와 취소 동작을 표시한다. | [열기](details/screens/chat.html#working) | 1차 설계 |
| `cancelled` · 작업 취소 | 응답 중 취소 | 취소 결과와 다시 시도할 행동을 보인다. | [열기](details/screens/chat.html#cancelled) | 1차 설계 |
| `failed` · 응답 실패 | 모델 연결 오류 | 원인과 복구 방법을 읽고 후속 행동을 고른다. | [열기](details/screens/chat.html#failed) | 1차 설계 |
| `new` · 새 채팅 | 프로젝트 생성 또는 새 채팅 클릭 | 현재 프로젝트에 맞는 시작 질문을 표시한다. | [열기](details/screens/chat.html#new) | 1차 설계 |
| `install` · 설치 결정 | 빌드 전 필수 Node.js가 없음 | 설치 이유·대상·재개할 작업과 승인·건너뛰기 버튼을 보여준다. | [열기](details/screens/chat.html#install) | 1차 설계 |
| `declined` · 설치 거절 | 건너뛰기 클릭 | 빌드가 대기 중임을 알리고 재요청·요구사항 작업을 제안한다. | [열기](details/screens/chat.html#declined) | 1차 설계 |
| `install-error` · 설치 실패 | 설치 또는 설치 후 검증 실패 | 원인을 표시하고 설치 다시 요청을 제안한다. | [열기](details/screens/chat.html#install-error) | 1차 설계 |
| `built` · 빌드 완료 | 승인 및 설치 후 재개한 빌드 성공 | 완료 안내에서 프로젝트 목록으로 이동해 실행할 수 있다. | [열기](details/screens/chat.html#built) | 1차 설계 |

<a id="document"></a>

## 설계 문서

```layout
Screen > Sidebar, Workspace
Sidebar V ProjectListLink, NewChat, History, DesignTree
Workspace V ProjectBar, DocumentHeader, DocumentBody, DocumentReply, Suggestions, Composer
DocumentHeader > DocumentTitle, Update
Composer V DocumentInput, Send
```

문서 본문도 창 너비의 80% 이상을 쓰며 창을 넓히면 사이드바 옆에서 함께 확장된다.

트리의 빈 항목도 클릭할 수 있다. 문서 작성 전에는 하단 입력 영역에서 생성 절차를 안내한다. 작성 후에는 문서 오른쪽 위의 업데이트로 프로젝트 상태를 반영한다. 하단 입력창은 열린 문서에만 요청을 보낸다. 작은 화면에서 트리는 메뉴 안으로 접히고 업데이트는 제목 옆에 남는다.

| 장면 | 진입 조건 | 표시와 다음 동작 | HTML | 근거 |
| --- | --- | --- | --- | --- |
| `read` · 본문 읽기 | 내용이 있는 문서 선택 | 본문과 현재 개정, 업데이트, 하단 입력창을 표시한다. | [열기](details/screens/document.html#read) | 1차 설계 |
| `empty` · 빈 문서 | 아직 요구사항도 없는 빈 항목 선택 | 생성 여부를 묻고 취소하면 대화로 복귀한다. | [열기](details/screens/document.html#empty) | 1차 설계 |
| `empty-known` · 요구사항 있는 빈 문서 | 요구사항을 이미 정리한 빈 항목 선택 | 생성에 동의하면 기존 요구사항으로 초안을 작성한다. | [열기](details/screens/document.html#empty-known) | 1차 설계 |
| `requirements` · 요구사항 질문 | 빈 문서 생성 동의 후 요구사항 없음 | 무엇을 만들지 질문하고 하단 입력을 기다린다. | [열기](details/screens/document.html#requirements) | 1차 설계 |
| `created` · 초안 생성 | 요구사항 확보 및 생성 성공 | 첫 개정과 다음에 할 일을 보여준다. | [열기](details/screens/document.html#created) | 1차 설계 |
| `updated` · 현행화 완료 | 우측 상단 업데이트 선택 후 성공 | 최근 변경 내용을 반영한 개정과 후속 제안을 표시한다. | [열기](details/screens/document.html#updated) | 1차 설계 |
| `edited` · 대화 수정 완료 | 하단에 수정 요청을 입력한 뒤 성공 | 수정된 본문, 완료 응답, 후속 제안을 함께 보여준다. | [열기](details/screens/document.html#edited) | 1차 설계 |
| `conflict` · 갱신 충돌 | 작성 중 외부 편집으로 기준 개정 변경 | 기존 파일을 보존하고 최신 문서를 확인할 수 있게 한다. | [열기](details/screens/document.html#conflict) | 1차 설계 |

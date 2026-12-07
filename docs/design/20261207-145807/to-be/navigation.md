# 화면 이동

화면 안의 설치·출력 결과는 로컬 예시다. 괄호 안 영문은 경로 판단에 쓰는 논리 처리다.

## N1. 에이전트를 선택하고 다음 시작에는 목록으로 진입한다

```navigation
(start_app) --> Setup : 선택한 에이전트의 설치 기록 없음
(start_app) --> Projects : 선택한 에이전트의 설치 기록 있음
Setup --> (probe_agents) : 다시 확인
(probe_agents) --> Setup(None) : 로컬 에이전트 없음
(probe_agents) --> Setup : 사용 가능한 로컬 에이전트 발견
(probe_agents) --> Setup(Unavailable) : 로그인 필요 또는 호환 버전 없음
Projects --> Setup : 설정 열기
Setup --> Setup : 저장 루트 변경 또는 에이전트 선택
Setup --> Setup(Skills) : 선택한 에이전트의 설치 완료 상태 복원
Setup --> Setup(Installing) : 스킬 설치 누름
Setup(Installing) --> Setup(Skills) : 전체 스킬 설치 확인
Setup(Installing) --> Setup(SkillError) : 일부 설치 실패
Setup(SkillError) --> Setup(Installing) : 다시 시도
Setup(Skills) --> Projects : 프로젝트 보기
```

Installing·Skills·SkillError는 설정 화면 하단의 상태다. 선택한 에이전트와 두 목록은 유지된다. 완료 후 ‘프로젝트 보기’를 누르면 목록을 열며, 다음 시작에는 저장된 선택과 설치 기록으로 목록을 연다. CLI 상태는 설정에서 확인하며 이미 설치한 스킬은 필요할 때 최신 번들로 갱신한다.

### 화면 확인 링크

| 페이지·장면 | 화면 HTML | Layout |
| --- | --- | --- |
| 에이전트 선택 | [기본](details/screens/setup.html) · [세 도구 모두 설치](details/screens/setup.html#all) · [로컬 도구 없음](details/screens/setup.html#none) · [연결 요건 미충족](details/screens/setup.html#unavailable) · [내장 준비 중](details/screens/setup.html#builtin) · [스킬 설치 중](details/screens/setup.html#installing) · [설치 완료](details/screens/setup.html#skills) · [설치 복구](details/screens/setup.html#skill-error) | [배치](screen-layout.md#setup) |
| 프로젝트 목록 | [기본](details/screens/projects.html) · [빈 목록](details/screens/projects.html#empty) · [등록 목록](details/screens/projects.html#list) | [배치](screen-layout.md#projects) |

## N2. 프로젝트를 선택하거나 만든다

```navigation
Projects --> Chat : 기존 프로젝트 이름 선택
Projects --> Projects(Create) : 새 프로젝트 만들기
Projects(Empty) --> Projects(Create) : 첫 프로젝트 만들기
Projects --> Projects(Connect) : 기존 폴더 연결
Projects(Connect) --> Chat : 선택한 폴더 등록
Projects(Connect) --> Projects : 취소
Projects(Create) --> (validate_name) : 이름 입력 후 만들기
(validate_name) --> Projects(Create) : 빈 이름
(validate_name) --> Chat(New) : 프로젝트 생성 완료
Projects(Create) --> Projects : 취소
```

빈 이름이면 같은 양식에 머문다. 생성 시 설정한 루트에 임의 UUID 폴더를 등록하고 입력한 표시 이름으로 새 대화를 연다. 목록에서, 기존 프로젝트를 선택하면 해당 프로젝트의 대화와 문서 트리를 연다.

### 화면 확인 링크

| 페이지·장면 | 화면 HTML | Layout |
| --- | --- | --- |
| 프로젝트 목록 | [기본](details/screens/projects.html) · [빈 목록](details/screens/projects.html#empty) · [새 프로젝트](details/screens/projects.html#create) · [기존 폴더 연결](details/screens/projects.html#connect) | [배치](screen-layout.md#projects) |
| 프로젝트 대화 | [기본](details/screens/chat.html) · [이전 대화·결과](details/screens/chat.html#history) · [새 채팅](details/screens/chat.html#new) | [배치](screen-layout.md#chat) |

## N3. 새 채팅과 이전 대화를 오간다

```navigation
Chat --> Chat(New) : 왼쪽 새 채팅 선택
Chat(New) --> Chat(History) : 이력 선택
Chat --> Projects : 프로젝트 목록 선택
```

새 채팅은 현재 프로젝트의 문서와 빌드 상태를 유지한다. 이력을 선택하면 그 대화의 메시지를 읽으며, 프로젝트를 바꾸려면 목록으로 돌아간다.

### 화면 확인 링크

| 페이지·장면 | 화면 HTML | Layout |
| --- | --- | --- |
| 프로젝트 대화 | [기본](details/screens/chat.html) · [새 채팅](details/screens/chat.html#new) · [이전 대화·결과](details/screens/chat.html#history) | [배치](screen-layout.md#chat) |
| 프로젝트 목록 | [기본](details/screens/projects.html) · [등록 목록](details/screens/projects.html#list) | [배치](screen-layout.md#projects) |

## N4. 대화 결과에 맞는 다음 행동을 고른다

```navigation
Chat(New) --> (send_turn) : 새 요청 전송
Chat(History) --> (send_turn) : 제안 선택 후 전송
(send_turn) --> Chat(Working) : 답변 진행
Chat(Working) --> Chat(History) : 결과와 후속 행동
Chat(Working) --> Chat(Cancelled) : 사용자 취소
Chat(Working) --> Chat(Failed) : 에이전트 연결 오류
Chat(History) --> Document(Empty) : 요구사항 문서 만들기
Chat(History) --> Chat(Install) : 빌드하기 선택 후 필수 도구 누락
Document --> Document(Edited) : 문서 제안을 입력 후 전송
```

빈 프로젝트에서는 “무엇을 만들고 싶나요?”를 묻는다. 이미 작업한 프로젝트에는 변경이나 빌드를 제안한다. 대화와 문서의 각 결과에 같은 원칙을 적용하며, 입력 예시는 초안으로 채워진다. ‘빌드하기’는 빌드 작업을 시작하고 ‘요구사항 문서 만들기’는 생성 확인으로 연결된다.

### 화면 확인 링크

| 페이지·장면 | 화면 HTML | Layout |
| --- | --- | --- |
| 프로젝트 대화 | [기본](details/screens/chat.html) · [새 채팅](details/screens/chat.html#new) · [이전 대화·결과](details/screens/chat.html#history) · [응답 진행](details/screens/chat.html#working) · [작업 취소](details/screens/chat.html#cancelled) · [응답 실패](details/screens/chat.html#failed) · [설치 결정](details/screens/chat.html#install) | [배치](screen-layout.md#chat) |
| 설계 문서 | [기본](details/screens/document.html) · [본문 읽기](details/screens/document.html#read) · [요구사항 있는 빈 문서](details/screens/document.html#empty-known) · [대화 수정 완료](details/screens/document.html#edited) | [배치](screen-layout.md#document) |

## N5. 도구 설치를 결정하고 원래 빌드로 복귀한다

```navigation
Chat --> Chat(Install) : 필수 도구 누락
Chat(Install) --> Chat(Declined) : 건너뛰기
Chat(Install) --> (install_and_verify) : 설치하고 계속
(install_and_verify) --> Chat(InstallError) : 설치 또는 확인 실패
(install_and_verify) --> Chat(Built) : 설치 확인 뒤 같은 빌드 완료
Chat(Declined) --> Chat(Install) : 설치 다시 요청
Chat(InstallError) --> Chat(Install) : 설치 다시 요청
```

앱이 Node.js를 찾지 못하면 해당 프로젝트 대화에 승인 요청을 표시한다. 건너뛰거나 설치가 실패하면 중단한 빌드와 가능한 다음 행동을 안내한다. 승인 후에는 설치 결과를 확인한 뒤 해당 빌드를 재개한다.

### 화면 확인 링크

| 페이지·장면 | 화면 HTML | Layout |
| --- | --- | --- |
| 프로젝트 대화 | [기본](details/screens/chat.html) · [설치 결정](details/screens/chat.html#install) · [설치 거절](details/screens/chat.html#declined) · [설치 실패](details/screens/chat.html#install-error) · [빌드 완료](details/screens/chat.html#built) | [배치](screen-layout.md#chat) |

## N6. 프로젝트 목록에서 빌드 결과를 실행한다

```navigation
Chat(Built) --> Projects : 목록에서 실행 선택
Projects --> (verify_build) : 빌드 완료 행의 실행 클릭
(verify_build) --> Projects(Running) : 유효한 산출물 시작
(verify_build) --> Projects(Stale) : 소스 변경 또는 산출물 누락
Projects(Stale) --> Chat : 다시 빌드하기
```

빌드 전에는 행 끝 버튼을 비활성화한다. 눌렀을 때까지 유효한 빌드면 별도 설정 화면 없이 시작하며 실행 중인 행은 중복 시작을 막는다.

### 화면 확인 링크

| 페이지·장면 | 화면 HTML | Layout |
| --- | --- | --- |
| 프로젝트 대화 | [기본](details/screens/chat.html) · [빌드 완료](details/screens/chat.html#built) · [이전 대화·결과](details/screens/chat.html#history) | [배치](screen-layout.md#chat) |
| 프로젝트 목록 | [기본](details/screens/projects.html) · [등록 목록](details/screens/projects.html#list) · [실행 중](details/screens/projects.html#running) · [다시 빌드 필요](details/screens/projects.html#stale) | [배치](screen-layout.md#projects) |

## N7. 빈 문서를 선택하고 요구사항으로 초안을 만든다

```navigation
Chat --> Document(Empty) : 비어 있는 트리 항목 선택
Document(Empty) --> Chat : 생성 취소
Document(Empty) --> (check_requirements) : 문서 생성 동의
(check_requirements) --> Document(Requirements) : 요구사항 없음
(check_requirements) --> Document(Created) : 기존 요구사항으로 작성
Document(Requirements) --> Document(Created) : 만들고 싶은 내용 입력
```

빈 트리 항목을 열면 생성 동의가 먼저다. 기존 요구사항이 있으면 바로 초안을 쓰고, 없으면 무엇을 만들지 물은 다음 그 답을 사용한다. 취소하면 빈 문서는 그대로 남는다.

### 화면 확인 링크

| 페이지·장면 | 화면 HTML | Layout |
| --- | --- | --- |
| 프로젝트 대화 | [기본](details/screens/chat.html) · [이전 대화·결과](details/screens/chat.html#history) | [배치](screen-layout.md#chat) |
| 설계 문서 | [기본](details/screens/document.html) · [빈 문서](details/screens/document.html#empty) · [요구사항 있는 빈 문서](details/screens/document.html#empty-known) · [요구사항 질문](details/screens/document.html#requirements) · [초안 생성](details/screens/document.html#created) | [배치](screen-layout.md#document) |

## N8. 기존 문서를 현행화하거나 대화로 수정한다

```navigation
Chat --> Document : 작성된 문서 선택
Document --> (refresh_document) : 우측 상단 업데이트
(refresh_document) --> Document(Updated) : 현재 프로젝트 상태 반영
Document --> (edit_document) : 하단 요청 전송
(edit_document) --> Document(Edited) : 요청 반영
(edit_document) --> Document(Conflict) : 기준 개정 변경
(refresh_document) --> Document(Conflict) : 기준 개정 변경
Document(Conflict) --> Document : 최신 문서 열기
```

업데이트와 채팅 수정은 열린 한 문서에 적용한다. 모두 새 개정과 다음 행동을 표시한다. 그 사이 문서가 달라졌다면 최신 파일을 보존하고 사용자가 다시 읽은 뒤 재요청하도록 한다.

### 화면 확인 링크

| 페이지·장면 | 화면 HTML | Layout |
| --- | --- | --- |
| 프로젝트 대화 | [기본](details/screens/chat.html) · [이전 대화·결과](details/screens/chat.html#history) | [배치](screen-layout.md#chat) |
| 설계 문서 | [기본](details/screens/document.html) · [본문 읽기](details/screens/document.html#read) · [현행화 완료](details/screens/document.html#updated) · [대화 수정 완료](details/screens/document.html#edited) · [갱신 충돌](details/screens/document.html#conflict) | [배치](screen-layout.md#document) |

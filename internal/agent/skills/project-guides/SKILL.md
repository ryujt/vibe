---
name: project-guides
description: jobflow/job-flow/job flow/jobw flow/잡플로우와 매크로뷰, navigation, state, layout/레이아웃, Mermaid 다이어그램·가이드 적용과 tools.camp 편집 링크 전달. PRD, method-R, 모듈 경계, 아키텍처·코드·폴더 구조, 로깅·소켓 안정성, README 문서 작성 규칙이 필요할 때 사용한다
---

# Project Guides 인덱스

이 스킬 폴더에는 가이드·프롬프트·예제 사본이 들어 있다. 문서 경로는 이 SKILL.md가 있는 폴더를 기준으로 해석한다. 다이어그램을 작성할 때는 [예제 폴더](examples/) 아래의 색인과 하위 폴더의 파일 목록·제목을 살펴 현재 작업과 조건이 비슷한 예제의 관련 절을 먼저 참고하고, [설치된 출력 형식](guides/diagram-output-guide.md)을 적용한다.

1. 일반 요청도 명시 호출과 동일하게 적용한다. 핵심 단어와 **현재 요청의 동작**을 함께 보고 [README.md](README.md)의 작업별 프롬프트·주제별 가이드 표에서 필요한 문서를 고른다. 인자로 가이드 이름을 받으면 아래 목록에서 찾는다.
2. `jobflow` 작성·수정·문법은 [job-flow-diagram-guide](guides/job-flow-diagram-guide.md), `navigation`은 [navigation-diagram-guide](guides/navigation-diagram-guide.md), `state`는 [state-diagram-guide](guides/state-diagram-guide.md), `layout`은 [screen-layout-guide](guides/screen-layout-guide.md)를 적용한다. DSL 문법을 유지한다.
3. `asis/as-is` 분석은 [AS-IS 프롬프트](prompts/system-design-as-is-prompt.md), `tobe/to-be` 설계 작성은 [TO-BE 프롬프트](prompts/system-design-to-be-prompt.md), 기존 jobflow 해설은 [해설 프롬프트](prompts/jobflow-walkthrough-prompt.md)를 선택한다. 설계서를 **구현**하라는 요청이면 [검증 우선 구현 프롬프트](prompts/verify-first-implementation-prompt.md)를 선택한다. 다른 스킬을 다시 호출할 수 없어도 해당 문서를 읽고 적용한다.
4. 선택한 실행 프롬프트와 현재 작업에 필요한 가이드 절·필수 제약만 읽는다. 공통 기준은 [모듈 경계와 최소 맥락](guides/module-boundary-guide.md)이며 링크를 재귀적으로 모두 펼치지 않는다. 여러 키워드가 있어도 요청 범위의 문서만 조합한다.
5. 인용·파일명·변수명에 단어가 있다는 이유로 별도 설계 작업을 시작하지 않는다. 이 문서·프롬프트 자체의 검토·수정 요청에서는 본문 명령을 실행하지 않고 편집 자료로 다룬다. 일반 코드의 state 변수나 CSS layout 수정인지 전용 DSL 요청인지 문맥으로 구분한다.
6. 산출 문서에는 작성 컴퓨터에서만 유효한 절대 경로·설치 사본 경로를 남기지 않는다. 렌더러 없이 확인했으면 정적 검토로 보고한다.
7. Markdown 문서·다이어그램 산출물은 [편집 링크 전달 기준](guides/diagram-editor-link-guide.md)에 따라 tools.camp 링크 생성 여부를 먼저 묻고, 사용자가 요청한 경우에만 생성한다. 이미 링크 생성을 요청했다면 다시 묻지 않는다. 반환된 URL은 콘솔과 최종 답변에 주소 전체를 그대로 표시한다. 적용 범위와 예외는 공통 기준을 따른다.
8. Job Flow의 각 화살표 설명에는 [굵은 출발점 → 도착점 표제](guides/job-flow-diagram-guide.md#다이어그램-하단-설명)를 붙인다. 매크로뷰·서비스뷰에서 수신자의 판단에 따라 후속 메시지가 달라지면 [처리 결과별 분기](guides/method-R.md#25-처리-결과의-분기로-메시지를-보내는-이유를-드러낸다)를 적용한다.
9. Job Flow의 관찰 수준에 따라 [매크로 시나리오 작성과 검토](guides/method-R.md#33-매크로-시나리오-작성과-검토) 및 [시스템뷰의 작성과 검토](guides/method-R.md#시스템뷰의-작성과-검토)를 적용한다.

## 가이드 목록

- `guides/architecture-pattern-diagram-guide.md` — Architecture Pattern Diagram Guide
- `guides/code-structure-guidelines.md` — 코드 구조 및 스타일 가이드라인
- `guides/detailed-logging-guide.md` — 상세 로깅 작성·관리 가이드
- `guides/diagram-editor-link-guide.md` — Markdown·다이어그램 편집 링크 전달 가이드
- `guides/diagram-output-guide.md` — 다이어그램 출력 형식
- `guides/job-flow-diagram-guide.md` — Job Flow Diagram Guide
- `guides/method-R.md` — 계층별 시스템 설계 방법론 Method-R
- `guides/module-boundary-guide.md` — 모듈 경계와 최소 맥락 가이드
- `guides/navigation-diagram-guide.md` — Navigation Diagram Guide
- `guides/orchestrator-worker-pattern-guide.md` — Orchestrator-Worker 패턴 설계 가이드
- `guides/prd-writing-guide.md` — PRD 작성 가이드
- `guides/project-structure-guide.md` — 프로젝트 폴더 구조 가이드
- `guides/scenario-state-analysis-guide.md` — 시나리오 기반 상태 전이 분석서 작성 가이드
- `guides/screen-layout-guide.md` — Layout Diagram Guide
- `guides/socket-server-stability-guide.md` — 소켓 서버 안정성·설계 가이드
- `guides/state-diagram-guide.md` — State Diagram Guide
- `guides/system-design-document-guide.md` — 시스템 설계 문서 양식 — AS-IS·TO-BE 공통
- `guides/system-design-framework.md` — System Design Framework
- `guides/system-design-output-guide.md` — AS-IS·TO-BE 공통 산출물 배치 가이드
- `guides/system-flow-document-guide.md` — System Flow Document Guide
- `guides/tools-camp-markdown-guide.md` — tools.camp 마크다운 문법 가이드
- `guides/wrtite-readme-guide.md` — 프로젝트 README 작성 가이드

## 실행 프롬프트

`prompts/`의 파일들은 각각 같은 이름의 독립 스킬로도 설치되어 있다. 일반 문장으로 요청하거나 스킬 이름을 명시한다. Codex에서는 `$system-design-as-is`, `$feature-design`처럼, Gemini CLI에서는 `system-design-as-is 스킬로`처럼 이름을 적는다.

# Workspace와 Runtime 사이의 업무 계약

[사용자 관점](macro.md) · [Workspace 내부](workspace.md) · [Runtime 내부](runtime.md)

두 서비스는 한 Rust 프로세스 안에서 동작한다. **Workspace**는 브라우저에 보이는 프로젝트·대화·문서·제안을 소유한다. **Runtime**은 로컬 도구 준비, 작업·승인, 빌드 증거와 실행 상태를 소유한다. 표기에서 ‘화면’은 HTTP를 사용하는 브라우저를 뜻한다. Runtime에서 나중에 발생한 사실은 작업 식별자와 순번으로 대조한다.
## S1. 새 세션에 사용할 도구와 프로젝트

**시작 사건** 화면이 시작 상태를 요청한다. 도구 선택은 사용자가 이후에 일으키는 별도 사건이다.

```jobflow
scope: 새 세션의 준비와 프로젝트 선택
Object: 화면, Workspace, Runtime
화면.On시작 --> Workspace.message.시작화면조회
Workspace.message.시작화면조회 --> Runtime.message.준비상태조회
Runtime.message.준비상태조회 --> Workspace.message.도구준비상태
Workspace.message.도구준비상태 --> Workspace.진입판정
Workspace.진입판정.도구준비필요 --> 화면.message.설정화면
Workspace.진입판정.도구준비완료 --> 화면.message.프로젝트목록
화면.On스킬설치 --> Workspace.message.스킬설치요청
Workspace.message.스킬설치요청 --> Runtime.message.도구연결요청
Runtime.message.도구연결요청 --> Workspace.message.설치결과
Workspace.message.설치결과 --> 화면.message.설치상태표시
화면.On프로젝트보기 --> Workspace.message.시작화면조회
화면.On프로젝트선택또는생성 --> Workspace.message.프로젝트진입
Workspace.message.프로젝트진입 --> Workspace.경로판정
Workspace.경로판정.정상 --> 화면.message.대화이력과문서트리
Workspace.경로판정.열기불가 --> 화면.message.위치확인요청
```

- **화면 · 시작 → Workspace · 시작화면조회** — 화면이 저장된 프로젝트를 직접 열기 전에 시작 상태를 조회한다.
- **Workspace · 시작화면조회 → Runtime · 준비상태조회** — Workspace가 로컬 도구 탐색과 번들 설치 결과를 요청한다.
- **Runtime · 준비상태조회 → Workspace · 도구준비상태** — Runtime은 선택값·사용 가능 여부·준비 실패 사유를 반환한다.
- **Workspace · 도구준비상태 → Workspace · 진입판정** — 선택한 로컬 CLI에서 제공 스킬 전체를 쓸 수 있는지 판정한다.
- **Workspace · 진입판정 [도구준비필요] → 화면 · 설정화면** — 최초 설정, 스킬 복구 또는 도구 재선택 중 해당 선택을 보인다. 내장 항목은 준비 중으로 비활성화한다.
- **Workspace · 진입판정 [도구준비완료] → 화면 · 프로젝트목록** — Workspace가 보관한 프로젝트 이름과 Runtime의 빌드 상태를 합쳐 목록에 표시한다.
- **화면 · 스킬설치 → Workspace · 스킬설치요청** — ‘스킬 설치’를 누르면 대상 CLI를 보낸다.
- **Workspace · 스킬설치요청 → Runtime · 도구연결요청** — Runtime이 로컬 CLI에서 스킬들이 보이는지 확인하고 준비 상태를 돌려준다.
- **Workspace · 설치결과 → 화면 · 설치상태표시** — Workspace가 Runtime의 결과를 전달해 설정 하단을 갱신한다. 완료 후 ‘프로젝트 보기’로 목록을 연다.
- **화면 · 프로젝트선택또는생성 → Workspace · 프로젝트진입** — 사용자가 고른 폴더와 프로젝트의 연결을 확인한다.
- **Workspace · 프로젝트진입 → Workspace · 경로판정** — 존재·쓰기 권한·기존 등록 여부를 점검한다. 새 프로젝트는 저장 루트 아래에 UUID 폴더를 만들고 표시 이름을 별도로 등록한다.
- **Workspace · 경로판정 [정상] → 화면 · 대화이력과문서트리** — 해당 프로젝트의 이력, 새 채팅, 문서 트리, 상태별 예시를 전달한다.
- **Workspace · 경로판정 [열기불가] → 화면 · 위치확인요청** — 목록에서 폴더를 다시 연결할 수 있게 한다.

## S2. 일반 채팅과 문서 작업의 결과

**시작 사건** 사용자가 프로젝트 채팅·문서 채팅에 입력하거나 업데이트를 누른다. 문서 생성 요청은 빈 문서의 생성 동의를 먼저 받아야 한다.

```jobflow
scope: 작업 접수에서 반영된 결과와 다음 행동까지
Object: 화면, Workspace, Runtime
화면.On입력 --> Workspace.message.작업입력
Workspace.message.작업입력 --> Workspace.입력판정
Workspace.입력판정.요구누락 --> 화면.message.무엇을만들까요
Workspace.입력판정.새작업 --> Runtime.message.작업시작요청
Workspace.입력판정.중복입력 --> 화면.message.기존작업
Runtime.message.작업시작요청 --> Workspace.message.작업접수결과
Workspace.message.작업접수결과 --> 화면.message.작업상태
Workspace.On작업상태도착 --> Workspace.결과판정
Workspace.결과판정.설치대기 --> 화면.message.설치제안
Workspace.결과판정.문서후보도착 --> Workspace.본문교체판정
Workspace.본문교체판정.저장또는충돌 --> 화면.message.문서결과와제안
Workspace.결과판정.일반턴종료 --> 화면.message.응답과다음행동
```

- **화면 · 입력 → Workspace · 작업입력** — 화면이 프로젝트·대화·대상 문서와 입력 식별자를 함께 보낸다.
- **Workspace · 작업입력 → Workspace · 입력판정** — 대상 소속과 이전 처리 여부를 확인하고 문서 생성에 필요한 요구사항을 점검한다.
- **Workspace · 입력판정 [요구누락] → 화면 · 무엇을만들까요** — 생성 의도를 보관한 뒤 사용자에게 요구 설명과 가능한 다음 행동을 돌려준다.
- **Workspace · 입력판정 [새작업] → Runtime · 작업시작요청** — 확인된 작업 범위, 입력, 스킬, 프로젝트 문맥과 기준 버전을 전달한다.
- **Workspace · 입력판정 [중복입력] → 화면 · 기존작업** — 이미 접수한 입력의 동일한 작업과 이력을 보여 준다.
- **Runtime · 작업시작요청 → Workspace · 작업접수결과** — Runtime이 접수한 작업 또는 시작 불가 사유를 즉시 돌려준다.
- **Workspace · 작업접수결과 → 화면 · 작업상태** — 작업 식별자와 진행 상태 또는 시작 실패 이유와 후속 행동을 보낸다.
- **Workspace · 작업상태도착 → Workspace · 결과판정** — Runtime이 기록한 작업 변경 사실을 구독한다. 식별자·순번으로 재생과 중복을 처리한다.
- **Workspace · 결과판정 [설치대기] → 화면 · 설치제안** — 어떤 작업이 어떤 프로그램을 기다리는지와 사용자 선택을 표시한다.
- **Workspace · 결과판정 [문서후보도착] → Workspace · 본문교체판정** — 해당 문서 원본과 생성 시점 기준을 대조한다. 문서 저장 성공 또는 충돌이 확정되어야 사용자 턴을 마친다.
- **Workspace · 본문교체판정 [저장또는충돌] → 화면 · 문서결과와제안** — 저장된 버전 또는 충돌 원인을 표시하고 현재 문서에서 가능한 다음 행동을 제안한다.
- **Workspace · 결과판정 [일반턴종료] → 화면 · 응답과다음행동** — 텍스트와 실제 적용된 변경·실패·취소 결과를 기록하고 프로젝트의 최신 상태에 맞는 제안을 함께 내린다.

## S3. 멈춘 빌드의 설치 결정

**시작 사건** 사용자가 프로그램 설치 카드에 응답한다. OS 설치 완료는 별도 사건이며 설치 요청을 받았다는 응답만으로 빌드를 재개하지 않는다.

```jobflow
scope: 동의 처리와 대기 작업 재개
Object: 화면, Workspace, Runtime
화면.On설치응답 --> Workspace.message.승인결정
Workspace.message.승인결정 --> Runtime.message.결정적용
Runtime.message.결정적용 --> Runtime.승인판정
Runtime.승인판정.새승인 --> Workspace.message.설치상태
Runtime.승인판정.거절또는무효 --> Workspace.message.결정결과
Workspace.message.설치상태 --> 화면.message.설치진행
Workspace.message.결정결과 --> 화면.message.상태와선택
Workspace.On작업상태도착 --> 화면.message.설치후상태
```

- **화면 · 설치응답 → Workspace · 승인결정** — 화면이 승인 식별자와 설치 또는 거절을 전달한다.
- **Workspace · 승인결정 → Runtime · 결정적용** — Workspace가 프로젝트와 작업에 묶인 결정을 제출한다.
- **Runtime · 결정적용 → Runtime · 승인판정** — 승인의 미사용 여부, 유효한 작업, 현재 설치 계획을 원자적으로 대조한다.
- **Runtime · 승인판정 [새승인] → Workspace · 설치상태** — Runtime이 브로커에 한 번만 설치를 의뢰하고 상태를 돌려준다.
- **Runtime · 승인판정 [거절또는무효] → Workspace · 결정결과** — 거절·오래된 승인·이미 처리됨을 구분한다. 반복된 요청이면 최신 상태를 돌려준다.
- **Workspace · 설치상태 → 화면 · 설치진행** — 화면에 설치 진행 중임을 표시한다.
- **Workspace · 결정결과 → 화면 · 상태와선택** — 사용자가 재요청, 다른 작업, 원래 대화 복귀 중 가능한 선택을 확인한다.
- **Workspace · 작업상태도착 → 화면 · 설치후상태** — Runtime이 설치 도구 버전을 재검사하고 대기 중인 빌드를 재개했거나 실패한 사실을 보낸다. 빌드 완료는 별도 작업 결과로 도착한다.

## S4. 빌드 상태 조회와 프로그램 시작

**시작 사건** 화면이 프로젝트 목록을 요청하고, 별도 입력으로 해당 행의 실행을 신청한다.

```jobflow
scope: 실행 자격의 조회 및 재확인
Object: 화면, Workspace, Runtime
화면.On목록열기 --> Workspace.message.목록조회
Workspace.message.목록조회 --> Runtime.message.실행자격조회
Runtime.message.실행자격조회 --> Workspace.message.자격과사유
Workspace.message.자격과사유 --> 화면.message.목록과행별실행
화면.On실행클릭 --> Workspace.message.실행신청
Workspace.message.실행신청 --> Runtime.message.산출물실행요청
Runtime.message.산출물실행요청 --> Runtime.실행판정
Runtime.실행판정.시작가능 --> Workspace.message.실행상태
Runtime.실행판정.재빌드필요 --> Workspace.message.실행불가사유
Runtime.실행판정.기존실행있음 --> Workspace.message.실행상태
Workspace.message.실행상태 --> 화면.message.프로그램상태
Workspace.message.실행불가사유 --> 화면.message.다시빌드안내
```

- **화면 · 목록열기 → Workspace · 목록조회** — 프로젝트 ID와 표시 정보를 Workspace에서 읽는다.
- **Workspace · 목록조회 → Runtime · 실행자격조회** — 등록된 프로젝트들의 현재 빌드 및 실행 상태를 조회한다.
- **Runtime · 실행자격조회 → Workspace · 자격과사유** — Runtime이 각 프로젝트에 대해 실행 가능 여부와 비활성 이유를 돌려준다.
- **Workspace · 자격과사유 → 화면 · 목록과행별실행** — 각 행의 끝에 실행 버튼을 표시한다.
- **화면 · 실행클릭 → Workspace · 실행신청** — 현재 프로젝트와 클릭한 빌드를 특정한다.
- **Workspace · 실행신청 → Runtime · 산출물실행요청** — 프로젝트 소속을 확인한 뒤 Runtime에 실행을 요청한다.
- **Runtime · 산출물실행요청 → Runtime · 실행판정** — 빌드 입력·산출물 해시와 실행 프로필, 기존 실행을 버튼 클릭 시점에 다시 확인한다.
- **Runtime · 실행판정 [시작가능] → Workspace · 실행상태** — 검증된 대상으로 시작을 시도하고 실제 시작 또는 실패 상태를 보낸다.
- **Runtime · 실행판정 [재빌드필요] → Workspace · 실행불가사유** — 소스가 변경되었거나 산출물이 없으면 재빌드를 요청한다.
- **Runtime · 실행판정 [기존실행있음] → Workspace · 실행상태** — 이미 실행 중인 인스턴스를 반환한다. 결과 불명이면 재확인 상태를 보낸다.
- **Workspace · 실행상태 → 화면 · 프로그램상태** — 프로그램을 열거나 기존 실행을 보여 주거나 확인 필요·실패를 해당 행에 표시한다.
- **Workspace · 실행불가사유 → 화면 · 다시빌드안내** — 목록 상태를 갱신하고 해당 프로젝트의 대화로 연결한다.

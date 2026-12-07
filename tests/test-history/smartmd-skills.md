# SmartMD 스킬 설치와 에이전트 전달 검증

2026-12-07 KST, macOS arm64에서 Vibe b5f38de 위의 변경과 project-guides 6a3b506의 로컬 작업 트리를 사용했다. 이전 스킬 전송 검증은 [Go 에이전트 검증 AG-04·06](go-agent.md)에 있다.

| 실행 | 시간 | 판정 |
| --- | --- | --- |
| SMD-S01 | 21:18 | `python3 scripts/sync-skills.py`로 스냅샷을 갱신했다. 별도 임시 디렉터리에 upstream의 `sh installer/agent-skills.sh codex <임시 경로> --smartmd`를 실행한 뒤 공용 스킬의 배포 파일 경로와 SHA-256을 전부 대조했다. 59개가 일치했고 활성 출력 가이드 해시는 `256b86a92580f43d41016f114f97615ae71f4c9f7ea6e6f4cc00382a386aa62e`였다. |
| SMD-S02 | 21:18 | `cargo test --locked --offline receipt_migration_integrity_and_repair` 통과. 이전 영수증의 명시적 교체, 같은 버전 재설치의 멱등성, 프로필 손상 후 복구, 설치 시 선택된 SmartMD 원문과 런타임 전달 본문이 일치함을 확인했다. |
| SMD-S03 | 21:18–21:19 | `cargo test --locked --offline installed_cli_wire -- --ignored --nocapture` 통과, 10.94초. Claude Code, Gemini CLI, Codex CLI를 각각 격리한 홈과 로컬 모델 대역에 연결했다. 세 CLI 모두 첫 요청에서 두 스킬과 활성 출력 가이드를 전달했고, 두 번째 요청에 동봉된 Navigation 문법 가이드 원문을 추가해 응답을 마쳤다. 실제 공급자 인증과 유료 모델 출력 품질은 이 시험의 범위 밖이다. |

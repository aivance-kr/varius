---
title: Vectio 접속 주소 출력은 설정 파일이 아니라 Tailscale에서 직접 이름을 읽는다
author: Byunjongwon
date: 2026-12-02
branch: claude/vectio-readme-fix-d24ac3
cost: { minutes: 9, tokens: 131450 }
id: l-c0283aff
scope: repo
status: active
src: agent
touches:
  - Vectio/README.md
  - Vectio/CLAUDE.md
  - Vectio/deploy/serve.sh
  - Vectio/deploy/vectio.env.example
  - Vectio/docs/superpowers/specs/2026-12-01-vectio-design.md
  - Vectio/src/cli/client.rs
  - Vectio/src/cli/mod.rs
  - Vectio/tests/deploy.rs
---

## Decided
서버 설치 마지막 단계의 "다른 기기에서 쓸 주소" 출력은 설치 4단계와 같은 방법(tailscale status --json의 Self.DNSName)으로 이름을 직접 읽는다. 설정 파일을 다시 읽어 쪼개지 않는다. 그래서 bash·zsh, 실행 위치, 설정 파일 유무와 관계없이 같은 결과가 나온다.
Vectio는 우분투 서버 한 대에만 설치한다. Windows·Mac·Android는 Tailscale만 켜고 브라우저로 접속해서 쓴다. CLI는 터미널 파이프, 스크립트 자동 전송, HTTP에서 이미지를 OS 클립보드로 바로 받기가 필요할 때만 쓰는 선택 기능이다. 사용자가 "전제가 서버에만 설치하고 나머지는 브라우저였다"고 바로잡았다.
기본 포트를 8080에서 18080으로 바꿨다. 8080은 다른 Node 앱 등과 자주 겹쳐 실제 서버에서 vectio.service가 Address already in use로 재시작을 반복했고, 서버는 이미 18080으로 우회해 쓰고 있었다. 사용자가 "8080은 너무 흔해서 충돌 난다, 바꿔라"고 지시했다.
README의 접속 주소 출력과 서버 VECTIO_URL 등록 명령은 포트를 명령에 고정하지 않는다. deploy/vectio.env의 VECTIO_PORT(없으면 기본값)를 서브셸에서 읽고, 주소 출력은 그 주소의 /api/v1/items가 응답할 때만 한다.

## Tried and ruled out
- `set -- $VECTIO_ALLOW_HOSTS`로 나누기: zsh는 따옴표 없는 변수를 공백으로 나누지 않아 짧은 이름 자리에 두 이름이 통째로 나오고 전체 이름은 비었다. 사용자가 본 "짧은 이름, 전체 이름이 제대로 안 나온다"의 원인.
- awk로 나누기: zsh 문제는 풀리지만 설정 파일이 없거나 다른 디렉터리에서 실행하면 빈 값이 나온다.
- 기기별 절(Windows 절 안에 "A. 브라우저 / B. CLI")로 나누는 구성: 브라우저만 쓰면 된다고 적어 두어도 B의 Rust·빌드 절차가 길어서 Windows에 설치가 필수인 것처럼 읽혔다.
- 명령에 포트를 고정(8080, 이후 18080): 서버가 실제로 쓰는 포트와 다른 주소를 그럴듯하게 출력했다. 사용자가 8080 주소를 받고 "장난하냐"고 지적했다.

## Watch out
- 문서 수정이 dev에만 있고 main에 배포되지 않으면 사용자는 GitHub main의 옛 명령을 계속 본다. 고친 뒤 dev → main 배포까지 확인한다.
- 출력 예시의 IP에 실제 서버 Tailscale IP를 쓰지 않는다.

In the code: Vectio/README.md 서버 설치 6) 동작 확인 끝의 주소 출력 블록. bash와 zsh로 각각 실행해 세 줄(짧은 이름, 전체 이름, IP 주소)을 확인했다.
- 사용법을 고칠 때 다른 기기 절에 설치 절차를 다시 섞지 않는다. CLI 내용은 선택 절 한 곳에만 둔다.
- 준비물·기능 목록도 같은 전제로 맞춘다(Rust는 서버와 CLI를 쓰는 기기에만 필요).

In the code: Vectio/README.md 사용법 — 0 사전 준비, 1 우분투 서버 설치, 2 다른 기기에서 브라우저로 사용, CLI 사용 (선택).
- 예전 기본값으로 설치한 서버는 업데이트 후 재시작하면 18080으로 바뀐다. 즐겨찾기, VECTIO_URL, ufw 규칙, tailscale serve 대상 포트를 같이 바꿔야 한다. 8080을 유지하려면 vectio.env에 VECTIO_PORT=8080.
- 주소 파싱·Host 검사 단위 테스트 속 8080은 기본값과 무관한 예시라 그대로 뒀다. 기본값을 검증하는 건 deploy 테스트뿐이다.

In the code: Vectio/deploy/serve.sh의 port 기본값, deploy/vectio.env.example, src/cli/client.rs·mod.rs 오류 안내 예시, tests/deploy.rs 기본 인자 기대값, README·CLAUDE.md·설계 문서.
- 기본 포트를 다시 바꾸면 serve.sh 기본값과 README 명령 속 기본값(${VECTIO_PORT:-...})을 함께 바꾼다.

In the code: Vectio/README.md 서버 설치 6)단계 주소 출력, CLI 사용 (선택)의 서버 VECTIO_URL 등록. bash·zsh에서 서버가 떠 있을 때(주소 출력)와 없는 포트일 때(오류 문구)를 확인했다.

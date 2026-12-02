---
title: Vectio 접속 주소 출력은 설정 파일이 아니라 Tailscale에서 직접 이름을 읽는다
author: Byunjongwon
date: 2026-12-02
branch: claude/vectio-readme-fix-d24ac3
cost: { minutes: 2, tokens: 98578 }
id: l-c0283aff
scope: repo
status: active
src: agent
touches:
  - Vectio/README.md
---

## Decided
서버 설치 마지막 단계의 "다른 기기에서 쓸 주소" 출력은 설치 4단계와 같은 방법(tailscale status --json의 Self.DNSName)으로 이름을 직접 읽는다. 설정 파일을 다시 읽어 쪼개지 않는다. 그래서 bash·zsh, 실행 위치, 설정 파일 유무와 관계없이 같은 결과가 나온다.

## Tried and ruled out
- `set -- $VECTIO_ALLOW_HOSTS`로 나누기: zsh는 따옴표 없는 변수를 공백으로 나누지 않아 짧은 이름 자리에 두 이름이 통째로 나오고 전체 이름은 비었다. 사용자가 본 "짧은 이름, 전체 이름이 제대로 안 나온다"의 원인.
- awk로 나누기: zsh 문제는 풀리지만 설정 파일이 없거나 다른 디렉터리에서 실행하면 빈 값이 나온다.

## Watch out
- 문서 수정이 dev에만 있고 main에 배포되지 않으면 사용자는 GitHub main의 옛 명령을 계속 본다. 고친 뒤 dev → main 배포까지 확인한다.
- 출력 예시의 IP에 실제 서버 Tailscale IP를 쓰지 않는다.

In the code: Vectio/README.md 서버 설치 6) 동작 확인 끝의 주소 출력 블록. bash와 zsh로 각각 실행해 세 줄(짧은 이름, 전체 이름, IP 주소)을 확인했다.

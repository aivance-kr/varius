---
title: Vectio 서버에서 CLI가 404·연결 거부를 내는 흔한 원인은 포트 선점과 서버 자기 이름 해석이다
author: Byunjongwon
date: 2026-12-02
branch: claude/vectio-list-404-error-d47c1c
cost: { minutes: 10, tokens: 110558 }
id: l-fea933a6
scope: repo
status: active
src: agent
touches:
  - Vectio/README.md
---

## Decided
서버에서 쓰는 VECTIO_URL은 이름이 아니라 Tailscale IP로 등록한다. 쉘 설정 파일은 서버의 실제 쉘(zsh)에 맞춘다.

## Tried and ruled out
- 클라이언트 코드·서버 라우팅 버그로 의심했으나 아니었다. 서버 404는 항상 JSON {"error":...}이고, 그 형식이 아니라서 "예상하지 못한 응답"이 나온 것이다.
- 서버에서 martin-server:18080으로 접속 시도: 서버에서 자기 호스트명은 127.0.1.1로 풀리는데 Vectio는 127.0.0.1과 Tailscale IP에만 바인딩해 연결이 거부된다.

## Watch out
- 8080을 다른 Node 앱이 선점하면 vectio.service가 Address already in use로 재시작을 반복하고, 클라이언트는 그 앱의 404를 받는다. 서버 로그와 curl 응답 형식을 먼저 본다.
- 포트를 바꾸면 서버의 VECTIO_URL도 같이 바꿔야 한다. 서버는 zsh라 ~/.bashrc가 아니라 ~/.zshrc다.
- In the code: Vectio/README.md "6) 동작 확인", 문제 해결 표. 서버 설정 deploy/vectio.env의 VECTIO_PORT.

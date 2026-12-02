---
title: "Vectio 사용법 문서는 기기별(서버·Windows·Android) 따라 하기 절차로 쓰고, dev 기준으로 검증한다"
author: Byunjongwon
date: 2026-12-02
branch: claude/vectio-readme-docs-0d6567
cost: { minutes: 1, tokens: 1393 }
id: l-2398c03f
scope: repo
status: active
src: agent
touches:
  - Vectio/README.md
  - Vectio/deploy/install.sh
  - Vectio/deploy/serve.sh
---

## Decided
README 사용법은 기기별로 복사해 실행할 수 있는 번호 절차로 쓴다. 순서는 우분투 서버, Windows, Android다. 사용자가 "두서 없고 뭘 하라는지 모르겠다"고 지적했기 때문이다. Android는 CLI가 없어서 Tailscale 앱과 브라우저만 안내한다.

## Tried and ruled out
main 기준 브랜치에서 바로 고치면 README가 설계 단계 문구라 구현 전 내용을 고치게 된다. 구현과 deploy 스크립트는 origin/dev에만 있었기 때문이다.

## Watch out
문서를 쓰기 전에 origin/dev로 rebase하고 deploy 스크립트와 CLI 옵션을 직접 확인한다. 안 하면 없는 명령을 안내하게 된다. Windows 빌드와 Android 접속은 실환경 미검증이라 README의 미확인 목록에 있다.

In the code: Vectio/README.md, Vectio/deploy/install.sh, Vectio/deploy/serve.sh, Vectio/deploy/vectio.env.example

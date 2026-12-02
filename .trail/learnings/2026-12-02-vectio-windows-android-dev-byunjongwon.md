---
title: "Vectio 사용법 문서는 기기별(서버·Windows·Android) 따라 하기 절차로 쓰고, dev 기준으로 검증한다"
author: Byunjongwon
date: 2026-12-02
branch: claude/vectio-readme-docs-0d6567
cost: { minutes: 3, tokens: 4836 }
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
설치 절차의 허용 호스트 설정은 필수 단계로 두고 짧은 이름과 전체 MagicDNS 이름(ts.net)을 항상 둘 다 적게 한다. Because 기본값이 hostname 출력 하나뿐이라, 전체 이름으로 접속하면 Host 검사에서 거부된다. HTTPS는 전체 이름으로만 접속되므로 어차피 필요하다.
설치 문서에서 사용자가 파일을 열어 값을 고치게 하지 않는다. 서버 이름은 tailscale status --json의 Self.DNSName에서 명령으로 읽어 vectio.env에 쓰게 한다. Because 자리표시자를 남기면 사용자가 그대로 실행해 실패하거나 하나를 빠뜨린다. 서버 자신의 VECTIO_URL은 tailscale ip -4로 채운다.

## Tried and ruled out
main 기준 브랜치에서 바로 고치면 README가 설계 단계 문구라 구현 전 내용을 고치게 된다. 구현과 deploy 스크립트는 origin/dev에만 있었기 때문이다.
짧은 이름만 적고 HTTPS 절에서 전체 이름을 나중에 추가하는 구성은 버렸다. Otherwise 설치 직후 전체 이름으로 접속하는 사용자가 이유를 모른 채 거부당한다. 사용자가 이 누락을 직접 지적했다.
README에 ubuntu-server 같은 예시 이름을 두고 "실제 이름으로 바꾸세요"라고만 쓰는 방식은 버렸다. Otherwise 사용자가 어느 값을 바꿔야 하는지 모르고 막힌다. 사용자가 이 점을 반복해서 지적했다.

## Watch out
문서를 쓰기 전에 origin/dev로 rebase하고 deploy 스크립트와 CLI 옵션을 직접 확인한다. 안 하면 없는 명령을 안내하게 된다. Windows 빌드와 Android 접속은 실환경 미검증이라 README의 미확인 목록에 있다.

In the code: Vectio/README.md, Vectio/deploy/install.sh, Vectio/deploy/serve.sh, Vectio/deploy/vectio.env.example
전체 이름을 얻는 tailscale status --json 명령은 Tailscale이 없는 환경이라 실행해 보지 못했다. DNSName 끝의 점을 빼야 하며, 안 빼면 허용 목록과 이름이 달라 거부된다.

In the code: Vectio/README.md, Vectio/deploy/serve.sh (VECTIO_ALLOW_HOSTS를 공백으로 나눠 --allow-host로 넘김)
다른 기기(Windows, Android)에는 서버 이름을 자동으로 넣을 수 없어서 서버가 출력한 주소를 보고 바꾸게 한다. rustup은 -y를 붙이지 않으면 질문에서 멈춘다.

In the code: Vectio/README.md, Vectio/deploy/vectio.env.example

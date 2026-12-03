---
title: "앱의 파일 인자 업로드는 허브 주소를 앱 설정 파일에서 먼저 읽고 VECTIO_URL은 대체로만 쓴다"
author: Byunjongwon
date: 2026-12-03
branch: claude/vectio-background-upload-mode-f13c42
cost: { minutes: 1, tokens: 3386 }
id: l-e70f144f
scope: repo
status: active
src: agent
---

## Decided
데스크톱 앱을 파일 경로 인자로 실행하면 창 없이 올리고 알림만 띄운 뒤 끝낸다. 앱은 허브 주소를 환경변수가 아니라 자체 설정 파일에 저장하므로, 이 모드도 설정 파일을 먼저 읽고 없을 때만 `VECTIO_URL`을 쓴다. 탐색기·Finder가 실행한 프로세스는 터미널 환경변수를 받지 못해 환경변수만 보면 "허브 주소가 없습니다"로 실패하기 때문이다. 업로드·알림 로직은 CLI의 `share`를 공개해 재사용한다. 복제하면 알림·오류 처리가 두 곳에서 어긋나기 때문이다.

## Tried and ruled out
Tauri 앱 핸들로 설정 경로를 구하는 방식은 쓸 수 없다. 핸들은 창을 만드는 빌더가 만든 뒤에야 생기는데 이 모드는 그 전에 끝나야 하기 때문이다. 대신 OS별 설정 디렉터리를 직접 계산하고, `tauri.conf.json`의 identifier와 달라지면 단위 테스트가 실패하게 했다.

## Watch out
In the code: `vectio-app/src/settings.rs`의 `config_dir()`는 Tauri의 `app_config_dir`와 같은 위치여야 한다. identifier를 바꾸고 이 값을 안 바꾸면 앱은 저장된 주소를 못 찾고 `VECTIO_URL`로 대체되어 엉뚱한 허브에 올릴 수 있다. 관련 파일은 `vectio-app/src/share.rs`, `vectio-cli/src/cli/share.rs`이고 알림은 `VECTIO_NO_NOTIFY`로 끈다. Windows SendTo와 토스트는 실제 환경에서 미검증이다.

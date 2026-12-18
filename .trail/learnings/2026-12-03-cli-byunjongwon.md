---
title: "데스크톱 앱 설치 하나로 CLI와 우클릭 공유까지 넣고, 허브 주소는 앱 설정 한 곳에서 읽는다"
author: Byunjongwon
date: 2026-12-03
branch: feature/vectio-unified-desktop-install
cost: { minutes: 15, tokens: 249722 }
id: l-800aa155
scope: repo
status: active
src: agent
touches:
  - Vectio/CLAUDE.md
  - Vectio/README.md
  - Vectio/SETUP.md
  - Vectio/.gitignore
  - Vectio/deploy/build-desktop.ps1
  - Vectio/deploy/build-desktop.sh
  - Vectio/deploy/macos-quick-action.sh
  - Vectio/vectio-app/macos/Info.plist.in
  - Vectio/vectio-app/macos/document.wflow.in
  - Vectio/vectio-app/src/integration.rs
---

## Decided
Mac·Windows는 앱 설치 한 번으로 앱, CLI(vectio), 우클릭 공유를 함께 깐다. 사용자가 CLI·우클릭·앱을 따로 설치하고 주소를 두 곳(VECTIO_URL, 앱 settings.json)에 넣는 게 너무 불편하다고 했기 때문이다.
CLI는 Tauri sidecar(externalBin)로 번들에 넣는다. Windows는 NSIS 훅이 integrate.ps1로 PATH·보내기를 등록·제거하고, macOS는 앱이 실행될 때 ~/.local/bin 링크·PATH·빠른 동작을 등록한다(.app 복사 설치에는 설치 단계가 없어서).
CLI는 VECTIO_URL을 우선하고 없으면 앱 설정을 읽는다. 앱 --share는 앱 설정을 우선한다(기존 결정 유지).

## Tried and ruled out
externalBin을 tauri.conf.json에 바로 넣기: tauri-build가 binaries/vectio-<target>이 없으면 cargo build·clippy --workspace부터 실패한다. 그래서 tauri.bundle.conf.json에 두고 빌드 스크립트만 --config로 병합한다.
Windows PATH를 [Environment]::SetEnvironmentVariable로 쓰기: %VAR% 항목이 풀린 REG_SZ로 저장된다. 레지스트리 API로 DoNotExpandEnvironmentNames로 읽고 원래 종류로 쓴다.

## Watch out
CLI 통합 테스트는 HOME·APPDATA·XDG_CONFIG_HOME을 바꿔야 한다. 안 그러면 개발자 기기의 앱 설정을 읽어 실제 허브에 접속한다.
Windows 훅·integrate.ps1·build-desktop.ps1은 macOS에서 실행해 보지 못했다. Windows에서 설치·제거로 확인해야 한다.

In the code: Vectio/vectio-core/src/settings.rs, Vectio/vectio-core/src/client.rs (from_env), Vectio/vectio-app/src/integration.rs, Vectio/vectio-app/windows/, Vectio/vectio-app/tauri.bundle.conf.json, Vectio/deploy/build-desktop.sh, Vectio/deploy/build-desktop.ps1

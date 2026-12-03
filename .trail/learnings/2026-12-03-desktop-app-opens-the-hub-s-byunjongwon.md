---
title: "Desktop app opens the hub's own page instead of calling the hub API from the bundled UI"
author: Byunjongwon
date: 2026-12-03
branch: claude/vectio-cargo-workspace-1b02e5
cost: { minutes: 26, tokens: 381027 }
id: l-a04c3aa6
scope: repo
status: active
src: agent
touches:
  - Vectio/CLAUDE.md
  - Vectio/Cargo.lock
  - Vectio/Cargo.toml
  - Vectio/README.md
  - Vectio/SETUP.md
  - Vectio/vectio-cli/Cargo.toml
  - Vectio/vectio-cli/src/cli/clipboard.rs
  - Vectio/deploy/macos-quick-action.sh
  - Vectio/deploy/macos-share.sh
---

## Decided
The Tauri desktop app (vectio-app) points its main window at the hub URL itself. The bundled web-ui copy is only the first-run "enter hub address" screen. Because the page is same-origin with the hub, the server's Host/Origin checks, its per-request CSP and its no-CORS rule all stay unchanged.
IPC is opened to the hub page at runtime (add_capability on that origin only) and grants just the copy_image command. The bundled setup page gets only get_server_url / set_server_url.
Finder 빠른 동작은 등록 스크립트가 워크플로 번들(Info.plist + document.wflow)을 직접 써서 만든다. Automator 화면 설명으로 안내했더니 사용자가 그 설명만으로는 등록할 수 없었기 때문이다. 메뉴 이름·기본 셸(/bin/zsh)·입력 전달 방식이 화면 언어와 macOS 버전마다 달라 글로는 정확히 안내할 수 없다.
데스크톱 앱 모드(--app)를 둔 이유: 앱이 허브 주소를 자기 설정에서 읽어서 CLI 설치와 주소 파일 없이도 공유할 수 있기 때문이다.

## Tried and ruled out
Serving web-ui from the app and calling the hub cross-origin. It would need CORS plus an Origin allow-list for tauri://localhost / http://tauri.localhost on the server, which goes against the project's security rules (no broad CORS, strict Origin).

## Watch out
- Tauri does not add its own nonce to tags that already have a nonce attribute. The bundled index.html keeps the literal __NONCE__, so the app CSP must allow 'nonce-__NONCE__' or the setup page loses its script and styles.
- The hub page CSP (connect-src 'self') blocks Tauri's ipc:// fetch, so invoke falls back to postMessage. Keep IPC payloads small JSON. Don't send large binary blobs from the hub page.
- The hub page's HTML must not contain literal http:// or https:// strings; vectio-cli/tests/http_ui.rs fails on them.
- default-members leaves out vectio-app, so plain cargo build/test on the Ubuntu server doesn't need WebKitGTK. Use --workspace to include the app.

In the code: Vectio/vectio-app/src/window.rs (create_main, grant), Vectio/vectio-app/tauri.conf.json (csp), Vectio/web-ui/index.html (setupMode), Vectio/Cargo.toml (default-members)
- Finder 전용으로 하지 않으면 다른 앱 서비스 메뉴에도 뜨므로 Info.plist에 NSRequiredContext.NSApplicationIdentifier=com.apple.finder를 넣는다. inputMethod 1이 "인자로" 전달이고, 0이면 파일이 stdin으로 와서 vectio-share가 "올릴 파일이 없습니다"로 실패한다.
- Finder 메뉴 노출은 자동 확인이 안 되므로 동작은 `automator -i <파일> <워크플로>`로 확인한다(가짜 HOME + 로컬 vectio serve로 업로드까지 확인함).

In the code: Vectio/deploy/macos-quick-action.sh (--url, --app, --uninstall), Vectio/deploy/macos-share.sh, SETUP.md 4절 macOS

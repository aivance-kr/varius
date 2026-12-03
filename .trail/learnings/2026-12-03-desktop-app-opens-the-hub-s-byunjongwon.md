---
title: "Desktop app opens the hub's own page instead of calling the hub API from the bundled UI"
author: Byunjongwon
date: 2026-12-03
branch: claude/vectio-cargo-workspace-1b02e5
cost: { minutes: 25, tokens: 378794 }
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
---

## Decided
The Tauri desktop app (vectio-app) points its main window at the hub URL itself. The bundled web-ui copy is only the first-run "enter hub address" screen. Because the page is same-origin with the hub, the server's Host/Origin checks, its per-request CSP and its no-CORS rule all stay unchanged.
IPC is opened to the hub page at runtime (add_capability on that origin only) and grants just the copy_image command. The bundled setup page gets only get_server_url / set_server_url.

## Tried and ruled out
Serving web-ui from the app and calling the hub cross-origin. It would need CORS plus an Origin allow-list for tauri://localhost / http://tauri.localhost on the server, which goes against the project's security rules (no broad CORS, strict Origin).

## Watch out
- Tauri does not add its own nonce to tags that already have a nonce attribute. The bundled index.html keeps the literal __NONCE__, so the app CSP must allow 'nonce-__NONCE__' or the setup page loses its script and styles.
- The hub page CSP (connect-src 'self') blocks Tauri's ipc:// fetch, so invoke falls back to postMessage. Keep IPC payloads small JSON. Don't send large binary blobs from the hub page.
- The hub page's HTML must not contain literal http:// or https:// strings; vectio-cli/tests/http_ui.rs fails on them.
- default-members leaves out vectio-app, so plain cargo build/test on the Ubuntu server doesn't need WebKitGTK. Use --workspace to include the app.

In the code: Vectio/vectio-app/src/window.rs (create_main, grant), Vectio/vectio-app/tauri.conf.json (csp), Vectio/web-ui/index.html (setupMode), Vectio/Cargo.toml (default-members)

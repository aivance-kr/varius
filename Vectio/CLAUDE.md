# Vectio 프로젝트 가이드

> 저장소 공통 규칙은 [`../CLAUDE.md`](../CLAUDE.md)에서 상속된다(PR 없이 직접 머지, CI/CD 없음·로컬 검증).
> 이 파일은 `Vectio/` 프로젝트 고유의 스택·아키텍처·규칙만 다룬다.
> Rust 프로젝트이므로 전역 PHP 규칙(코드 스타일·PHPStan·PHPUnit·타임존 등)은 적용하지 않는다.

## 프로젝트 개요

Tailscale 내부망에서 웹 브라우저와 CLI로 파일과 클립보드를 초고속 공유하는 Rust 기반 셀프호스팅 허브.

> A fast, self-hosted file and clipboard sharing hub over Tailscale, built in Rust with both Web UI and CLI.

- **목적**: 같은 tailnet에 속한 서버와 PC 사이의 파일·클립보드 공유. 공인 인터넷 공개 서비스가 아니다.
- **형태**: 바이너리 하나(`vectio`)가 서버(`serve`)와 CLI 클라이언트(`push`/`pull`/`list`)를 겸한다.
  선택 기능으로 macOS·Windows 데스크톱 앱(`vectio-app`, Tauri v2)이 있다. 앱 설치 한 번으로 CLI(sidecar)와 우클릭 공유가 함께 설치되고,
  허브 주소는 앱 설정 한 곳에 저장한다(아래 "데스크톱 앱" 참고).
- **클립보드**: 텍스트와 이미지를 명시적으로 올리고 받는다. OS 클립보드 자동 동기화는 하지 않는다.
- **실행 환경**: 서버는 우분투 서버에서 systemd로 상주한다. 클라이언트(CLI·웹)는 macOS, Windows, 우분투 서버를 모두 지원한다.
- **현재 상태**: 구현 완료. 로컬 검증(macOS, Docker `rust:1.89`)은 통과했고 실제 환경 항목은 README의 "검증 현황"에 미확인으로 기록했다. 세부 설계는
  [설계 문서](docs/superpowers/specs/2026-12-01-vectio-design.md)를 따르고, 거기에 없는 사용자 결정은 확인 후 반영한다.

## 문서 구성

| 문서 | 내용 |
|---|---|
| [`README.md`](README.md) | 소개·기능·동작 구조, 설치 가이드 안내, 웹 UI·CLI 사용법, 기술 스택, 보안, 검증 현황 |
| [`SETUP.md`](SETUP.md) | 설치 가이드: 준비물, 우분투 서버 설치·systemd 등록, 다른 기기 접속, CLI 설치, 서버 설정·갱신, HTTPS, 문제 해결 |
| `CLAUDE.md` | 이 파일. 스택·아키텍처·구현 규칙·로컬 검증 |
| [설계 문서](docs/superpowers/specs/2026-12-01-vectio-design.md) | 승인된 세부 설계 |

- 설치·배포 절차(명령, 기본 포트, `deploy/` 스크립트 동작, 문제 해결)가 바뀌면 `SETUP.md`를 고친다.
  사용법(명령 옵션, 웹 UI 동작)이 바뀌면 `README.md`를 고친다. 두 문서에 같은 내용을 중복해 쓰지 않고 링크로 잇는다.
- `SETUP.md`의 명령은 그대로 복사해 실행해도 성공해야 한다. 고쳐 써야 하는 자리표시자를 남기지 않고,
  환경마다 다른 값(호스트 이름, Tailscale IP, 포트)은 명령 안에서 읽어 온다.
- 검증 현황이 바뀌면 `README.md`의 "검증 현황" 날짜와 항목을 갱신한다.

## 기술 스택 (확정)

| 크레이트 | features | 용도 |
|---|---|---|
| `clap` | `derive` | `serve`·`push`·`pull`·`list` 서브커맨드, 파이프(`stdin`) 입력 처리 |
| `axum` | `multipart`, `macros` | 웹 UI 서빙, 대용량 파일 스트리밍 수신, SSE(`axum::response::Sse`) 실시간 푸시 |
| `tokio` | `full` | 비동기 I/O(`tokio::fs::File`), 만료 파일 백그라운드 삭제(`tokio::time::interval`) |
| `tokio-util` | `io` | 파일 스트림(`ReaderStream`)을 응답 바디로 메모리 부하 없이 직결 |
| `reqwest` | `multipart`, `stream` | CLI에서 파일을 메모리에 다 올리지 않고 디스크에서 바로 스트리밍 전송 |
| `rust-embed` | — | 루트 `web-ui/index.html`을 컴파일 시 바이너리에 포함해 단일 실행 파일로 빌드 |
| `arboard` | `wayland-data-control` | CLI에서 OS 클립보드의 텍스트·이미지 읽기/쓰기 |
| `image` | `png`(기본 features 끔) | 클립보드 RGBA ↔ PNG 변환 |
| `futures-util` | — | 스트림 변환(`TryStreamExt::map_err` 등) |
| `unicode-normalization` | — | 파일명 NFC 정규화(macOS와 Windows/Linux 간 한글 파일명 일치) |
| `serde` | `derive` | API·메타데이터 직렬화 |
| `serde_json` | — | `meta.json`, API 응답 |
| `uuid` | `v4`, `v7` | 항목 ID(v7), CSP nonce(v4) |
| `tempfile` | — | CLI 다운로드 임시 파일, 테스트 임시 디렉터리 |
| `tauri` | 데스크톱만 `tray-icon` | 데스크톱 앱 창(WebView)·트레이·IPC(`vectio-app`) |
| `tauri-build` | — | 앱 빌드 스크립트, 앱 명령 권한(`allow-<명령>`) 생성 |
| `tauri-plugin-notification` | — | 새 항목 OS 토스트 알림 |
| `tauri-plugin-global-shortcut` | — | `Alt+V`/`Option+V` 창 토글(데스크톱만) |

루트 `Cargo.toml`의 `[workspace.dependencies]` 기준(2026-12-01에 `cargo check`로 macOS arm64에서 컴파일을 확인.
Linux 빌드는 Docker `rust:1.89`에서 확인, Windows 빌드는 미검증):

```toml
[workspace.dependencies]
arboard = { version = "3.7.0", features = ["wayland-data-control"] }
axum = { version = "0.8.9", features = ["multipart", "macros"] }
clap = { version = "4.6.10", features = ["derive"] }
futures-util = "0.3.34"
image = { version = "0.25.10", default-features = false, features = ["png"] }
reqwest = { version = "0.13.5", features = ["multipart", "stream"] }
rust-embed = "8.14.0"
serde = { version = "1.0.229", features = ["derive"] }
serde_json = "1.0.154"
tempfile = "3.27.0"
tokio = { version = "1.54.1", features = ["full"] }
tokio-util = { version = "0.7.20", features = ["io"] }
unicode-normalization = "0.1.26"
uuid = { version = "1.29.3", features = ["v4", "v7"] }
# 데스크톱 앱(vectio-app)
tauri = "2.13.0"
tauri-build = "2.8.0"
tauri-plugin-global-shortcut = "2.4.1"
tauri-plugin-notification = "2.8.1"
```

- Cargo 워크스페이스다. 버전·에디션·최소 Rust 버전과 의존성 버전은 루트 `Cargo.toml`의 `[workspace.package]`·`[workspace.dependencies]`에서
  한 번만 정하고, 각 크레이트는 `xxx.workspace = true`로 가져온다. 크레이트별로 실제 쓰는 의존성만 선언한다.
- 바이너리 이름은 소문자 `vectio`(패키지 `vectio-cli`), 에디션은 2024, 최소 Rust 버전은 1.89(`uuid`와 표준 라이브러리 `File::try_lock` 기준).
  `vectio-app`만 Tauri 2.13 요구에 따라 1.92다.
- `default-members`는 `vectio-core`·`vectio-cli`다. 루트에서 인자 없는 `cargo build`·`cargo test`는 앱을 빌드하지 않으므로
  우분투 서버 빌드에 WebKitGTK 같은 WebView 시스템 라이브러리가 필요 없다. 앱까지 다루려면 `--workspace`나 `-p vectio-app`을 붙인다.
- 실행 파일이므로 `Cargo.lock`을 커밋하고 `target/`은 gitignore한다.
- `reqwest` 기본 TLS가 `aws-lc-sys`를 끌어오므로 빌드에 C 컴파일러가 필요하다.
- 웹 UI는 루트 `web-ui/index.html` 한 파일(바닐라 HTML/CSS/JS)로 유지한다. 프런트엔드 빌드 도구를 들이지 않고,
  외부 CDN에 의존하지 않는다.
- 위 목록 밖의 크레이트는 필요해진 시점에 이유를 밝히고 추가한다.

## 사용 시나리오 (확정)

### 서버

```bash
vectio serve --bind "$(tailscale ip -4):18080" --ttl 24h --allow-host martin-server
```

- `--bind`는 여러 번 지정할 수 있다. 기본 구성은 Tailscale IPv4 주소 하나이며, HTTPS 구성에서는 루프백을 추가한다.
- `--bind`는 Tailscale IPv4 주소와 포트, `--ttl`은 항목 만료 시간이다. 포트 18080, 만료 24시간을 기준 구성으로 한다.
- `--allow-host`는 `Host` 헤더로 허용할 MagicDNS 이름이다. 여러 번 지정할 수 있고, 바인딩한 주소는 항상 허용한다.
  짧은 이름과 전체 이름(`martin-server.<tailnet>.ts.net`)은 서로 다른 값이므로 쓰는 이름을 모두 등록한다.
- 바인딩은 IP로, 접속은 MagicDNS 이름으로 한다.
- 웹 UI와 API를 같은 포트에서 제공한다.
- Tailscale이 올라오기 전에는 해당 주소에 바인딩할 수 없다. 실패를 명확한 오류로 알리고
  `0.0.0.0`으로 대체하지 않는다.

#### HTTPS (선택, 웹 UI 이미지 복사에 필요)

HTTP 직접 접속을 유지하면서 `tailscale serve`로 HTTPS를 함께 제공한다. TLS는 Tailscale이 종료하고 Vectio는 TLS를 구현하지 않는다.

```
vectio serve --bind "$(tailscale ip -4):18080" --bind 127.0.0.1:18080 --ttl 24h --allow-host martin-server --allow-host martin-server.<tailnet>.ts.net
```

```bash
sudo tailscale serve --bg 18080
```

- Tailscale 문서상 프록시 대상은 `http://127.0.0.1`만 지원하므로 루프백 바인딩이 필요하다.
- 접속 주소는 `https://martin-server.<tailnet>.ts.net`이다. 인증서는 전체 이름에만 유효하므로 짧은 이름으로는 HTTPS에
  접속할 수 없다. CLI도 `VECTIO_URL`에 이 주소를 쓸 수 있다.
- `--bg`로 등록하면 재부팅 후에도 유지된다. 해제는 `sudo tailscale serve --https=443 18080 off`로 한다.
- 사전 조건: Tailscale 관리 콘솔 DNS 페이지에서 MagicDNS와 HTTPS Certificates를 켠다.
- **HTTPS 인증서를 발급하면 서버 이름과 tailnet DNS 이름이 공개 Certificate Transparency 로그에 남는다.**
  되돌릴 수 없으므로 기기 이름에 민감한 정보가 있으면 먼저 이름을 바꾼다.
- HTTPS는 선택 기능이다. 설정하지 않아도 HTTP로 이미지 복사를 제외한 모든 기능이 동작해야 한다.
- 구현 시 프록시를 거친 `Host`·`Origin` 값, SSE 즉시 전달, 1GB 업로드를 실제 환경에서 확인한다.

### CLI

서버 주소는 환경변수 `VECTIO_URL`로 지정한다(없으면 데스크톱 앱 설정의 주소). IP보다 **MagicDNS 이름**(예: `http://martin-server:18080`)을 기본으로 안내한다.
IP가 바뀌어도 유효하고 입력하기 쉽다. 호스트명은 환경마다 다르므로 바이너리에 하드코딩하지 않는다.

| 명령 | 동작 |
|---|---|
| `cat error.log \| vectio push` | `stdin`을 텍스트 항목으로 전송 |
| `vectio push "문자열"` | 인자를 텍스트 항목으로 전송 |
| `vectio push ./build.tar.gz` | 파일을 멀티파트 스트리밍으로 업로드 |
| `cat shot.png \| vectio push` | `stdin`의 이미지를 이미지 항목으로 전송 |
| `vectio push --clipboard` | OS 클립보드의 텍스트 또는 이미지를 전송 |
| `vectio pull --clipboard` | 가장 최근 텍스트 또는 이미지 항목을 OS 클립보드에 넣기 |
| `vectio pull` | **가장 최근 텍스트** 항목을 `stdout`으로 출력 |
| `vectio list` | 항목 목록 출력 |
| `vectio share <파일>...` / `vectio <파일>` | 화면 없이 업로드 후 OS 알림으로 결과 표시(`VECTIO_NO_NOTIFY`로 끔). 앱을 설치하면 우클릭이 앱 `--share`로 연결된다. 앱 없이 쓸 때는 `deploy/windows-sendto.ps1`·`deploy/macos-quick-action.sh`(+`macos-share.sh`)가 연결 |
| `vectio pull --file build.tar.gz` | 이름으로 파일을 내려받기 |

- **`stdin` 자동 감지**: `std::io::IsTerminal`로 판별한다. 우선순위는 ① `--clipboard` ② 위치 인자 ③ `stdin` 순이다.
  인자가 없고 `stdin`이 터미널이 아니면 읽어서 전송하고, 터미널이면 기다리지 않고 사용법 오류로 끝낸다.
  cron·systemd·ssh에서는 `stdin`이 터미널이 아닐 수 있으므로, 인자가 있으면 `stdin`을 읽지 않는다.
- `stdin` 내용은 앞부분 시그니처로 이미지(PNG/JPEG/GIF/WebP) 여부를 판별하고, 아니면 UTF-8 텍스트로 취급한다.
  둘 다 아니면 오류로 알린다(`--name`을 지정하면 파일로 전송). 빈 입력은 전송하지 않는다.
- `push` 인자는 **존재하는 파일이면 파일, 아니면 텍스트**로 처리한다. 경로 오타가 텍스트로 전송될 수 있으므로
  무엇으로 보냈는지 `stderr`에 표시한다.
- `pull`은 파이프(`vectio pull | pbcopy`)로 쓰이므로 `stdout`에는 내용만 원본 그대로 출력한다.
  줄바꿈을 덧붙이지 않고, 안내와 오류는 `stderr`로 보낸다.
- 같은 이름의 파일이 여럿이면 가장 최근 항목을 받는다.
- 실패하면 0이 아닌 종료 코드를 반환한다. `VECTIO_URL`이 없을 때는 설정 방법을 안내한다.

### 웹 UI

- 텍스트·이미지·파일을 **하나의 타임라인**에 표시한다(이미지는 미리보기 포함). CLI로 올린 항목도 SSE로 즉시 나타난다.
- 텍스트: 입력창에 붙여넣어 전송하고, 항목마다 원클릭 복사 버튼을 둔다.
- 이미지: 캡처 이미지를 페이지에 붙여넣으면 업로드된다. 복사는 HTTPS 접속에서 원클릭으로 제공하고, HTTP에서는 다운로드나
  브라우저의 "이미지 복사" 메뉴를 쓴다.
- 파일: 화면 어디에나 드래그 앤 드롭하면 즉시 업로드한다. 모바일에서는 파일 선택 버튼으로 올리고
  터치 한 번으로 내려받는다.

## 아키텍처

```
[브라우저] ──HTTP / SSE──┐
                         ├── tailnet ──▶ [vectio serve (axum)] ──▶ 로컬 디스크
[CLI push/pull/list] ────┘                        └─ 만료 정리 태스크(tokio interval)
```

- **업로드**: `multipart` 필드를 `StreamReader` + `tokio::io::copy`로 임시 파일에 청크 단위로 쓰고, 완료 후 같은 파일시스템 안에서 `rename`한다.
- **HTTPS(선택)**: 브라우저 → `tailscale serve`(TLS 종료) → `127.0.0.1:18080`.
- **다운로드**: `tokio::fs::File` → `ReaderStream` → `axum::body::Body::from_stream`.
- **실시간 알림**: 항목이 추가·삭제되면 SSE로 접속 중인 브라우저에 알린다.
- **만료 정리**: 백그라운드 태스크가 주기적으로 만료 항목을 삭제한다.

### 디렉터리 구조

```
Vectio/
├── Cargo.toml          # [workspace] members = ["vectio-core", "vectio-cli"], 공용 의존성 버전
├── Cargo.lock
├── README.md           # 소개·사용법
├── SETUP.md            # 설치 가이드
├── web-ui/index.html   # vectio-cli가 rust-embed로 포함하는 웹 UI
├── deploy/             # install.sh, serve.sh, vectio.service.in, vectio.env.example, 데스크톱 통합 빌드(build-desktop.sh, build-desktop.ps1), 앱 없는 우클릭 공유(windows-sendto.ps1, macos-quick-action.sh, macos-share.sh)
├── docs/               # 설계 문서
├── vectio-app/         # 데스크톱 앱(Tauri v2). tauri.conf.json, tauri.bundle.conf.json(CLI sidecar), tauri.windows.conf.json(NSIS 훅), build.rs, capabilities/, icons/
│   ├── windows/        # hooks.nsh, integrate.ps1(설치 시 PATH·보내기 등록/제거)
│   ├── macos/          # 빠른 동작 워크플로 템플릿(Info.plist.in, document.wflow.in). 앱과 macos-quick-action.sh가 함께 쓴다
│   └── src/            # lib.rs(진입), settings(앱 전용 도움), hub(공유 상태), window, commands, notify(SSE 알림), desktop(트레이·단축키·arboard), integration(macOS 연동), share(--share)
├── vectio-core/        # 라이브러리 크레이트
│   └── src/
│       ├── client.rs   # 허브 API 클라이언트(reqwest): 목록, 업로드, 원본, 삭제, SSE 구독
│       ├── clipboard.rs# OS 클립보드(arboard) 트레이트·구현, RGBA ↔ PNG
│       ├── model.rs    # API JSON 타입
│       ├── names.rs / sniff.rs / units.rs  # 파일명 정리, 이미지 판별, 크기·기간
│       └── error.rs    # 라이브러리 오류(vectio_core::Error)
└── vectio-cli/         # 바이너리 크레이트(실행 파일 vectio, 테스트용 lib vectio_cli)
    ├── src/
    │   ├── main.rs     # 진입점
    │   ├── cli/        # clap 명령 분기, push / pull / list, --clipboard 흐름, 다운로드 저장
    │   └── server/     # 라우터, 핸들러, SSE, 저장소, 만료 정리, 웹 UI 서빙
    └── tests/          # 통합 테스트(실제 서버를 띄움)
```

- `vectio-core`는 axum·clap·tokio에 의존하지 않는다. 서버가 아닌 다른 클라이언트(GUI 등)가 그대로 가져다 쓸 수 있게
  HTTP 클라이언트·모델·클립보드만 둔다. 오류는 메시지 하나를 담은 `vectio_core::Error`이고,
  `vectio-cli`는 `From<vectio_core::Error> for CliError`로 실행 오류(종료 코드 1)로 바꾼다.
- 서버(`vectio-cli/src/server`)도 `vectio_core::{model, names, sniff, units}`를 쓴다. API 타입은 한 곳에만 둔다.
- `cargo install`은 `cargo install --path vectio-cli --locked`로 한다. 빌드 산출물은 루트 `target/release/vectio`다.
- `vectio-core`의 `arboard`는 Android·iOS가 아닐 때만 의존한다(`clipboard::system`도 같은 조건). PNG 변환(`to_png` 등)은 모든 플랫폼에 있다.

### 데스크톱 앱 (`vectio-app`)

- **허브 페이지를 그대로 연다.** 주소가 있으면 메인 창을 허브 URL(`WebviewUrl::External`)로 띄운다. 같은 출처라서 서버의
  `Host`·`Origin`·CSP 검사를 바꾸지 않고, CORS도 열지 않는다. 앱에 포함된 `web-ui/index.html`(`frontendDist`)은
  `window.__TAURI_INTERNALS__`가 있고 주소가 `tauri://localhost`·`http://tauri.localhost`일 때 주소 설정 화면만 보여 준다.
  서버는 요청마다 `__NONCE__`를 바꾸지만 앱에 포함된 파일은 그대로이므로, 앱 CSP(`tauri.conf.json`)에 `'nonce-__NONCE__'`를 넣어 허용한다
  (Tauri는 이미 `nonce`가 있는 태그에 자기 nonce를 넣지 않는다).
- **IPC 권한은 최소로.** `build.rs`의 `AppManifest`로 앱 명령마다 `allow-<명령>` 권한을 만든다. 앱 포함 페이지는
  `capabilities/default.json`으로 `get_server_url`·`set_server_url`만, 허브 페이지는 실행 중 `add_capability`로 그 origin(`<origin>/*`)에
  `copy_image`만 연다. 허브 페이지 CSP의 `connect-src 'self'` 때문에 IPC는 postMessage 경로로 간다(Tauri 자동 대체).
- 설정은 앱 설정 디렉터리의 `settings.json`(`server_url`)에 둔다. 주소는 `http`/`https`, 루트 경로만 받는다(웹 UI가 `/api/v1`을 절대 경로로 부른다).
  저장 전 목록 1개를 받아 접속을 확인한다.
- **창 닫기는 숨기기**(`CloseRequested`에서 `prevent_close` + `hide`), 종료는 트레이 메뉴의 `exit`만. `ExitRequested{code: None}`은 막는다.
  macOS Dock 아이콘 클릭(`RunEvent::Reopen`)은 창을 다시 보인다.
- 웹 UI의 끌어다 놓기 업로드가 되도록 창에서 `disable_drag_drop_handler()`를 쓴다.
- **알림**: 백그라운드 태스크가 `vectio_core::client::Client::subscribe`로 SSE를 구독하고, 끊기면 2초부터 60초까지 늘려 재연결한다.
  창을 보고 있거나(보임+포커스) 앱이 트레이 전송으로 올린 항목이면 알리지 않는다. 알림에는 종류·이름·크기만 넣고 텍스트 미리보기는 넣지 않는다.
- 이미지 복사는 원본을 최대 100MB까지 받아 `clipboard::to_png`로 PNG로 바꾼 뒤 `arboard`로 넣는다(HTTP 접속에서도 된다).
- 데스크톱 전용 코드(트레이, 단축키, arboard)는 `#[cfg(desktop)]`의 `desktop.rs`에, 의존성은
  `[target.'cfg(not(any(target_os = "android", target_os = "ios")))'.dependencies]`에 둔다. `lib.rs`의 `run()`은 모바일 진입점을 겸한다.
- 앱 번들은 `deploy/build-desktop.sh`(macOS)·`deploy/build-desktop.ps1`(Windows)로 만든다. 개발 실행은 루트에서 `cargo run -p vectio-app`.
- **설치 한 번으로 앱·CLI·우클릭.** CLI(`vectio`)는 Tauri sidecar(`externalBin`)로 번들에 들어간다. `externalBin`은 `tauri.bundle.conf.json`에만 두고
  빌드 스크립트가 `cargo tauri build --config tauri.bundle.conf.json`으로 병합한다. 기본 설정에 넣으면 `vectio-app/binaries/vectio-<target>`이
  없는 `cargo build --workspace`·`clippy`가 `tauri-build` 단계에서 실패한다. `binaries/`는 gitignore.
  - Windows: NSIS 훅(`NSIS_HOOK_POSTINSTALL`/`PREUNINSTALL`)이 설치 폴더의 `integrate.ps1`을 불러 사용자 PATH(`REG_EXPAND_SZ` 유지)와
    SendTo 바로가기(`vectio-app.exe --share`)를 만들고 지운다. 훅은 `$0`을 보존하고 실패해도 설치를 막지 않는다.
  - macOS: 앱이 실행될 때마다(번들 안에서만) `integration.rs`가 `~/.local/bin/vectio` 링크, 셸 설정에 PATH, 빠른 동작을 확인하고 바뀐 것만 쓴다.
    사용자가 둔 일반 파일 `~/.local/bin/vectio`는 덮어쓰지 않는다.
- **허브 주소는 한 곳.** 앱 설정 파일 형식·경로는 `vectio_core::settings`에 있다. CLI(`Client::from_env`)는 `VECTIO_URL`을 우선하고, 없으면 앱 설정을 읽는다.
  앱 `--share`는 앱 설정을 우선한다. 설정 파일이 손상됐거나 주소가 잘못됐으면 다른 주소로 넘어가지 않고 실패한다.
  CLI 통합 테스트는 `HOME`·`APPDATA`·`XDG_CONFIG_HOME`을 바꿔 개발자 기기의 앱 설정을 읽지 않게 한다.

## 구현 규칙

### 스트리밍

- **파일 전체를 메모리에 올리지 않는다.** 서버·CLI 모두 파일 전송 경로에서 `Vec<u8>`로 통째로 읽는
  `tokio::fs::read`, `Field::bytes()`, `Response::bytes()`를 쓰지 않는다.
- **서버 수신**: `Multipart`의 `Field`는 `AsyncRead`가 아니라 `Stream`이다. `map_err(io::Error::other)` 후
  `tokio_util::io::StreamReader`로 감싸야 `tokio::io::copy`로 디스크에 바로 쓸 수 있다.
  감싸기 전의 청크 스트림에서 항목 상한 검사와 전체 용량 예약을 하고, 넘으면 임시 파일을 지우고 거부한다.
- **CLI 송신**: `tokio::fs::File` → `ReaderStream` → `reqwest::Body::wrap_stream`.
- **CLI 수신**: `Response::bytes_stream()`(또는 `chunk()`)으로 받아 임시 파일에 쓰고 완료 후 `rename`한다.
- axum의 기본 요청 바디 제한은 **2MB**다. 업로드 라우트에는 `DefaultBodyLimit::max`로 최대 항목 크기 + 64KB를 지정하고,
  항목 크기는 위 방식으로 강제한다. `disable()`은 쓰지 않으며 `kind`·`name` 필드도 길이를 제한해 읽는다.
- 업로드가 중단되거나 실패하면 임시 파일을 지운다. 비정상 종료로 남은 임시 파일은 기동 시 정리한다.
- CLI 파일 업로드는 `reqwest::multipart::Part::stream_with_length`로 길이를 함께 보낸다.
  `stdin` 파이프는 길이를 알 수 없으므로 길이 없는 스트림으로 보낸다.

### SSE

- 이벤트에는 목록 갱신에 필요한 메타데이터만 담는다. 파일 본문은 싣지 않는다.
- 연결이 끊기거나 수신이 밀려 이벤트를 놓칠 수 있다. 클라이언트는 재연결 시 목록을 다시 조회한다.
- `KeepAlive`를 켜서 유휴 연결이 끊기지 않게 한다.

### 웹 UI

- **`navigator.clipboard`는 보안 컨텍스트(HTTPS 또는 `localhost`)에서만 동작한다.** HTTP 접속 주소인
  `http://martin-server:18080`이나 `http://100.x.y.z:18080`에서는 쓸 수 없다.
  텍스트 원클릭 복사는 `navigator.clipboard`가 있으면 사용하고, 없으면 클릭 핸들러 안에서
  임시 `textarea` 선택 + `document.execCommand('copy')`로 처리한다. 둘 다 실패하면 텍스트를 선택 상태로 만들어
  수동 복사를 안내한다. 실제 HTTP 주소와 모바일 브라우저에서 반드시 확인한다.
- 텍스트·이미지 붙여넣기는 `paste` 이벤트의 `clipboardData`로 처리한다. 이 방식은 HTTP에서도 동작한다.
- 이미지 복사는 `navigator.clipboard.write` + `ClipboardItem`이 필요해 HTTP에서는 불가능하다.
  HTTPS 접속에서는 복사 버튼을, 사용할 수 없으면 복사 버튼 대신 다운로드를 제공한다. `ClipboardItem`에는 PNG로 변환해 넣는다.
- `rust-embed`는 디버그 빌드에서 기본적으로 디스크의 파일을 읽는다. 단일 바이너리 동작은 릴리스 빌드로 확인한다.

### OS 클립보드 (CLI)

- OS 클립보드 이미지는 `arboard`의 RGBA 데이터를 `image`로 PNG로 변환해 전송한다. 파이프·웹으로 올린 JPEG/GIF/WebP는
  변환하지 않고 원본 그대로 저장한다.
- 이름이 없는 이미지(클립보드·`stdin`·붙여넣기)에는 서버가 파일명을 부여해 `list`에 표시하고 `pull --file`로 받을 수 있게 한다.
- PNG 디코딩에는 크기·메모리 제한(`image::Limits`)을 건다(압축 폭탄 방지).
- PNG가 아닌 이미지 항목은 `pull --clipboard`에서 지원하지 않는다고 알리고 `pull --file`을 안내한다.
- `arboard`는 동기 API이므로 `spawn_blocking`에서 호출한다.
- **우분투 서버에는 보통 디스플레이 세션(X11/Wayland)이 없어 OS 클립보드가 없다.** `--clipboard`는 명확한 오류로 끝내고
  파이프·파일 방식을 안내한다. 나머지 명령은 클립보드 초기화 없이 동작해야 한다.
- Linux 데스크톱에서는 프로세스가 끝나면 클립보드 내용이 사라질 수 있으므로 `SetExtLinux::wait()`로 내용을 유지한다.

### 크로스 플랫폼

- 내려받을 때 파일명을 현재 OS에 맞게 정리한다. Windows는 금지 문자(`<>:"/\|?*`)와 제어 문자,
  예약 이름(`CON`, `NUL`, `COM1` 등), 끝의 점·공백을 처리한다. 모든 OS에서 공백은 `_`로 바꿔 셸에서 따옴표 없이 쓸 수 있게 한다
  (`Tab 1 widget.png` → `Tab_1_widget.png`). 허브에 저장된 이름은 바꾸지 않는다.
- 파일명은 업로드 시 **NFC로 정규화**해 저장하고, `pull --file` 검색어도 NFC로 정규화해 비교한다.
- Windows는 다른 프로세스가 열고 있는 파일을 덮어쓰거나 이동하지 못할 수 있다. 자체 핸들은 먼저 닫고 실패를 오류로 알린다.
- Windows PowerShell 5.1의 파이프는 바이너리를 보존하지 않고 한글도 깨질 수 있다. Windows 안내는
  `--clipboard`와 파일 인자를 우선한다. PowerShell 7.4 이상은 네이티브 명령 간 파이프의 바이트를 보존한다.
- 텍스트의 줄바꿈(CRLF/LF)은 변환하지 않는다.
- 경로는 문자열 결합 대신 `Path`/`PathBuf`로 다루고, OS별 코드는 `#[cfg]`로 모듈 하나에 모은다.

### 서버 상주 (systemd)

- 유닛과 실행 스크립트, 환경 파일은 `deploy/`에 둔다. 환경 파일은 `vectio.env`(gitignore)와 `vectio.env.example`로 관리하고
  `/etc/` 아래에 설정 파일을 만들지 않는다.
- 유닛은 템플릿 `deploy/vectio.service.in`에서 `deploy/install.sh`가 사용자·경로를 채워 `deploy/vectio.service`(gitignore)로 만들고
  `sudo systemctl enable --now <저장소 절대 경로>/Vectio/deploy/vectio.service`로 등록한다(`--render`는 파일만 생성).
  `/etc/systemd/system`에는 systemd가 만드는 심볼릭 링크만 생긴다. `install.sh`는 root 실행과 공백·특수문자가 든 경로를 거부한다.
- `tailscale serve` 설정은 `tailscaled`가 보관하므로 유닛에 넣지 않고 설치 절차에서 한 번 실행한다.
- `ExecStart`는 셸 치환(`$(...)`)을 하지 않으므로 `deploy/serve.sh`에서 Tailscale IP를 구해 실행한다.
  `tailscale ip -4`가 실패하면 스크립트도 실패해야 한다.
- `After=network-online.target tailscaled.service`와 `Wants=network-online.target tailscaled.service`를 지정한다.
  부팅 직후에는 Tailscale IP가 아직 없을 수 있으므로 `Restart=on-failure`, `RestartSec=5`로 재시도한다.
- root가 아닌 전용 또는 일반 사용자로 실행한다. `serve`는 `SIGTERM`에 정상 종료하고 로그는 표준 출력으로 남긴다(journald 수집).
- 유닛은 `ProtectSystem=strict` 등으로 격리하고 데이터 디렉터리만 `ReadWritePaths=`로 연다. `install.sh`가 `vectio.env`의
  `VECTIO_DATA_DIR`로 이 값을 채우고 디렉터리를 미리 만든다. `RestrictAddressFamilies`에서 `AF_UNIX`를 빼지 않는다
  (`tailscale ip -4`가 tailscaled 소켓을 쓴다).

### Rust 코드 스타일

- `rustfmt` 기본 설정과 `clippy` 경고 0건을 유지한다. `#[allow(...)]`는 이유를 주석으로 남길 때만 쓴다.
- 런타임 경로에서 `unwrap()`/`expect()`/`panic!`을 쓰지 않고 `Result`로 전파한다(테스트는 예외).
- 비동기 태스크 안에서 블로킹 I/O(`std::fs` 등)를 호출하지 않는다.
- 핸들러는 얇게 두고 저장·만료 로직은 별도 모듈로 분리해 HTTP 없이 테스트할 수 있게 한다.
- 주석은 한국어로 쓴다.

## 보안 규칙

Tailscale이 네트워크 경계와 전송 암호화를 담당하지만, 그것만으로 입력을 신뢰하지는 않는다.

- **`0.0.0.0`/`::`에 바인딩하지 않는다.** `--bind`로 받은 Tailscale 인터페이스 주소에만 연다
  (`tailscale serve` 프록시와 개발·테스트용 `127.0.0.1`은 허용).
- **접속 상대 IP도 검사한다.** 루프백과 Tailscale 대역만 허용한다. Linux에서는 Tailscale 주소에만 바인딩해도
  다른 인터페이스로 들어온 패킷을 받을 수 있다.
- 허브 서버의 다른 로컬 계정도 HTTP로 모든 항목에 접근할 수 있다. 개인 서버를 전제로 한다.
- `Origin`은 스킴까지 비교한다. 허용된 호스트의 HTTP 주소와 HTTPS(`tailscale serve`) 주소만 허용한다.
- **프록시가 붙이는 헤더(`Tailscale-User-*`, `X-Forwarded-*`)를 인증에 쓰지 않는다.** HTTP 직접 접속이나 서버의 로컬 프로세스가
  같은 헤더를 위조할 수 있다.
- **Tailscale Funnel로 공개하지 않는다.** tailnet 밖으로 노출하는 구성은 이 프로젝트 범위 밖이다.
- **클라이언트가 보낸 파일명을 저장 경로로 쓰지 않는다.** 서버가 만든 ID로 저장하고 원래 이름은 메타데이터로만 보관한다
  (경로 탈출 방지). CLI `pull`도 서버가 준 이름에서 디렉터리 성분을 제거하고, 기존 파일을 말없이 덮어쓰지 않는다.
- **업로드 파일을 UI와 같은 출처에서 렌더링하지 않는다.** `Content-Disposition: attachment`와
  `X-Content-Type-Options: nosniff`로 내려준다(업로드된 HTML/SVG를 통한 XSS 방지).
  예외로 시그니처를 확인한 PNG/JPEG/GIF/WebP만 서버가 정한 `Content-Type`으로 인라인 미리보기를 허용한다. SVG는 제외한다.
- 웹 UI는 파일명·클립보드 텍스트를 `textContent`로 출력한다. `innerHTML`에 넣지 않는다.
- tailnet 안의 브라우저를 경유하는 공격(CSRF, DNS 리바인딩)에 대비해 `Host`와 상태 변경 요청의 `Origin`을 검증하고,
  CORS를 전체 허용하지 않는다. `Host`는 바인딩한 주소와 `--allow-host` 목록만 허용한다.
  `Origin` 없는 상태 변경 요청은 `Sec-Fetch-Site`가 있으면 `same-origin`·`none`만 허용한다.
- 오래 유지되는 연결(SSE)은 동시 구독 수 상한(`MAX_SUBSCRIBERS`)을 둔다.
- 최대 파일 크기와 총 저장 용량 상한을 둔다.
- **클립보드에는 비밀번호·토큰이 들어올 수 있다.** 클립보드·파일 내용을 로그에 남기지 않는다.
- 비밀값은 저장소 안의 gitignore된 `.env`로 관리하고 `.env.example`을 함께 둔다.

## 로컬 검증

CI/CD가 없으므로 머지 전 `Vectio/`에서 아래를 모두 통과시킨다.

```bash
cargo fmt --check
```

```bash
cargo clippy --workspace --all-targets -- -D warnings
```

```bash
cargo test --workspace
```

```bash
cargo build --release
```

- `--workspace`는 데스크톱 앱까지 빌드하므로 Linux에서는 WebKitGTK 등 Tauri 시스템 라이브러리가 필요하다. 서버 전용 확인(Docker 등)은
  `--workspace` 없이 실행한다(`default-members`만 다룬다).
- 데스크톱 앱의 트레이·단축키·알림·이미지 복사는 자동 테스트가 없다. 바꿨다면 macOS·Windows에서 직접 눌러 확인한다.
- 라우터 테스트는 실제 서버를 띄워(포트 0) `reqwest`로 호출하고, 저장 디렉터리는 테스트마다 임시 디렉터리로 격리한다.
- 반드시 테스트할 것: 경로 탈출 파일명, 크기 상한 초과, 업로드 중단 시 임시 파일 정리, 만료 삭제, `stdin` 입력,
  이미지 시그니처 판별, 허용되지 않은 `Host`·`Origin` 거부, NFD 한글 파일명, Windows 예약 파일명,
  `push` 인자의 파일/텍스트 판별, `pull` 출력의 원본 일치(바이트 단위).
- 테스트가 Tailscale 설치나 로그인 상태에 의존하지 않게 한다.
- `vectio-cli/tests/deploy.rs`는 `install.sh`가 root 실행을 거부하므로 root가 아닌 사용자로 실행해야 통과한다(Docker에서도 마찬가지).
- OS 클립보드는 트레이트로 분리해 디스플레이 없는 환경에서도 테스트가 통과하게 한다.
- 한 OS에서의 통과로 다른 OS를 검증했다고 보지 않는다. 릴리스 전 macOS, Windows, 우분투에서 각각 네이티브로
  빌드·테스트하고 `--clipboard`는 macOS와 Windows에서 실제로 확인한다.
- 런타임 표면(서버·CLI·웹 UI)이 있는 변경은 실제 구동까지 확인한다. 스트리밍 경로를 바꿨다면
  최대 크기(기본 1GB) 파일을 전송하며 프로세스 메모리가 파일 크기에 비례해 늘지 않는지 확인한다.

## 설계 문서

미결정 사항에 대한 결정은 [설계 문서](docs/superpowers/specs/2026-12-01-vectio-design.md)(승인됨)에 정리했다.
이 문서와 설계 문서가 다르면 설계 문서를 따른다.

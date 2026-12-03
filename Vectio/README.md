# Vectio

> A fast, self-hosted file and clipboard sharing hub over Tailscale, built in Rust with both Web UI and CLI.

Tailscale 내부망에서 웹 브라우저와 CLI로 파일과 클립보드를 초고속 공유하는 Rust 기반 셀프호스팅 허브입니다.
같은 tailnet에 속한 서버와 PC 사이에서 외부 클라우드를 거치지 않고 파일과 클립보드를 주고받는 것이 목적입니다.

> **현재 상태: 구현 완료, 로컬 검증 통과.** macOS와 Docker `rust:1.89`(Linux)에서 검증했습니다.
> 실제 환경이 필요한 항목은 [검증 현황](#검증-현황)에 미확인으로 남겨 두었습니다.

## 기능

- **파일 공유** — 파일을 메모리에 모두 올리지 않고 디스크와 네트워크 사이에서 바로 스트리밍합니다.
- **클립보드 공유** — 텍스트와 이미지를 올리고 다른 기기에서 CLI나 웹 UI로 받습니다.
- **웹 UI** — 설치 없이 브라우저로 업로드·다운로드하고, 새 항목은 SSE로 실시간 반영됩니다.
- **CLI (선택)** — 터미널에서 올리고 받으며, 파이프(`stdin`) 입력을 지원합니다.
- **데스크톱 앱 (선택)** — 명령 하나로 앱·CLI·우클릭 공유가 함께 설치되고, 허브 주소도 앱에서 한 번만 입력합니다. macOS·Windows에서 트레이에 상주하며 `Alt+V`(`Option+V`)로 창을 열고, 다른 기기에서 올린 항목을 알림으로 받고, HTTP 접속에서도 이미지를 버튼 하나로 복사합니다.
- **우클릭 공유 (선택)** — 탐색기 보내기·Finder 빠른 동작의 **Vectio로 공유**로 화면 없이 올리고 OS 알림으로 결과를 받습니다.
- **통합 타임라인** — 텍스트, 이미지, 파일을 모아 보여주며 CLI와 웹에서 올린 항목을 한 화면에 표시합니다.
- **설치는 서버 한 대만** — 우분투 서버에서 systemd로 상주하고, 다른 기기는 브라우저로 접속합니다. Mac·Windows 앱(CLI·우클릭 포함)과 우분투 CLI는 선택입니다.
- **자동 만료** — 보관 기간이 지난 파일을 백그라운드에서 삭제합니다.
- **단일 실행 파일** — 웹 UI까지 바이너리 하나에 포함되어 별도 정적 파일이 필요 없습니다.

## 동작 구조

```
[브라우저] ──HTTP / SSE──┐
                         ├── Tailscale 내부망 ──▶ [vectio serve] ──▶ 서버 디스크
[CLI push/pull/list] ────┘                             └─ 만료 파일 자동 삭제
```

바이너리 `vectio` 하나가 서버와 CLI 클라이언트를 겸합니다.

## 설치

**Vectio는 우분투 서버 한 대에만 설치합니다.** 다른 기기(Windows PC, Mac, Android 폰)는 같은 tailnet에
Tailscale만 켜고 브라우저로 접속합니다. Mac·Windows에서 앱·CLI·우클릭 공유까지 쓰려면 `deploy/build-desktop` 스크립트 한 번으로 설치합니다.

설치·접속·서버 설정·HTTPS·문제 해결은 [설치 가이드(`SETUP.md`)](SETUP.md)에 단계별로 있습니다.

| 하고 싶은 일 | 설치 가이드 |
|---|---|
| 우분투 서버에 설치하고 systemd로 상주 | [1. 우분투 서버 설치](SETUP.md#1-우분투-서버-설치) |
| PC·폰 브라우저로 접속 | [2. 다른 기기에서 브라우저로 접속](SETUP.md#2-다른-기기에서-브라우저로-접속) |
| Mac·Windows에서 앱·`vectio` 명령·우클릭 공유 쓰기(한 번에 설치) | [3. Mac·Windows 앱 설치 (선택)](SETUP.md#3-macwindows-앱-설치-선택) |
| 서버 등에서 `vectio` 명령만 쓰기 | [4. CLI만 설치 (선택)](SETUP.md#4-cli만-설치-선택) |
| 포트·보관 시간·허용 이름 바꾸기, 갱신·삭제 | [서버 설정 (선택)](SETUP.md#서버-설정-선택) |
| 웹 UI에서 이미지 원클릭 복사 | [HTTPS 추가 (선택)](SETUP.md#https-추가-선택) |
| 접속이 안 될 때 | [문제 해결](SETUP.md#문제-해결) |

## 사용법

### 웹 UI 사용

- **텍스트 올리기**: 입력창에 붙여넣고 전송합니다.
- **이미지 올리기**: 캡처한 이미지를 페이지에 붙여넣습니다(PC에서 `Ctrl+V`).
- **파일 올리기**: PC는 화면 아무 곳에나 끌어다 놓고, 폰은 **파일 선택** 버튼으로 고릅니다.
- **받기**: 다른 기기에서 올린 항목은 새로고침 없이 바로 타임라인에 나타납니다. 텍스트는 복사 버튼, 파일·이미지는 항목을 눌러 내려받습니다.
- **이미지 복사**는 HTTP 주소에서 안 됩니다. 이미지를 내려받거나 우클릭(길게 누르기) → **이미지 복사**를 쓰고, 버튼 한 번으로 복사하려면 [HTTPS 추가](SETUP.md#https-추가-선택)를 구성합니다.

### 데스크톱 앱 (macOS·Windows)

설치는 [3. Mac·Windows 앱 설치 (선택)](SETUP.md#3-macwindows-앱-설치-선택)를 보세요. 명령 하나로 앱과 함께 CLI(`vectio`)와
우클릭 공유(Windows 보내기, macOS 빠른 동작)가 설치됩니다. 처음 실행하면 허브 주소(`VECTIO_URL`과 같은 값)를 묻고,
그다음부터는 허브의 웹 UI가 앱 창에 열립니다. 이 주소는 CLI와 우클릭 공유도 씁니다. 웹 UI 사용법은 위와 같고 아래가 더해집니다.

- **창 닫기(X)** 는 종료가 아니라 트레이(Windows 작업 표시줄 오른쪽 아래, macOS 메뉴 막대)로 숨기기입니다.
- **트레이 메뉴**: **열기**, **클립보드 즉시 전송**(OS 클립보드의 이미지를 우선, 없으면 텍스트), **허브 주소 변경**, **종료**.
- **`Alt+V`**(macOS `Option+V`)로 어디서든 창을 열고 닫습니다. 다른 앱이 이 단축키를 쓰고 있으면 알림으로 알려 줍니다.
- **새 항목 알림**: 창을 보고 있지 않을 때 다른 기기에서 올라온 항목을 OS 알림으로 띄웁니다. 알림에는 종류·이름·크기만
  나오고 텍스트 내용은 나오지 않습니다. 앱에서 올린 항목은 알리지 않습니다.
- **이미지 복사** 버튼이 HTTP 주소에서도 나타나며, 누르면 OS 클립보드에 바로 들어갑니다(PNG가 아닌 이미지는 PNG로 바꿔 넣습니다).
- 허브가 꺼져 있거나 주소가 바뀌어 빈 화면이 뜨면 트레이 메뉴의 **허브 주소 변경**으로 다시 입력합니다.
- **`vectio-app.exe --share <파일>`** 로 실행하면 창 없이 올리고 OS 알림만 띄운 뒤 끝납니다. 허브 주소는 앱 설정을 우선하고, 설정 파일이 없을 때만 `VECTIO_URL`을 씁니다. 경로만 넘기면 올리지 않습니다. 우클릭 **Vectio로 공유**가 이 방식으로 앱을 실행합니다.

### CLI 명령

CLI는 선택 기능입니다. Mac·Windows는 [앱 설치](SETUP.md#3-macwindows-앱-설치-선택)에 함께 들어 있고, 서버 등 앱 없는 기기는
[4. CLI만 설치 (선택)](SETUP.md#4-cli만-설치-선택)를 보세요. 허브 주소는 `VECTIO_URL`을 우선하고, 없으면 데스크톱 앱에 저장한 주소를 씁니다.
예시는 bash 기준입니다.

| 하고 싶은 일 | 명령 |
|---|---|
| 로그를 파이프로 보내기 | `cat error.log \| vectio push` |
| 텍스트 보내기 | `vectio push "hello"` |
| 파일 보내기 | `vectio push ./build.tar.gz` |
| 이미지를 파이프로 보내기 | `cat shot.png \| vectio push` |
| OS 클립보드 보내기 | `vectio push --clipboard` |
| 화면 없이 파일 올리고 알림만 받기 | `vectio share ./a.zip` 또는 `vectio ./a.zip` |
| 최신 텍스트 출력 | `vectio pull` |
| 최신 텍스트를 macOS 클립보드로 | `vectio pull \| pbcopy` |
| 최신 항목을 OS 클립보드로 | `vectio pull --clipboard` |
| 목록 보기 | `vectio list` |
| 파일 받기 | `vectio pull --file build.tar.gz` |
| 저장 위치 지정·덮어쓰기 | `vectio pull --file build.tar.gz --output ~/Downloads --force` |

- `push` 인자는 존재하는 파일이면 파일로, 아니면 텍스트로 보냅니다. 무엇으로 보냈는지 `stderr`에 표시됩니다.
  강제로 지정하려면 `--file <경로>` 또는 `--text <값>`을 씁니다.
- `pull --file`은 공백 든 이름(`Tab 1 widget.png`)을 따옴표 없이 적어도 받습니다. 공백이 두 칸 이상 이어진 이름만 따옴표로 감쌉니다.
  저장할 때는 공백을 `_`로 바꿔 바로 쓸 수 있게 합니다(`Tab_1_widget.png`).
- `share`(경로만 넘겨도 같음)는 출력 없이 올리고 OS 알림으로 결과를 알립니다. 앱을 설치하면 우클릭 메뉴가 함께 등록되고, 앱 없이 연결하려면 [SETUP.md](SETUP.md#앱-없이-우클릭-공유-연결)를 보세요.
- `--clipboard`는 macOS·Windows에서 지원하고, 디스플레이가 없는 우분투 서버에서는 지원하지 않습니다.

> API 키나 비밀번호를 명령 인자로 넘기면 셸 기록과 프로세스 목록에 남습니다.
> 민감한 값은 `pbpaste | vectio push`처럼 파이프로 보내세요. 올린 값은 만료 전까지 허브에 접근 가능한 tailnet 기기에서 볼 수 있습니다.

## 기술 스택

| 구성 요소 | 역할 |
|---|---|
| [`clap`](https://docs.rs/clap) | 서브커맨드와 파이프 입력 처리 |
| [`axum`](https://docs.rs/axum) | 웹 UI 서빙, 대용량 파일 수신, SSE 실시간 푸시 |
| [`tokio`](https://docs.rs/tokio) | 비동기 I/O, 만료 파일 정리 |
| [`tokio-util`](https://docs.rs/tokio-util) | 파일 스트림을 네트워크 바디로 직결 |
| [`reqwest`](https://docs.rs/reqwest) | CLI의 스트리밍 파일 전송 |
| [`rust-embed`](https://docs.rs/rust-embed) | 웹 UI를 바이너리에 포함 |
| [`arboard`](https://docs.rs/arboard), [`image`](https://docs.rs/image) | OS 클립보드 텍스트·이미지 처리 |
| [`futures-util`](https://docs.rs/futures-util) | 스트림 변환 |
| [`unicode-normalization`](https://docs.rs/unicode-normalization) | OS 간 한글 파일명 일치 |
| [`serde`](https://docs.rs/serde), [`serde_json`](https://docs.rs/serde_json) | 메타데이터와 API 직렬화 |
| [`uuid`](https://docs.rs/uuid) | 항목 ID |
| [`tempfile`](https://docs.rs/tempfile) | 다운로드 임시 파일 |
| [Tauri v2](https://v2.tauri.app/) (`tauri-plugin-notification`, `tauri-plugin-global-shortcut`) | 데스크톱 앱 창·트레이·알림·글로벌 단축키, CLI 동봉(sidecar), Windows 설치 파일(NSIS) |
| [Tailscale](https://tailscale.com/) | 기기 간 암호화 네트워크 |

## 보안

- tailnet 내부 전용입니다. 공인 인터넷이나 Tailscale Funnel로 공개하지 않습니다.
- 서버는 모든 인터페이스(`0.0.0.0`)가 아니라 Tailscale 주소에만 바인딩합니다.
  HTTPS를 구성할 때만 루프백(`127.0.0.1`)을 추가합니다.
- 접속한 기기의 주소도 검사해 tailnet과 루프백이 아니면 거부합니다.
- 브라우저가 다른 사이트에서 보낸 업로드·삭제는 `Origin`·`Sec-Fetch-Site` 헤더로 거부합니다.
- 실시간 알림(SSE) 동시 연결은 64개까지 받습니다. 넘으면 `TOO_MANY_SUBSCRIBERS`(503)로 거부합니다.
- systemd 서비스는 데이터 디렉터리 밖의 파일시스템을 읽기 전용으로 두는 등 격리 설정으로 실행합니다(`deploy/vectio.service.in`).
  `VECTIO_DATA_DIR`를 바꾸면 `deploy/install.sh`를 다시 실행하세요.
- 앱 자체 인증은 없습니다. 허브에 접속할 수 있는 tailnet 기기와 **허브 서버의 다른 로컬 계정**은 모든 항목을 읽고 지울 수 있습니다.
- HTTP로 접속하면 브라우저의 Clipboard API를 쓸 수 없어 텍스트를 호환 방식으로 복사합니다.
  브라우저에 따라 수동 복사가 필요할 수 있습니다.

## 검증 현황

2026-12-03 기준.

### 확인함

- macOS(arm64): `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo build --release` 모두 통과
  (2026-12-03 Cargo 워크스페이스 구조·데스크톱 앱 추가 후 재확인).
- 1GiB 파일 업로드·다운로드(릴리스 바이너리, 루프백): SHA-256 일치. 0.5초 간격 RSS 최댓값은 서버 약 15MB, CLI 약 14MB이고
  100MB 전송(서버 약 9MB)과 차이가 64MB 미만이라 파일 크기에 비례해 메모리를 쓰지 않습니다.
- Docker `rust:1.89`(Linux, 최소 Rust 버전): `cargo test`와 `cargo build --release` 통과.
  디스플레이가 없는 컨테이너에서 `push --clipboard`는 `OS 클립보드를 열 수 없습니다` 안내와 함께 종료 코드 1로 끝납니다.
  - `vectio-cli/tests/deploy.rs`는 `install.sh`가 root 실행을 거부하므로 컨테이너에서 root가 아닌 사용자로 실행해야 통과합니다.
- 통합 설치(2026-12-03, macOS arm64): `cargo tauri build --config tauri.bundle.conf.json`으로 만든 `Vectio.app`에 CLI(`Contents/MacOS/vectio`)가
  들어가고, 가짜 `HOME`에서 번들 CLI가 `VECTIO_URL` 없이 앱 설정의 허브 주소로 `push`·`list`, 앱 `--share` 업로드, 앱 실행 시
  `~/.local/bin/vectio` 링크·`~/.zprofile` PATH·빠른 동작 생성까지 확인했습니다.
- Windows 데스크톱 앱 설치 파일로 설치·실행(2026-12-03, 사용자 확인. 통합 설치 이전 버전).

### 미확인 (실제 환경 필요)

아래는 확인하지 못했습니다. 사용 중 문제가 생기면 이 목록을 먼저 의심하세요.

- Windows 클립보드(`--clipboard`), `deploy/windows-sendto.ps1`·토스트 알림, macOS 빠른 동작·알림 표시
- 통합 설치의 Windows 쪽 전체: `deploy/build-desktop.ps1`, NSIS 훅(`vectio-app/windows/hooks.nsh`)과 `integrate.ps1`의 PATH·보내기 등록과 제거.
  macOS `deploy/build-desktop.sh`의 `/Applications` 교체와 Finder 메뉴 노출은 직접 실행하지 않았습니다
- 데스크톱 앱(`vectio-app`): macOS에서는 `cargo tauri build`로 만든 앱의 첫 실행 주소 입력, 허브 페이지 표시,
  실시간 연결(SSE)까지 확인했고 트레이 메뉴, `Option+V` 토글, 새 항목 알림, 이미지 복사 버튼은 실제로 눌러 보지 않았습니다.
  이미지 복사 버튼은 허브 서버를 이 버전으로 갱신해야 나타납니다(앱 창은 서버가 서빙하는 웹 UI를 씁니다)
- 우분투 서버 systemd 서비스의 재부팅 후 자동 시작
- 실서버에서 격리 설정(`ProtectSystem=strict` 등)을 적용한 유닛의 기동. Docker `ubuntu:24.04` + systemd에서 가짜 `tailscale`(유닉스 소켓)과
  가짜 바이너리로 데이터 디렉터리 쓰기, 홈·`/etc` 읽기 전용, 소켓 접속만 확인했습니다
- LAN 등 tailnet 밖에서 Tailscale IP로 보낸 패킷의 거부
- `tailscale serve` 경유 시 `Host`·`Origin` 값, SSE 즉시 전달, 1GB 업로드
- Safari, Firefox에서의 웹 UI 동작

## 개발

개발 규칙과 로컬 검증 명령은 [`CLAUDE.md`](CLAUDE.md), 세부 설계는
[설계 문서](docs/superpowers/specs/2026-12-01-vectio-design.md)를 참고하세요.

## 라이선스

[MIT](../LICENSE)

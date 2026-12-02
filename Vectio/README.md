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
- **CLI** — 터미널에서 올리고 받으며, 파이프(`stdin`) 입력을 지원합니다.
- **통합 타임라인** — 텍스트, 이미지, 파일을 모아 보여주며 CLI와 웹에서 올린 항목을 한 화면에 표시합니다.
- **크로스 플랫폼** — 우분투 서버에서 systemd로 상주하고 macOS, Windows, 우분투 서버에서 사용합니다.
- **자동 만료** — 보관 기간이 지난 파일을 백그라운드에서 삭제합니다.
- **단일 실행 파일** — 웹 UI까지 바이너리 하나에 포함되어 별도 정적 파일이 필요 없습니다.

## 동작 구조

```
[브라우저] ──HTTP / SSE──┐
                         ├── Tailscale 내부망 ──▶ [vectio serve] ──▶ 서버 디스크
[CLI push/pull/list] ────┘                             └─ 만료 파일 자동 삭제
```

바이너리 `vectio` 하나가 서버와 CLI 클라이언트를 겸합니다.

## 사용법

### 1. 서버 실행

메인 서버에서 한 번 실행합니다. Tailscale IP에만 바인딩하므로 내부망 전용으로 동작하고,
항목은 24시간 후 자동 만료됩니다.

```bash
vectio serve --bind "$(tailscale ip -4):8080" --ttl 24h --allow-host ubuntu-server
```

`ubuntu-server`는 접속에 사용할 서버의 MagicDNS 이름입니다. 실제 환경의 이름으로 바꿔 실행합니다.

#### 상시 운영 (systemd)

우분투 서버에서 systemd 서비스로 상시 실행합니다. 저장소를 받은 사용자(root 아님)로 `Vectio/` 디렉터리에서 실행합니다.
저장소 경로에 공백이나 `%`가 있으면 설치되지 않습니다.

```bash
cargo build --release
deploy/install.sh
```

`install.sh`는 현재 사용자와 저장소 절대 경로로 `deploy/vectio.service`를 만들고
`sudo systemctl enable --now`로 등록합니다. 등록 뒤 상태는 다음으로 확인합니다.

```bash
systemctl status vectio
journalctl -u vectio -f
```

설정 파일은 선택입니다. 없으면 포트 8080, 보관 24시간, 허용 이름 `hostname` 출력, 저장 위치 `Vectio/data/`로 동작합니다.
바꾸려면 예시를 복사해 고친 뒤 재시작합니다.

```bash
cp deploy/vectio.env.example deploy/vectio.env
sudo systemctl restart vectio
```

수동 실행(`deploy/serve.sh`)도 같은 설정 파일을 읽어 systemd와 똑같이 동작합니다.

갱신:

```bash
git pull
cargo build --release
sudo systemctl restart vectio
```

삭제:

```bash
sudo systemctl disable --now vectio
```

#### HTTPS 추가 (선택)

웹 UI에서 이미지를 클립보드로 복사하려면 HTTPS가 필요합니다. 텍스트·파일 공유는 HTTP만으로 사용할 수 있습니다.

> **주의:** HTTPS 인증서를 발급하면 서버 이름과 tailnet DNS 이름이 공개 Certificate Transparency 로그에 영구히 남습니다.
> 기기 이름에 민감한 정보가 있다면 먼저 이름을 바꾸세요.

1. Tailscale 관리 콘솔의 DNS 페이지에서 MagicDNS와 HTTPS Certificates를 켭니다.
2. 루프백 주소와 전체 MagicDNS 이름을 추가해 서버를 실행합니다. `<tailnet>`은 관리 콘솔 DNS 페이지에 표시된 tailnet 이름에서 `.ts.net` 앞부분입니다.

   systemd로 운영한다면 `deploy/vectio.env`에 다음을 적고 재시작합니다.

   ```
   VECTIO_LOOPBACK=1
   VECTIO_ALLOW_HOSTS="ubuntu-server ubuntu-server.<tailnet>.ts.net"
   ```

   ```bash
   sudo systemctl restart vectio
   ```

   수동으로 실행한다면 다음 명령을 씁니다.

   ```
   vectio serve --bind "$(tailscale ip -4):8080" --bind 127.0.0.1:8080 --ttl 24h --allow-host ubuntu-server --allow-host ubuntu-server.<tailnet>.ts.net
   ```

3. Tailscale이 HTTPS로 중계하게 합니다. 재부팅 후에도 유지됩니다.

   ```bash
   sudo tailscale serve --bg 8080
   ```

이후 `https://ubuntu-server.<tailnet>.ts.net`으로 접속합니다. 짧은 이름은 HTTPS에서 쓸 수 없습니다.
기존 HTTP 주소도 계속 사용할 수 있습니다. HTTPS를 끄려면 다음을 실행합니다.

```bash
sudo tailscale serve --https=443 8080 off
```

### 2. CLI

서버 주소를 환경변수에 등록합니다. IP 대신 Tailscale MagicDNS 이름을 쓰면 IP가 바뀌어도 그대로 쓸 수 있습니다.

macOS·우분투에서는 셸 설정 파일(`~/.zshrc`, `~/.bashrc` 등)에 넣습니다.

```bash
export VECTIO_URL="http://ubuntu-server:8080"
```

Windows PowerShell에서는 아래 명령을 실행한 뒤 새 창을 엽니다.

```powershell
[Environment]::SetEnvironmentVariable("VECTIO_URL", "http://ubuntu-server:8080", "User")
```

파이프로 텍스트나 로그를 전송합니다.

```bash
cat error.log | vectio push
```

텍스트를 직접 전송합니다.

```bash
vectio push "hello from server"
```

파일을 업로드합니다. 인자가 존재하는 파일이면 파일로, 아니면 텍스트로 전송합니다.

```bash
vectio push ./build.tar.gz
```

가장 최근에 올라온 텍스트를 출력합니다.

```bash
vectio pull
```

macOS에서는 바로 클립보드에 넣을 수 있습니다.

```bash
vectio pull | pbcopy
```

OS 클립보드의 텍스트나 이미지를 그대로 전송하고, 다른 기기의 클립보드로 받습니다.

```bash
vectio push --clipboard
```

```bash
vectio pull --clipboard
```

이미지를 파이프로 전송합니다.

```bash
cat shot.png | vectio push
```

목록을 확인하고 특정 파일을 내려받습니다.

```bash
vectio list
```

```bash
vectio pull --file build.tar.gz
```

| 환경 | `--clipboard` | 비고 |
|---|---|---|
| macOS | 지원 | `pbcopy`/`pbpaste` 파이프도 사용 가능(텍스트) |
| Windows | 지원 | PowerShell 5.1 파이프는 바이너리·한글이 깨질 수 있어 `--clipboard`나 파일 인자를 권장 |
| 우분투 서버 | 미지원 | 디스플레이 세션이 없으면 OS 클립보드가 없음. 파이프나 파일 인자 사용 |

> API 키나 비밀번호를 명령 인자로 넘기면 셸 기록과 프로세스 목록에 남습니다.
> 민감한 값은 `pbpaste | vectio push`처럼 파이프로 보내세요. 올린 값은 만료 전까지 허브에 접근 가능한 tailnet 기기에서 볼 수 있습니다.

### 3. 웹 브라우저 (모바일·GUI)

브라우저에서 `http://ubuntu-server:8080`에 접속합니다.

- **텍스트**: 입력창에 붙여넣고 전송하면 CLI로 올린 로그와 함께 타임라인에 표시되고, 원클릭으로 복사할 수 있습니다.
- **이미지**: 캡처 이미지를 붙여넣으면 업로드되고 타임라인에 미리보기가 표시됩니다. HTTPS로 접속하면 원클릭으로 복사하고, HTTP에서는 복사 버튼 대신
  다운로드나 브라우저의 "이미지 복사" 메뉴를 사용합니다.
- **파일**: 화면 어디든 드래그 앤 드롭하면 즉시 업로드됩니다. 모바일에서도 터치 한 번으로 내려받습니다.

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
| [Tailscale](https://tailscale.com/) | 기기 간 암호화 네트워크 |

## 준비물

- Rust 1.89 이상과 Cargo(현재 의존성 조합이 요구하는 최소 버전), C 컴파일러
- 서버와 각 PC에 Tailscale 설치 및 같은 tailnet 로그인, MagicDNS 활성화

## 보안

- tailnet 내부 전용입니다. 공인 인터넷이나 Tailscale Funnel로 공개하지 않습니다.
- 서버는 모든 인터페이스(`0.0.0.0`)가 아니라 Tailscale 주소에만 바인딩합니다.
  HTTPS를 구성할 때만 루프백(`127.0.0.1`)을 추가합니다.
- 접속한 기기의 주소도 검사해 tailnet과 루프백이 아니면 거부합니다.
- 앱 자체 인증은 없습니다. 허브에 접속할 수 있는 tailnet 기기와 **허브 서버의 다른 로컬 계정**은 모든 항목을 읽고 지울 수 있습니다.
- HTTP로 접속하면 브라우저의 Clipboard API를 쓸 수 없어 텍스트를 호환 방식으로 복사합니다.
  브라우저에 따라 수동 복사가 필요할 수 있습니다.

## 검증 현황

2026-12-02 기준.

### 확인함

- macOS(arm64): `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `cargo build --release` 모두 통과.
- 1GiB 파일 업로드·다운로드(릴리스 바이너리, 루프백): SHA-256 일치. 0.5초 간격 RSS 최댓값은 서버 약 15MB, CLI 약 14MB이고
  100MB 전송(서버 약 9MB)과 차이가 64MB 미만이라 파일 크기에 비례해 메모리를 쓰지 않습니다.
- Docker `rust:1.89`(Linux, 최소 Rust 버전): `cargo test`와 `cargo build --release` 통과.
  디스플레이가 없는 컨테이너에서 `push --clipboard`는 `OS 클립보드를 열 수 없습니다` 안내와 함께 종료 코드 1로 끝납니다.
  - `tests/deploy.rs`는 `install.sh`가 root 실행을 거부하므로 컨테이너에서 root가 아닌 사용자로 실행해야 통과합니다.

### 미확인 (실제 환경 필요)

아래는 확인하지 못했습니다. 사용 중 문제가 생기면 이 목록을 먼저 의심하세요.

- Windows 빌드와 클립보드(`--clipboard`)
- 우분투 서버 systemd 서비스의 재부팅 후 자동 시작
- LAN 등 tailnet 밖에서 Tailscale IP로 보낸 패킷의 거부
- `tailscale serve` 경유 시 `Host`·`Origin` 값, SSE 즉시 전달, 1GB 업로드
- 모바일 브라우저, Safari, Firefox에서의 웹 UI 동작

## 개발

개발 규칙과 로컬 검증 명령은 [`CLAUDE.md`](CLAUDE.md), 세부 설계는
[설계 문서](docs/superpowers/specs/2026-12-01-vectio-design.md)를 참고하세요.

## 라이선스

[MIT](../LICENSE)

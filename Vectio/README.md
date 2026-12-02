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
- **통합 타임라인** — 텍스트, 이미지, 파일을 모아 보여주며 CLI와 웹에서 올린 항목을 한 화면에 표시합니다.
- **설치는 서버 한 대만** — 우분투 서버에서 systemd로 상주하고, 다른 기기는 브라우저로 접속합니다. CLI는 macOS, Windows, 우분투에서 선택적으로 씁니다.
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

**Vectio는 우분투 서버 한 대에만 설치합니다.** 나머지 기기(Windows PC, Mac, Android 폰)는 Tailscale만 켜고
**브라우저로 접속해서** 씁니다. 다른 기기에는 Vectio를 설치하지 않습니다.

1. 모든 기기를 같은 Tailscale 계정(tailnet)에 로그인시킵니다.
2. 우분투 서버에 Vectio를 설치하고 systemd로 상주시킵니다.
3. 다른 기기에서는 브라우저로 서버 주소에 접속합니다.

터미널 명령(`vectio push`/`pull`)은 선택 기능입니다. 필요할 때만 [CLI 사용 (선택)](#cli-사용-선택)을 보세요.

### 0. 사전 준비

1. [Tailscale 관리 콘솔](https://login.tailscale.com/admin/dns)의 DNS 페이지에서 **MagicDNS**를 켭니다.
2. 서버와 사용할 기기 모두에 Tailscale을 설치하고 **같은 계정으로 로그인**합니다(서버는 아래 1)단계, 다른 기기는 2절).

### 1. 우분투 서버 설치

터미널은 SSH로 접속한 일반 사용자 계정(root 아님)입니다.

**1) Tailscale 설치·로그인**

```bash
curl -fsSL https://tailscale.com/install.sh | sh
```

```bash
sudo tailscale up
```

출력되는 URL을 브라우저에서 열어 로그인합니다. 다음 명령이 `100.`으로 시작하는 주소를 출력하면 정상입니다.

```bash
tailscale ip -4
```

**2) 빌드 도구 설치**

```bash
sudo apt update && sudo apt install -y build-essential git curl
```

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
```

`-y`로 질문 없이 기본 설정으로 설치됩니다. 이어서 현재 셸에 반영하고 버전을 확인합니다(1.89 이상이어야 합니다).

```bash
. "$HOME/.cargo/env"
rustc --version
```

**3) 소스 받기·빌드** (수 분 걸립니다)

```bash
git clone https://github.com/aivance-kr/varius.git ~/varius
cd ~/varius/Vectio
cargo build --release
```

**4) 접속 허용 이름 설정 (필수)**

서버는 `Host` 헤더가 허용 목록에 없는 요청을 거부합니다. 기본값은 `hostname` 출력 하나뿐이라, **짧은 이름(예: `ubuntu-server`)과 전체 이름(예: `ubuntu-server.tail1234.ts.net`)을 둘 다 적어야 합니다.** 하나라도 빠지면 그 이름으로는 접속이 거부되고, 전체 이름은 HTTPS에도 필요합니다.

아래 명령은 Tailscale에 등록된 이 서버의 이름을 읽어 `deploy/vectio.env`에 그대로 씁니다. 고칠 값이 없으니 한 번에 붙여넣어 실행합니다(`~/varius/Vectio`에서).

```bash
full=$(tailscale status --json | python3 -c 'import json,sys; print(json.load(sys.stdin)["Self"]["DNSName"].rstrip("."))')
short=${full%%.*}
printf 'VECTIO_ALLOW_HOSTS="%s %s"\n' "$short" "$full" > deploy/vectio.env
cat deploy/vectio.env
```

마지막 `cat`이 `VECTIO_ALLOW_HOSTS="이름 이름.…ts.net"` 한 줄을 보여주면 정상입니다. 전체 이름이 `.ts.net`으로 끝나지 않으면 관리 콘솔에서 MagicDNS가 켜져 있는지 확인합니다.
다른 설정(포트·보관 시간 등)은 기본값이며, 바꾸려면 [서버 설정](#서버-설정-선택)을 보세요.

**5) systemd 서비스 등록**

`~/varius/Vectio` 디렉터리에서 실행합니다. `sudo` 비밀번호를 한 번 묻습니다.

```bash
deploy/install.sh
```

**6) 동작 확인**

```bash
systemctl status vectio
```

`active (running)`이 보이면 서버가 떠 있습니다. 로그는 `journalctl -u vectio -f`로 봅니다.
마지막으로 **다른 기기의 브라우저에 입력할 주소**를 출력해 적어 둡니다.

```bash
port=$( . ~/varius/Vectio/deploy/vectio.env 2>/dev/null; echo "${VECTIO_PORT:-18080}" )
ip=$(tailscale ip -4)
full=$(tailscale status --json | python3 -c 'import json,sys; print(json.load(sys.stdin)["Self"]["DNSName"].rstrip("."))')
if curl -fs -o /dev/null "http://$ip:$port/api/v1/items"; then
  echo "짧은 이름: http://${full%%.*}:$port"
  echo "전체 이름: http://$full:$port"
  echo "IP 주소:   http://$ip:$port"
else
  echo "Vectio가 $ip:$port 에서 응답하지 않습니다. 아래 [문제 해결]을 보세요."
fi
```

포트는 `deploy/vectio.env`의 `VECTIO_PORT`(없으면 기본값 18080)를 읽고, 그 주소에서 Vectio가 실제로 응답할 때만 주소를 출력합니다.
이름은 4)단계와 같은 방법으로 Tailscale에서 직접 읽으므로 `bash`·`zsh` 어디서 붙여넣어도 같은 결과가 나옵니다. 출력 예:

```text
짧은 이름: http://ubuntu-server:18080
전체 이름: http://ubuntu-server.tail1234.ts.net:18080
IP 주소:   http://100.101.102.103:18080
```

전체 이름이 `.ts.net`으로 끝나지 않거나 짧은 이름이 비어 있으면 MagicDNS가 꺼져 있는 것입니다.
두 이름은 4)단계에서 `deploy/vectio.env`에 쓴 값과 같아야 합니다. 다르면 4)단계 명령을 다시 실행하고 `sudo systemctl restart vectio`를 합니다.

이것으로 서버 준비가 끝났습니다. 아래 2절에서 쓰는 주소는 여기서 출력된 **짧은 이름 주소**입니다.

### 2. 다른 기기에서 브라우저로 사용

설치할 것은 **Tailscale 앱 하나**입니다.

**Windows PC·Mac**

1. <https://tailscale.com/download> 에서 Tailscale을 설치하고 같은 계정으로 로그인합니다.
2. 브라우저(Chrome, Edge 등)에서 1절 6)단계에서 출력한 짧은 이름 주소(예: `http://ubuntu-server:18080`)에 접속합니다.
3. 자주 쓰면 즐겨찾기에 추가합니다.

**Android 폰**

1. Play 스토어에서 **Tailscale**을 설치하고 같은 계정으로 로그인합니다. VPN 연결 허용 창이 뜨면 허용하고, 앱에서 Tailscale을 **켭니다**(연결됨 상태).
2. Chrome에서 같은 주소에 접속합니다.
3. 홈 화면에 두고 쓰려면 Chrome 메뉴(⋮) → **홈 화면에 추가**를 선택합니다.

이름 주소가 열리지 않으면 6)단계에서 출력한 **IP 주소**(`http://100.x.y.z:18080`)로 접속합니다.

**쓰는 법**

- **텍스트 올리기**: 입력창에 붙여넣고 전송합니다.
- **이미지 올리기**: 캡처한 이미지를 페이지에 붙여넣습니다(PC에서 `Ctrl+V`).
- **파일 올리기**: PC는 화면 아무 곳에나 끌어다 놓고, 폰은 **파일 선택** 버튼으로 고릅니다.
- **받기**: 다른 기기에서 올린 항목은 새로고침 없이 바로 타임라인에 나타납니다. 텍스트는 복사 버튼, 파일·이미지는 항목을 눌러 내려받습니다.
- **이미지 복사**는 HTTP 주소에서 안 됩니다. 이미지를 내려받거나 우클릭(길게 누르기) → **이미지 복사**를 쓰고, 버튼 한 번으로 복사하려면 [HTTPS 추가](#https-추가-선택)를 구성합니다.

### CLI 사용 (선택)

브라우저만 쓸 거면 이 절은 건너뜁니다. 터미널에서 파이프로 로그를 보내거나, 스크립트로 자동 전송하거나,
HTTP 주소에서 이미지를 OS 클립보드로 바로 받고 싶을 때만 씁니다.

**서버에서 쓰기**

서버에는 이미 빌드한 소스가 있으므로 `~/varius/Vectio`에서 PATH에 설치하고 주소를 등록합니다.

```bash
cargo install --path . --locked
```

```bash
RC=~/.bashrc; [ -n "$ZSH_VERSION" ] && RC=~/.zshrc
port=$( . ~/varius/Vectio/deploy/vectio.env 2>/dev/null; echo "${VECTIO_PORT:-18080}" )
echo "export VECTIO_URL=\"http://$(tailscale ip -4):$port\"" >> "$RC"
. "$RC"
```

> 서버가 `zsh`면 `~/.zshrc`에 등록됩니다. 포트는 `deploy/vectio.env`의 `VECTIO_PORT`(없으면 18080)를 읽습니다.
> 서버 안에서는 이름 대신 위처럼 **Tailscale IP**를 씁니다. 서버에서 자기 이름은 `127.0.1.1`로 풀려 연결이 거부됩니다.

`vectio list`가 오류 없이 끝나면 됩니다.

**Windows PC에서 쓰기**

Tailscale이 켜진 상태에서 아래를 PowerShell에서 진행합니다. Windows 빌드는 아직 실제 환경에서 확인하지 못했습니다([검증 현황](#검증-현황)).

1. [Git for Windows](https://git-scm.com/download/win)를 설치합니다.
2. [rustup-init.exe](https://rustup.rs)를 실행합니다. Visual Studio Build Tools 설치를 안내하면 **"C++를 사용한 데스크톱 개발"** 워크로드를 선택해 설치하고, 이후 기본값(`1`)으로 진행합니다.
3. **새 PowerShell 창**을 열고 버전을 확인합니다(1.89 이상).

   ```powershell
   rustc --version
   ```

4. 소스를 받아 설치합니다(수 분 걸립니다).

   ```powershell
   git clone https://github.com/aivance-kr/varius.git $HOME\varius
   cd $HOME\varius\Vectio
   cargo install --path . --locked
   ```

5. 서버 주소를 등록하고 **PowerShell 창을 닫았다가 새로 엽니다**.

   ```powershell
   [Environment]::SetEnvironmentVariable("VECTIO_URL", "http://ubuntu-server:18080", "User")
   ```

6. 확인합니다. 오류 없이 끝나면 성공입니다.

   ```powershell
   vectio list
   ```

7. 사용합니다.

   ```powershell
   vectio push $HOME\Downloads\build.zip     # 파일 올리기(예시 경로. 실제 파일로 바꿔 실행)
   vectio push --clipboard               # Windows 클립보드(텍스트·이미지) 올리기
   vectio pull --clipboard               # 최신 텍스트·이미지를 Windows 클립보드로 받기
   vectio list                           # 목록 보기
   vectio pull --file build.zip          # 파일 받기(현재 폴더에 저장)
   ```

> PowerShell 5.1의 `|` 파이프는 바이너리를 보존하지 못하고 한글이 깨질 수 있습니다.
> Windows에서는 `--clipboard`나 파일 경로 인자를 쓰세요. PowerShell 7.4 이상은 파이프가 안전합니다.

**명령 모음**

서버·Windows·macOS 어디서든 `VECTIO_URL`이 등록되어 있으면 같습니다. 예시는 bash 기준입니다.

| 하고 싶은 일 | 명령 |
|---|---|
| 로그를 파이프로 보내기 | `cat error.log \| vectio push` |
| 텍스트 보내기 | `vectio push "hello"` |
| 파일 보내기 | `vectio push ./build.tar.gz` |
| 이미지를 파이프로 보내기 | `cat shot.png \| vectio push` |
| OS 클립보드 보내기 | `vectio push --clipboard` |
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
- `--clipboard`는 macOS·Windows에서 지원하고, 디스플레이가 없는 우분투 서버에서는 지원하지 않습니다.

> API 키나 비밀번호를 명령 인자로 넘기면 셸 기록과 프로세스 목록에 남습니다.
> 민감한 값은 `pbpaste | vectio push`처럼 파이프로 보내세요. 올린 값은 만료 전까지 허브에 접근 가능한 tailnet 기기에서 볼 수 있습니다.

### 서버 설정 (선택)

설정 파일이 없으면 포트 18080, 보관 24시간, 허용 이름은 `hostname` 출력 하나(전체 이름은 거부됨), 저장 위치 `Vectio/data/`로 동작합니다.
바꾸려면 `deploy/vectio.env`(예시: `deploy/vectio.env.example`)를 고치고 재시작합니다.

> 기본 포트는 흔히 충돌하는 8080을 피해 **18080**입니다. 예전 기본값(8080)으로 설치한 서버는 업데이트 후 재시작하면
> 18080으로 바뀌므로, 브라우저 즐겨찾기·`VECTIO_URL`·`ufw` 규칙·`tailscale serve` 대상 포트도 18080으로 바꿉니다.
> 8080을 그대로 쓰려면 `deploy/vectio.env`에 `VECTIO_PORT=8080`을 적습니다.

```bash
sudo systemctl restart vectio
```

| 작업 | 명령 |
|---|---|
| 상태 | `systemctl status vectio` |
| 로그 | `journalctl -u vectio -f` |
| 갱신 | `cd ~/varius && git pull && cd Vectio && cargo build --release && sudo systemctl restart vectio` |
| 삭제 | `sudo systemctl disable --now vectio` |

서비스 없이 직접 실행하려면(설정 파일은 동일하게 읽습니다) 다음을 씁니다.

```bash
deploy/serve.sh
```

옵션을 직접 주려면 바이너리를 실행합니다. `--bind`는 필수이고 Tailscale 주소와 루프백만 받습니다.

```bash
vectio serve --bind "$(tailscale ip -4):18080" --ttl 24h --allow-host ubuntu-server --allow-host ubuntu-server.tail1234.ts.net
```

### HTTPS 추가 (선택)

웹 UI에서 **이미지를 클립보드로 복사**하려면 HTTPS가 필요합니다. 텍스트·파일 공유는 HTTP만으로 됩니다.

> **주의:** HTTPS 인증서를 발급하면 서버 이름과 tailnet DNS 이름이 공개 Certificate Transparency 로그에 영구히 남습니다.
> 기기 이름에 민감한 정보가 있다면 먼저 이름을 바꾸세요.

1. Tailscale 관리 콘솔 DNS 페이지에서 **HTTPS Certificates**를 켭니다. 같은 페이지의 tailnet 이름(`xxxx.ts.net`)을 확인합니다.
2. 서버에서 `~/varius/Vectio` 디렉터리의 `deploy/vectio.env`에 루프백 수신을 추가합니다. `VECTIO_ALLOW_HOSTS`는 서버 설치 4)단계에서 이미 짧은 이름과 전체 이름을 적었으므로 그대로 둡니다.

   ```bash
   echo 'VECTIO_LOOPBACK=1' >> deploy/vectio.env
   cat deploy/vectio.env
   ```

3. 서버에서 재시작하고 HTTPS 중계를 켭니다. 재부팅 후에도 유지됩니다.

   ```bash
   sudo systemctl restart vectio
   sudo tailscale serve --bg 18080
   ```

4. 브라우저에서 서버 설치 6)단계에서 출력한 **전체 이름** 주소(`http://`를 `https://`로 바꾸고 `:18080`을 뺀 것, 예: `https://ubuntu-server.tail1234.ts.net`)로 접속합니다. **짧은 이름으로는 HTTPS가 되지 않습니다.**
   기존 HTTP 주소도 계속 쓸 수 있습니다.

끄려면 다음을 실행합니다.

```bash
sudo tailscale serve --https=443 18080 off
```

### 문제 해결

| 증상 | 확인 |
|---|---|
| `허브 주소가 없습니다` | `VECTIO_URL` 미설정. 설정 후 **새 셸·새 PowerShell 창**에서 실행 |
| 브라우저·CLI 접속이 안 됨 | 기기의 Tailscale이 켜져 있는지, 서버에서 `systemctl status vectio`가 `active (running)`인지 확인 |
| 이름으로는 안 되고 `http://100.x.y.z:18080`은 됨 | MagicDNS 꺼짐, 또는 Android의 Private DNS 설정 영향. 관리 콘솔에서 MagicDNS를 확인 |
| 이름으로 접속했는데 거부됨 | 접속에 쓴 이름이 `deploy/vectio.env`의 `VECTIO_ALLOW_HOSTS`에 없음. 짧은 이름과 전체 이름(`….ts.net`)은 별개라 둘 다 적고 `sudo systemctl restart vectio` |
| 서비스가 계속 재시작됨 | `journalctl -u vectio -n 50`. `tailscale ip -4` 실패(Tailscale 로그아웃 상태 등)가 흔한 원인 |
| 브라우저나 `vectio list`가 `허브가 예상하지 못한 응답을 보냈습니다 (404 Not Found)` 등 엉뚱한 응답을 받음 | 포트를 다른 프로그램이 이미 쓰는 경우. 서버에서 `journalctl -u vectio -n 20`에 `Address already in use`가 보이면 `deploy/vectio.env`의 `VECTIO_PORT`를 안 쓰는 포트로 바꾸고 `sudo systemctl restart vectio`. 접속 주소와 `VECTIO_URL`의 포트도 같이 바꿈. 쓰는 포트는 `ss -ltnp \| grep 포트번호`로 확인 |
| 서버에서 `ufw`를 쓰는데 접속이 안 됨 | `sudo ufw allow in on tailscale0 to any port 18080 proto tcp` |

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

- **우분투 서버**: Rust 1.89 이상과 Cargo(현재 의존성 조합이 요구하는 최소 버전), C 컴파일러, Tailscale
- **다른 기기(Windows·Mac·Android)**: Tailscale 앱과 브라우저만 있으면 됩니다(Rust 불필요)
- 모든 기기가 같은 tailnet에 로그인되어 있고 MagicDNS가 켜져 있어야 합니다
- CLI를 쓰는 기기만 Rust가 추가로 필요합니다([CLI 사용 (선택)](#cli-사용-선택))

설치 절차는 위 [사용법](#사용법)에 단계별로 있습니다.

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
- Android 폰(Tailscale 앱 + Chrome)과 그 외 모바일 브라우저, Safari, Firefox에서의 웹 UI 동작

## 개발

개발 규칙과 로컬 검증 명령은 [`CLAUDE.md`](CLAUDE.md), 세부 설계는
[설계 문서](docs/superpowers/specs/2026-12-01-vectio-design.md)를 참고하세요.

## 라이선스

[MIT](../LICENSE)

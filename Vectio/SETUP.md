# Vectio 설치 가이드

Vectio 서버를 우분투에 설치해 상주시키고, 다른 기기에서 접속하는 절차입니다.
프로젝트 소개와 사용법은 [`README.md`](README.md)를 보세요.

**Vectio는 우분투 서버 한 대에만 설치합니다.** 나머지 기기(Windows PC, Mac, Android 폰)는 Tailscale만 켜고
**브라우저로 접속해서** 씁니다. 다른 기기에는 Vectio를 설치하지 않습니다(선택 기능인 CLI·데스크톱 앱을 쓸 때만 설치).

1. 모든 기기를 같은 Tailscale 계정(tailnet)에 로그인시킵니다.
2. 우분투 서버에 Vectio를 설치하고 systemd로 상주시킵니다.
3. 다른 기기에서는 브라우저로 서버 주소에 접속합니다.

Mac·Windows 데스크톱 앱(터미널 명령 `vectio`와 우클릭 공유 포함)은 선택 기능입니다. 필요할 때만
[Mac·Windows 앱 설치 (선택)](#3-macwindows-앱-설치-선택)를 보세요. 서버 터미널에서 명령만 쓰려면 [CLI만 설치 (선택)](#4-cli만-설치-선택)를 봅니다.

## 준비물

- **우분투 서버**: Rust 1.89 이상과 Cargo(현재 의존성 조합이 요구하는 최소 버전), C 컴파일러, Tailscale
- **다른 기기(Windows·Mac·Android)**: Tailscale 앱과 브라우저만 있으면 됩니다(Rust 불필요)
- 모든 기기가 같은 tailnet에 로그인되어 있고 MagicDNS가 켜져 있어야 합니다
- 데스크톱 앱이나 CLI를 쓰는 기기만 Rust가 추가로 필요합니다([Mac·Windows 앱 설치 (선택)](#3-macwindows-앱-설치-선택), [CLI만 설치 (선택)](#4-cli만-설치-선택))

## 0. 사전 준비

1. [Tailscale 관리 콘솔](https://login.tailscale.com/admin/dns)의 DNS 페이지에서 **MagicDNS**를 켭니다.
2. 서버와 사용할 기기 모두에 Tailscale을 설치하고 **같은 계정으로 로그인**합니다(서버는 아래 1)단계, 다른 기기는 2절).

## 1. 우분투 서버 설치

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

서버는 `Host` 헤더가 허용 목록에 없는 요청을 거부합니다. 기본값은 `hostname` 출력 하나뿐이라, **짧은 이름(예: `martin-server`)과 전체 이름(예: `martin-server.tail1234.ts.net`)을 둘 다 적어야 합니다.** 하나라도 빠지면 그 이름으로는 접속이 거부되고, 전체 이름은 HTTPS에도 필요합니다.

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
짧은 이름: http://martin-server:18080
전체 이름: http://martin-server.tail1234.ts.net:18080
IP 주소:   http://100.101.102.103:18080
```

전체 이름이 `.ts.net`으로 끝나지 않거나 짧은 이름이 비어 있으면 MagicDNS가 꺼져 있는 것입니다.
두 이름은 4)단계에서 `deploy/vectio.env`에 쓴 값과 같아야 합니다. 다르면 4)단계 명령을 다시 실행하고 `sudo systemctl restart vectio`를 합니다.

이것으로 서버 준비가 끝났습니다. 아래 2절에서 쓰는 주소는 여기서 출력된 **짧은 이름 주소**입니다.

## 2. 다른 기기에서 브라우저로 접속

설치할 것은 **Tailscale 앱 하나**입니다.

**Windows PC·Mac**

1. <https://tailscale.com/download> 에서 Tailscale을 설치하고 같은 계정으로 로그인합니다.
2. 브라우저(Chrome, Edge 등)에서 1절 6)단계에서 출력한 짧은 이름 주소(예: `http://martin-server:18080`)에 접속합니다.
3. 자주 쓰면 즐겨찾기에 추가합니다.

**Android 폰**

1. Play 스토어에서 **Tailscale**을 설치하고 같은 계정으로 로그인합니다. VPN 연결 허용 창이 뜨면 허용하고, 앱에서 Tailscale을 **켭니다**(연결됨 상태).
2. Chrome에서 같은 주소에 접속합니다.
3. 홈 화면에 두고 쓰려면 Chrome 메뉴(⋮) → **홈 화면에 추가**를 선택합니다.

이름 주소가 열리지 않으면 6)단계에서 출력한 **IP 주소**(`http://100.x.y.z:18080`)로 접속합니다.

웹 UI 쓰는 법은 [`README.md`의 웹 UI 사용](README.md#웹-ui-사용)을 보세요.

## 3. Mac·Windows 앱 설치 (선택)

**명령 하나로 데스크톱 앱, 터미널 명령(`vectio`), 우클릭 공유가 함께 설치됩니다.** 허브 주소도 앱에서 한 번만 입력하면
CLI와 우클릭 공유가 같은 주소를 씁니다(`VECTIO_URL` 등록 불필요).

| 함께 설치되는 것 | Windows | macOS |
|---|---|---|
| 데스크톱 앱 | 시작 메뉴 **Vectio**. 트레이 상주, `Alt+V` | `응용 프로그램`의 **Vectio**. 메뉴 막대 상주, `Option+V` |
| CLI `vectio` | 설치 폴더가 사용자 PATH에 추가됨 | `~/.local/bin/vectio` 링크(필요하면 `~/.zprofile`에 PATH 추가) |
| 우클릭 공유 | 파일 우클릭 > 추가 옵션 > 보내기 > **Vectio로 공유** | 파일 우클릭 > 빠른 동작 > **Vectio로 공유** |

기능은 [`README.md`의 데스크톱 앱](README.md#데스크톱-앱-macoswindows)을 보세요. 소스에서 빌드하므로 처음 빌드는 수 분 이상 걸립니다.

**Mac**

1. 터미널에서 Xcode 명령행 도구와 Rust를 설치합니다(이미 있으면 건너뜁니다).

   ```bash
   xcode-select --install
   ```

   ```bash
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y && . "$HOME/.cargo/env"
   ```

2. 소스를 받습니다. 이미 받아 둔 소스가 있으면 이 단계 대신 `git -C ~/varius pull`을 실행합니다.

   ```bash
   git clone https://github.com/aivance-kr/varius.git ~/varius
   ```

3. 빌드하고 설치합니다. 스크립트가 CLI와 앱을 빌드해 `/Applications/Vectio.app`을 교체하고(실행 중인 앱은 끝냄) 앱을 실행합니다.

   ```bash
   sh ~/varius/Vectio/deploy/build-desktop.sh
   ```

4. 앱이 뜨면 알림 허용 창은 허용하고, 허브 주소에 1절 6)단계의 짧은 이름 주소(예: `http://martin-server:18080`)를 넣어 **연결**을 누릅니다.
   앱이 실행될 때 CLI 링크와 빠른 동작을 등록합니다.

**Windows PC**

Tailscale이 켜진 상태에서 PowerShell로 진행합니다.

1. [Git for Windows](https://git-scm.com/download/win)를 설치합니다.
2. [rustup-init.exe](https://rustup.rs)를 실행합니다. Visual Studio Build Tools 설치를 안내하면 **"C++를 사용한 데스크톱 개발"** 워크로드를 선택해 설치하고, 이후 기본값(`1`)으로 진행합니다.
3. **새 PowerShell 창**을 열고 소스를 받습니다. 이미 받아 둔 소스가 있으면 `git -C $HOME\varius pull`을 실행합니다.

   ```powershell
   git clone https://github.com/aivance-kr/varius.git $HOME\varius
   ```

4. 빌드하고 설치 파일을 실행합니다. 스크립트가 CLI와 설치 파일을 빌드하고, 실행 중인 앱을 끝낸 뒤 설치 파일을 엽니다.
   Windows 기본 실행 정책은 `.ps1`을 막으므로 `-ExecutionPolicy Bypass`로 이번 실행만 허용합니다(시스템 설정은 바뀌지 않습니다).

   ```powershell
   powershell -ExecutionPolicy Bypass -File $HOME\varius\Vectio\deploy\build-desktop.ps1
   ```

5. 설치 화면을 마치고 시작 메뉴에서 **Vectio**를 실행합니다. 허브 주소에 1절 6)단계의 짧은 이름 주소를 넣어 **연결**을 누릅니다.
   트레이 아이콘이 숨은 아이콘(`^`) 안에 있으면 작업 표시줄로 끌어내 두면 편합니다.

**확인**

**새 터미널(PowerShell) 창**을 열고 실행합니다. 오류 없이 끝나면 CLI가 앱의 허브 주소로 연결된 것입니다.

```bash
vectio list
```

파일을 우클릭해 **Vectio로 공유**를 누르면 화면 없이 올리고 OS 알림으로 결과를 알립니다.

- 허브 주소는 앱 설정 폴더의 `settings.json`에 저장됩니다(macOS `~/Library/Application Support/kr.aivance.vectio/`,
  Windows `%APPDATA%\kr.aivance.vectio\`). 바꾸려면 트레이 메뉴의 **허브 주소 변경**을 씁니다. CLI·우클릭에도 바로 적용됩니다.
- 터미널에서 `VECTIO_URL`을 설정하면 CLI는 그 값을 우선합니다. 우클릭 공유는 앱 설정을 우선합니다.
- macOS 빠른 동작이 메뉴에 보이지 않으면 Finder를 다시 시작합니다(`killall Finder`). 그래도 없으면 시스템 설정 > 일반 > 로그인 항목 및 확장 프로그램 >
  확장 프로그램 > **Finder**(macOS 버전에 따라 "빠른 동작")에서 **Vectio로 공유**를 켭니다.
- macOS에서 `vectio`를 찾지 못하면 `~/.local/bin`이 PATH에 없는 것입니다. 새 터미널 창을 열거나 `. ~/.zprofile`을 실행합니다.
  이미 `~/.local/bin/vectio`에 다른 파일이 있으면 앱은 덮어쓰지 않습니다.
- 처음 공유할 때 알림이 안 보이면 시스템 설정(Windows 설정) > 알림에서 Vectio 알림을 허용합니다.
- **갱신**: 소스를 `git pull`로 받고 3단계(Windows는 4단계) 명령을 다시 실행합니다.
- **삭제(Windows)**: 설정 > 앱 > 설치된 앱 > **Vectio** 제거. PATH와 보내기 메뉴도 함께 지워집니다.
- **삭제(macOS)**: 아래를 실행합니다.

  ```bash
  pkill -x vectio-app; rm -rf /Applications/Vectio.app "$HOME/Library/Services/Vectio로 공유.workflow" "$HOME/.local/bin/vectio"
  ```

  `~/.zprofile`의 `# Vectio 앱이 추가` 줄과 그 아래 `export PATH` 줄은 필요 없으면 지웁니다.

## 4. CLI만 설치 (선택)

앱 없이 터미널 명령만 쓸 때입니다. **3절로 앱을 설치했다면 이미 CLI가 있으므로 건너뜁니다.**
터미널에서 파이프로 로그를 보내거나, 스크립트로 자동 전송하거나, HTTP 주소에서 이미지를 OS 클립보드로 바로 받고 싶을 때 씁니다.

**서버에서 쓰기**

서버에는 이미 빌드한 소스가 있으므로 `~/varius/Vectio`에서 PATH에 설치하고 주소를 등록합니다.

```bash
cargo install --path vectio-cli --locked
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

**앱 없는 Windows PC에서 쓰기**

1. 3절 Windows PC의 1~3단계로 Git·Rust를 설치하고 소스를 받습니다.
2. CLI를 설치합니다(수 분 걸립니다).

   ```powershell
   cd $HOME\varius\Vectio
   cargo install --path vectio-cli --locked
   ```

3. 서버 주소를 등록하고 **PowerShell 창을 닫았다가 새로 엽니다**.

   ```powershell
   [Environment]::SetEnvironmentVariable("VECTIO_URL", "http://martin-server:18080", "User")
   ```

4. `vectio list`가 오류 없이 끝나면 됩니다. 사용법은 [`README.md`의 CLI 명령](README.md#cli-명령)을 보세요.

**앱 없는 Mac에서 쓰기**: 3절 Mac의 1~2단계 뒤 `cd ~/varius/Vectio && cargo install --path vectio-cli --locked`로 설치하고,
`~/.zshrc`에 `export VECTIO_URL=http://martin-server:18080`을 추가합니다.

> PowerShell 5.1의 `|` 파이프는 바이너리를 보존하지 못하고 한글이 깨질 수 있습니다.
> Windows에서는 `--clipboard`나 파일 경로 인자를 쓰세요. PowerShell 7.4 이상은 파이프가 안전합니다.

### 앱 없이 우클릭 공유 연결

3절로 앱을 설치했다면 필요 없습니다. CLI만 설치한 기기에서 `vectio share`를 우클릭 메뉴에 연결합니다.
알림을 끄려면 `VECTIO_NO_NOTIFY=1`을 지정합니다.

- **Windows**: 보내기 > **Vectio로 공유**를 만들고 허브 주소를 사용자 환경변수 `VECTIO_URL`로 저장합니다.
  삭제는 같은 명령에 `-Uninstall`을 붙입니다.

  ```powershell
  powershell -ExecutionPolicy Bypass -File $HOME\varius\Vectio\deploy\windows-sendto.ps1 -Url "http://martin-server:18080"
  ```

- **macOS**: 빠른 동작(`~/Library/Services/Vectio로 공유.workflow`)을 만들고 허브 주소를 `~/.config/vectio/env`에 저장합니다.
  삭제는 `--uninstall`을 붙입니다. `vectio`를 기본 위치(`~/.cargo/bin`, Homebrew, `~/.local/bin`) 밖에 설치했다면
  `~/.config/vectio/env`에 `export VECTIO_BIN=/전체/경로/vectio` 줄을 추가합니다.

  ```bash
  sh ~/varius/Vectio/deploy/macos-quick-action.sh --url http://martin-server:18080
  ```

## 서버 설정 (선택)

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
| 갱신 | `cd ~/varius && git pull && cd Vectio && cargo build --release && deploy/install.sh --render && sudo systemctl daemon-reload && sudo systemctl restart vectio` |
| 삭제 | `sudo systemctl disable --now vectio` |

> 갱신 명령의 `deploy/install.sh --render`는 유닛 파일만 다시 만들어 템플릿·`VECTIO_DATA_DIR` 변경을 반영합니다. 등록(`enable`)은 하지 않으므로 이미 등록된 서버에서 충돌 없이 돌아갑니다.

서비스 없이 직접 실행하려면(설정 파일은 동일하게 읽습니다) 다음을 씁니다.

```bash
deploy/serve.sh
```

옵션을 직접 주려면 바이너리를 실행합니다. `--bind`는 필수이고 Tailscale 주소와 루프백만 받습니다.

```bash
vectio serve --bind "$(tailscale ip -4):18080" --ttl 24h --allow-host martin-server --allow-host martin-server.tail1234.ts.net
```

## HTTPS 추가 (선택)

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

4. 브라우저에서 서버 설치 6)단계에서 출력한 **전체 이름** 주소(`http://`를 `https://`로 바꾸고 `:18080`을 뺀 것, 예: `https://martin-server.tail1234.ts.net`)로 접속합니다. **짧은 이름으로는 HTTPS가 되지 않습니다.**
   기존 HTTP 주소도 계속 쓸 수 있습니다.

끄려면 다음을 실행합니다.

```bash
sudo tailscale serve --https=443 18080 off
```

## 문제 해결

| 증상 | 확인 |
|---|---|
| `허브 주소가 없습니다` | 데스크톱 앱에 주소를 입력하지 않았고 `VECTIO_URL`도 없음. 앱에서 주소를 입력하거나 `VECTIO_URL` 설정 후 **새 셸·새 PowerShell 창**에서 실행 |
| `deploy/install.sh`가 `Failed to enable unit: File /etc/systemd/system/vectio.service already exists` | 예전에 복사된 유닛 파일이 남아 있음. `sudo systemctl stop vectio; sudo rm -f /etc/systemd/system/vectio.service; sudo systemctl daemon-reload; cd ~/varius/Vectio && deploy/install.sh` |
| 브라우저·CLI 접속이 안 됨 | 기기의 Tailscale이 켜져 있는지, 서버에서 `systemctl status vectio`가 `active (running)`인지 확인 |
| 이름으로는 안 되고 `http://100.x.y.z:18080`은 됨 | MagicDNS 꺼짐, 또는 Android의 Private DNS 설정 영향. 관리 콘솔에서 MagicDNS를 확인 |
| 이름으로 접속했는데 거부됨 | 접속에 쓴 이름이 `deploy/vectio.env`의 `VECTIO_ALLOW_HOSTS`에 없음. 짧은 이름과 전체 이름(`….ts.net`)은 별개라 둘 다 적고 `sudo systemctl restart vectio` |
| 서비스가 계속 재시작됨 | `journalctl -u vectio -n 50`. `tailscale ip -4` 실패(Tailscale 로그아웃 상태 등)가 흔한 원인 |
| 브라우저나 `vectio list`가 `허브가 예상하지 못한 응답을 보냈습니다 (404 Not Found)` 등 엉뚱한 응답을 받음 | 포트를 다른 프로그램이 이미 쓰는 경우. 서버에서 `journalctl -u vectio -n 20`에 `Address already in use`가 보이면 `deploy/vectio.env`의 `VECTIO_PORT`를 안 쓰는 포트로 바꾸고 `sudo systemctl restart vectio`. 접속 주소와 `VECTIO_URL`의 포트도 같이 바꿈. 쓰는 포트는 `ss -ltnp \| grep 포트번호`로 확인 |
| 서버에서 `ufw`를 쓰는데 접속이 안 됨 | `sudo ufw allow in on tailscale0 to any port 18080 proto tcp` |

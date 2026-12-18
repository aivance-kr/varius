# Vectio 설계

- 작성일: 2026-12-01
- 상태: 승인됨(2026-12-01)
- 규모: 프로젝트(신규)

**[제안]** 표시는 작성자가 채우고 사용자가 문서 승인으로 함께 확정한 결정이다.

## 1. 의도와 목표

같은 tailnet의 서버와 PC 사이에서 외부 클라우드 없이 텍스트·이미지·파일을 빠르게 주고받는다.
우분투 서버에 허브 하나를 systemd로 상주시키고 macOS, Windows, 우분투 서버에서 CLI와 브라우저로 사용한다.

**목표**

- 터미널에서 명령 하나로 텍스트·파일·OS 클립보드를 올리고 받는다.
- 브라우저(모바일 포함)에서 하나의 타임라인으로 보고, 올리고, 복사하고, 내려받는다.
- 최대 크기(기본 1GB) 파일을 전송해도 메모리 사용량이 파일 크기에 비례하지 않는다.
- 재시작해도 만료 전 항목이 남는다.
- 웹 UI를 포함한 실행 파일 하나로 배포한다.

**비목표**: OS 클립보드 자동 동기화, 공인 인터넷 공개, 사용자 계정, 이어받기(Range), 종단 간 암호화,
디렉터리 업로드, 허브 다중화.

**실패로 보는 것**: 잘못된 설정으로 tailnet 밖에 열리는 것, 대용량 전송으로 서버 메모리가 고갈되는 것,
기존 파일을 말없이 덮어쓰는 것, 클립보드 내용이 로그에 남는 것.

## 2. 검토한 저장 방식

| 안 | 장점 | 단점 |
|---|---|---|
| **A. 항목별 디렉터리 + JSON (선택)** | DB 없음, 재시작 후 보존, 파일만으로 점검 가능 | 항목이 수만 건이면 기동이 느려짐 |
| B. SQLite | 조회·확장 유리 | 파일과 DB의 불일치 처리, C 번들 빌드 |
| C. 메모리 | 가장 단순 | 재시작하면 목록 소실, 상주 서비스에 부적합 |

사용자가 A를 선택했다. 만료가 24시간이라 항목 수가 적고, 원본이 어차피 파일이므로 DB의 이점이 작다.

## 3. 항목 모델과 저장소

```
data/
├── items/<id>/meta.json
├── items/<id>/data
├── tmp/<id>/            # 업로드 중, 삭제 중
└── .lock                # 중복 실행 방지
```

| 메타데이터 | 설명 |
|---|---|
| `id` | UUID v7. 완료 순서 정렬 기준 |
| `kind` | `text` / `image` / `file` |
| `name` | 파일명(NFC). `text`는 `null` |
| `size` | 바이트 수 |
| `mime` | 서버가 정한 형식. `file`은 `application/octet-stream` |
| `preview` | `text`의 앞 200자, 나머지는 `null` |
| `created_at`, `expires_at` | Unix 밀리초(UTC). 웹은 현지 시각, CLI는 상대 시간으로 표시 |

- **저장**: 업로드용 임시 ID로 `tmp/<임시 ID>/data`를 받는다. 수신이 끝난 시점에 `id`, `created_at`, `expires_at`을 확정하고
  `meta.json`을 써서 `fsync`한 뒤 디렉터리를 `items/<id>`로 `rename`하고 부모 디렉터리(`items/`)도 `fsync`한다.
  색인 등록과 SSE 알림은 그 다음에 한다. 늦게 끝난 큰 파일도 완료 시점에 최신 항목이 된다. [제안]
- **삭제**: 색인에서 빼고 `tmp/`로 `rename`한 뒤 지운다. 전송 중인 다운로드는 열린 핸들로 끝까지 진행된다.
- **기동**: `tmp/`를 비우고 `items/`를 읽어 색인을 만든다. 손상된 항목은 ID만 경고로 남기고 건너뛰며 자동 삭제하지 않는다.
- **만료**: `expires_at`은 업로드 완료 시 확정한다. 지난 항목은 정리 전이라도 조회되지 않으며 60초마다 실제로 삭제한다. [제안]
- **중복 실행 방지**: `data/`에 잠금 파일을 잡아 두 프로세스가 같은 디렉터리를 쓰지 못하게 한다. [제안]
- **권한**: 디렉터리 `0700`, 파일 `0600`(Unix).

### 종류 판별 [제안]

클라이언트는 `text`와 `file`만 보낸다. 서버는 `file`의 앞부분 시그니처가 PNG/JPEG/GIF/WebP면 `image`로 분류한다.
따라서 `push shot.png`, 파이프, 웹 붙여넣기가 모두 같은 이미지 항목이 된다. `text`는 UTF-8이어야 한다.

### 파일명 [제안]

`/`와 `\` 앞의 디렉터리 성분과 제어 문자를 제거하고 NFC로 정규화한 뒤 255바이트 이내로 자른다.
이름이 없거나 비면 `image-<ID 뒤 8자>.<확장자>` 또는 `file-<ID 뒤 8자>`로 정한다.
같은 이름을 허용하며 이름으로 찾을 때는 최신 항목을 쓴다. OS별 금지 문자는 내려받는 CLI가 처리한다.

## 4. 상한

| 대상 | 기본값 | 옵션 |
|---|---|---|
| 파일·이미지 하나 | 1GB | `--max-file` |
| 텍스트 하나 | 1MB | `--max-text` |
| 전체 | 10GB | `--max-total` |

- 단위는 1024 기반이다. 초과하면 거부하고 기존 항목을 지우지 않는다.
- 전체 용량은 청크마다 예약해 동시 업로드에서도 넘지 않게 하고, 실패하면 예약을 되돌린다.
- 청크 스트림에서 상한 검사와 예약을 한 뒤 `StreamReader` → `tokio::io::copy`로 쓴다.
- 60초 동안 데이터가 오지 않는 업로드는 중단한다. [제안]
- 업로드 요청 바디 전체는 `--max-file`과 `--max-text` 중 큰 값 + 64KB로 제한하고 `kind`는 16B, `name`은 4KB까지만 읽는다.
  길이 제한 없이 필드를 통째로 읽지 않는다. [제안]

## 5. HTTP API

| 메서드·경로 | 동작 |
|---|---|
| `GET /` | 웹 UI |
| `GET /api/v1/items` | 최신순 목록. `kind`(쉼표 구분), `name`, `limit`(기본 100, 최대 500), `before`(ID) |
| `POST /api/v1/items` | 업로드. `multipart` 필드 순서는 `kind`, `name`(선택), `content`. `201`과 항목 반환 |
| `GET /api/v1/items/{id}` | 메타데이터 |
| `GET /api/v1/items/{id}/content` | 원본. 기본 `attachment`, `?inline=1`은 `image`만 허용(아니면 `INVALID_REQUEST`) |
| `DELETE /api/v1/items/{id}` | 삭제. `204` |
| `GET /api/v1/events` | SSE |

목록 응답은 `{"items": [...], "next_before": "<id>" 또는 null}`이다.
오류 응답은 `{"error": {"code": "NOT_FOUND", "message": "..."}}` 형식이다.

| 상태 | 코드 |
|---|---|
| 400 | `INVALID_REQUEST` |
| 403 | `PEER_NOT_ALLOWED`, `HOST_NOT_ALLOWED`, `ORIGIN_NOT_ALLOWED` |
| 404 | `NOT_FOUND` |
| 408 | `UPLOAD_TIMEOUT` |
| 413 | `ITEM_TOO_LARGE` |
| 422 | `INVALID_TEXT` |
| 507 | `STORAGE_FULL`(전체 상한 초과, 디스크 부족) |
| 500 | `INTERNAL_ERROR`(상세는 응답에 넣지 않음) |
| 503 | `TOO_MANY_SUBSCRIBERS`(SSE 동시 구독 64개 초과) |

**SSE**: `added`(항목 메타데이터), `removed`(ID), `resync`(수신이 밀려 목록 재조회 필요).
15초마다 keep-alive를 보낸다. 클라이언트는 연결·재연결 시 목록을 다시 조회한다.
동시 구독은 64개까지 받고 넘으면 503 `TOO_MANY_SUBSCRIBERS`로 거부한다(연결이 쌓여 파일 디스크립터·메모리가 고갈되지 않게).
구독이 끝나면 자리를 돌려준다.

## 6. 서버

```
vectio serve --bind <주소:포트>... [--ttl 24h] [--allow-host <이름>]... [--data-dir ./data]
             [--max-file 1GB] [--max-text 1MB] [--max-total 10GB]
```

- `--bind`는 필수다. 루프백과 Tailscale 대역(`100.64.0.0/10`, `fd7a:115c:a1e0::/48`)만 받고 나머지는 거부한다. [제안]
- `--ttl`은 `s`/`m`/`h`/`d` 단위이며 0은 거부한다.
- 하나라도 바인딩에 실패하면 전체를 종료한다.
- `SIGTERM`/`Ctrl+C`를 받으면 새 연결을 막고 SSE를 닫은 뒤 최대 10초 동안 진행 중인 요청을 기다린다. [제안]
- 로그에는 ID·종류·크기·상태만 남기고 내용과 파일명은 남기지 않는다.

### 보안

- **인증**: 앱 자체 인증은 없다. 접근 제어는 Tailscale ACL에 맡긴다. 허브에 접속할 수 있는 기기는 모든 항목을
  읽고 삭제할 수 있다. **허브 서버의 다른 로컬 계정도 HTTP로 같은 권한을 가진다.** 파일 권한으로는 막을 수 없으므로
  신뢰하는 계정만 있는 개인 서버를 전제로 한다.
- **접속 상대**: 상대 IP가 루프백 또는 Tailscale 대역이 아니면 `PEER_NOT_ALLOWED`로 거부한다. Linux는 다른 인터페이스로
  들어온 Tailscale 주소행 패킷도 받을 수 있어 바인딩 검사만으로는 부족하다. SNAT을 끈 서브넷 라우터를 거친 접속은
  지원하지 않는다. [제안]
- **Host**: 바인딩 주소는 포트까지 일치해야 하고, `--allow-host` 이름은 포트가 없거나 바인딩 포트여야 한다.
  대소문자와 끝의 점은 무시한다. 루프백 바인딩이면 `localhost`도 허용한다.
- **Origin**: `POST`/`DELETE`에 있으면 허용된 Host의 `http` 주소이거나, `--allow-host` 이름의 기본 포트 `https` 주소여야 한다.
  없으면 CLI로 보고 허용하고 `null`은 거부한다. 다만 `Origin` 없이 `Sec-Fetch-Site`가 있으면 값이 정확히 하나이고
  `same-origin` 또는 `none`이어야 한다(`cross-site`·`same-site` 등은 `ORIGIN_NOT_ALLOWED`). CLI(reqwest)는 이 헤더를 보내지 않는다.
  CORS 헤더는 보내지 않는다.
- **헤더**: 모든 응답에 `nosniff`, `Referrer-Policy: no-referrer`, `frame-ancestors 'none'`을 적용한다.
  UI의 CSP는 `default-src 'none'`에서 시작해 필요한 것만 허용하고 인라인 스크립트·스타일은 요청별 nonce를 쓴다.
  `base-uri 'none'`과 `form-action 'none'`도 지정한다. 원본 응답에는 `Content-Security-Policy: sandbox`,
  `Cache-Control: private, no-store`, `Cross-Origin-Resource-Policy: same-origin`을 붙인다. [제안]
- 프록시 헤더(`Tailscale-User-*`, `X-Forwarded-*`)는 쓰지 않는다.

## 7. CLI

| 명령 | 동작 |
|---|---|
| `push [값]` | 존재하는 파일이면 파일, 아니면 텍스트. 디렉터리는 오류 |
| `push --text <값>` / `push --file <경로>` | 강제 지정. `--file` 대상이 없으면 오류 |
| `push --clipboard` | OS 클립보드의 이미지를 우선 확인하고 없으면 텍스트 전송 |
| `push --name <이름>` | `stdin`을 이 이름의 파일로 전송. 바이너리도 허용 |
| `pull` | 최신 텍스트를 `stdout`에 원본 그대로 출력 |
| `pull --clipboard` | 최신 텍스트 또는 이미지를 OS 클립보드에 넣기 |
| `pull --file <이름>` | 최신 파일·이미지를 현재 디렉터리에 저장 |
| `pull --file <이름> --output <경로> --force` | 저장 위치 지정, 덮어쓰기 허용 |
| `list [--limit 50]` | 최신순 목록. 시각은 상대 시간("3분 전")으로 표시. 이름·미리보기의 제어 문자는 치환 |

- 입력 우선순위는 `--clipboard` → 인자(`--text`/`--file` 포함) → `stdin`이며 동시에 지정한 옵션은 사용법 오류다.
- `--name`이 없는 `stdin`은 앞부분을 보고 이미지면 `file`, 아니면 `text`로 보낸다. 텍스트 상한까지만 읽어 UTF-8을
  확인하고, 텍스트가 아니면 `--name`을 안내하며 종료한다. 빈 입력은 오류다.
- 내려받기는 대상 디렉터리의 임시 파일에 쓰고 완료 후 옮긴다. `--force`가 없으면 원자적으로 덮어쓰기를 막는다.
- `--output`이 기존 디렉터리면 그 안에 저장한다. 서버가 준 이름을 쓸 때만 현재 OS 규칙에 맞게 정리한다.
- Unix에서 받은 파일의 권한은 `0666`에 umask를 적용한 값이다(임시 파일 기본값 `0600`을 남기지 않는다). [제안]
- 종료 코드는 성공 0, 실행 오류 1, 사용법 오류 2다.
- 연결 제한 시간 5초, 전송 전체 제한 시간은 두지 않는다. 시스템 프록시와 리다이렉트를 쓰지 않는다. [제안]
- 클립보드 이미지 다운로드는 100MB, 디코딩은 16384×16384·512MB로 제한한다. [제안]

## 8. 웹 UI

```
┌ Vectio ───────────────────── ● 연결됨 ┐
│ [ 텍스트 입력 / 이미지 붙여넣기       ] │
│ [파일 선택]                    [전송] │
├───────────────────────────────────────┤
│ 📝 error: connection refused ...      │
│    12:03 · 1.2KB        [복사] [삭제] │
│ 🖼 (미리보기)  image-3fa91c02.png      │
│    12:01 · 240KB [복사] [받기] [삭제] │
│ 📦 build.tar.gz                       │
│    11:58 · 640MB        [받기] [삭제] │
└───────────────────────────────────────┘
```

- 바닐라 HTML/CSS/JS 한 파일이며 밝은·어두운 테마를 시스템 설정에 맞춘다. [제안]
- 화면 전체 드래그 앤 드롭, 여러 파일 순차 업로드, 진행률 표시와 취소를 지원한다. [제안]
- `Ctrl/Cmd+Enter`로 전송한다. 삭제는 한 번 확인한다. [제안]
- 이미지 미리보기는 20MB 이하만 지연 로딩한다. 이미지 복사 버튼은 HTTPS(보안 컨텍스트)에서만 보인다.
- 텍스트 복사는 본문 전체를 대상으로 한다. 사용자 동작 안에서 복사할 수 있도록 미리보기보다 긴 본문은
  펼칠 때 먼저 불러오고, HTTP에서는 `execCommand`와 수동 선택으로 대체한다.
- 사용자 데이터는 모두 `textContent`로 출력한다.
- 숨겨진 탭은 SSE를 닫고 다시 보일 때 연결과 목록을 갱신한다(HTTP/1.1의 출처당 연결 수 제한). [제안]
- 만료 시각이 지난 항목은 `removed` 이벤트를 기다리지 않고 숨긴다. [제안]

## 9. 배포

```
deploy/
├── install.sh            # 유닛 생성 + systemd 등록
├── serve.sh              # env 로드, Tailscale IP 확인, 실행
├── vectio.service.in     # 유닛 템플릿
├── vectio.env.example
├── vectio.env            # gitignore, 선택
└── vectio.service        # gitignore, install.sh가 생성
```

- 서버의 저장소에서 `cargo build --release` 후 `deploy/install.sh`를 저장소 소유 사용자로 실행한다.
  스크립트는 절대 경로와 현재 사용자로 유닛을 만들고 `sudo systemctl enable --now <절대 경로>`를 실행한다.
  root로 실행하거나 경로에 공백·`%`가 있으면 중단한다.
- `vectio.env`가 없어도 동작한다. 포트 18080, TTL 24h, 허용 이름은 `hostname` 값, 데이터는 `Vectio/data/`(gitignore)다.
  `serve.sh`가 직접 환경 파일을 읽으므로 수동 실행과 systemd 실행 결과가 같다.
- 갱신은 `git pull`, `cargo build --release`, `deploy/install.sh`(유닛 재생성), `sudo systemctl daemon-reload`, `sudo systemctl restart vectio` 순으로 한다.
- HTTPS는 `vectio.env`에서 루프백 바인딩과 전체 MagicDNS 이름을 추가하고 `sudo tailscale serve --bg 18080`을 실행한다.
- 유닛은 `tailscaled.service` 이후 시작하고 `Restart=on-failure`, `RestartSec=5`, `UMask=0077`, `NoNewPrivileges=true`를 둔다.
- 격리: `ProtectSystem=strict`, `ProtectHome=read-only`로 파일시스템을 읽기 전용으로 두고 데이터 디렉터리만 `ReadWritePaths=`로 연다.
  `PrivateTmp`, `PrivateDevices`, `ProtectKernelTunables`, `ProtectKernelModules`, `ProtectKernelLogs`, `ProtectControlGroups`,
  `RestrictNamespaces`, `RestrictSUIDSGID`, `LockPersonality`를 켜고 `RestrictAddressFamilies=AF_INET AF_INET6 AF_UNIX`로 제한한다
  (`tailscale ip -4`가 tailscaled 유닉스 소켓을 쓰므로 `AF_UNIX`가 필요하다).
- `install.sh`는 `vectio.env`를 먼저 읽어 `serve.sh`와 같은 규칙으로 데이터 디렉터리를 구해 `ReadWritePaths=`에 넣고,
  등록 전에 그 디렉터리를 권한 700으로 만든다(`ReadWritePaths=` 경로가 없으면 서비스가 시작되지 않는다).
  `VECTIO_DATA_DIR`를 바꾸거나 유닛 템플릿이 바뀌면 `install.sh`를 다시 실행하고 `sudo systemctl daemon-reload`,
  `sudo systemctl restart vectio`를 한다.

## 10. 추가 의존성

기존 목록에 `serde`(`derive`), `serde_json`, `uuid`(`v4`, `v7`), `tempfile`을 더한다. 잠금은 Rust 표준 라이브러리의
`File::try_lock`을 쓴다. 이 함수와 `uuid` 1.29.3이 모두 1.89를 요구하므로 최소 Rust 버전은 1.89다. SSE는 `futures-util`로 `broadcast` 수신기를 감싼다.

## 11. 테스트와 완료 기준

- 단위: 크기·기간 파싱, 파일명 정리(경로 탈출, NFD 한글, Windows 예약 이름), 시그니처, Host/Origin, 바인딩 주소, 접속 상대 주소 검사
- 저장소: 원자적 저장, 재시작 복구, 손상 항목, 만료, 동시 업로드 전체 상한, 중단 시 예약·임시 파일 회수
- HTTP: 실제 서버(루프백 포트 0)를 띄워 모든 경로와 오류 코드, SSE 추가·삭제·종료 검증
- CLI: 실제 바이너리를 실행해 파이프, 파일/텍스트 판별, 원본 일치, 덮어쓰기 방지, 종료 코드 검증
- 클립보드: 트레이트 대역으로 자동 검증하고 macOS·Windows에서 실제 확인
- 수동: 1GB 전송 중 메모리 확인, 브라우저(데스크톱·모바일), 우분투 systemd, `tailscale serve` 경유
- `cargo fmt --check`, `clippy -D warnings`, `cargo test`, `cargo build --release` 통과

Windows·우분투 실기, 서버 systemd, HTTPS는 해당 환경이 필요하므로 개발 PC에서 확인하지 못한 항목을 완료로 표시하지 않는다.

## 12. 추가 결정: Mac·Windows 통합 설치 (2026-12-03)

사용자 요청으로 확정했다. CLI·우클릭·데스크톱 앱을 따로 설치하고 허브 주소를 두 곳(`VECTIO_URL`, 앱 설정)에 넣는 절차가 불편해서다.

- Mac·Windows는 `deploy/build-desktop.sh`·`deploy/build-desktop.ps1` 명령 하나로 앱·CLI·우클릭 공유를 함께 설치한다.
- CLI(`vectio`)는 Tauri sidecar로 앱 번들에 넣는다. Windows는 설치 파일(NSIS 훅)이 사용자 PATH와 보내기 메뉴를 등록·제거하고,
  macOS는 앱이 실행될 때 `~/.local/bin/vectio` 링크, PATH, Finder 빠른 동작을 등록한다.
- 허브 주소는 앱 설정 파일 한 곳에 저장한다. CLI는 `VECTIO_URL`을 우선하고 없으면 앱 설정을 읽으며, 우클릭 공유(앱 `--share`)는 앱 설정을 우선한다.
  설정 파일이 손상됐거나 주소가 잘못됐으면 다른 주소로 넘어가지 않고 실패한다.
- 우분투 서버 설치와 앱 없는 CLI 설치(`cargo install`)는 그대로 둔다.

## 13. 구현자에게 맡기는 것

모듈 내부 구조, 내부 타입과 함수 이름, UI 세부 스타일, 오류 문구, 정리 주기 구현 방법.

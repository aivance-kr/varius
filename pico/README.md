# pico — 라즈베리파이 피코로 데이터 올리기 (입문 가이드)

라즈베리파이 피코(Raspberry Pi Pico)가 **측정한 값(예: 온도)을 내 컴퓨터(서버)로 보내서 저장**하는 과정을
처음부터 끝까지 따라 할 수 있게 정리한 문서입니다. 라즈베리파이를 처음 만져 봐도 됩니다.

## 목차

1. [최종 결과물 — 무엇을 만드나](#1-최종-결과물--무엇을-만드나)
2. [준비물](#2-준비물)
3. [꼭 알아야 할 용어](#3-꼭-알아야-할-용어)
4. [어떤 언어를 쓸까](#4-어떤-언어를-쓸까)
5. [어떤 방식으로 올릴까 (A / B)](#5-어떤-방식으로-올릴까-a--b)
6. [Step 1. 피코에 MicroPython 설치](#step-1-피코에-micropython-설치)
7. [Step 2. 코딩 도구(Thonny) 설치와 연결](#step-2-코딩-도구thonny-설치와-연결)
8. [Step 3. 첫 동작 확인 — LED 깜빡이기](#step-3-첫-동작-확인--led-깜빡이기)
9. [Step 4. 온도 값 읽어 보기](#step-4-온도-값-읽어-보기)
10. [Step 5. 값을 받을 서버를 내 컴퓨터에 띄우기](#step-5-값을-받을-서버를-내-컴퓨터에-띄우기)
11. [Step 6-B. Wi-Fi로 서버에 올리기 (Pico W)](#step-6-b-wi-fi로-서버에-올리기-pico-w)
12. [Step 6-A. USB 케이블로 올리기](#step-6-a-usb-케이블로-올리기)
13. [Step 7. 전원만 꽂으면 자동 실행되게 하기](#step-7-전원만-꽂으면-자동-실행되게-하기)
14. [문제 해결](#문제-해결)
15. [다음 단계](#다음-단계)

---

## 1. 최종 결과물 — 무엇을 만드나

```
[Pico W]  --Wi-Fi로 10초마다 온도 전송-->  [내 컴퓨터의 수신 서버]  -->  data.jsonl 파일에 저장
```

이 문서를 끝까지 따라 하면 다음이 됩니다.

- 피코가 자기 칩의 온도를 10초마다 측정한다.
- 그 값을 Wi-Fi(또는 USB)를 통해 내 컴퓨터로 보낸다.
- 내 컴퓨터가 값을 받아서 화면에 출력하고 `data.jsonl` 파일에 한 줄씩 쌓는다.

온도 센서는 피코 칩 안에 **이미 내장**되어 있어서 **부품을 따로 사지 않아도, 전선을 연결하지 않아도** 됩니다.
(나중에 다른 센서로 바꾸는 방법은 [다음 단계](#다음-단계) 참고.)

> 💡 "데이터를 올린다"를 이 문서에서는 **피코가 측정한 값을 컴퓨터/서버로 보내는 것**으로 정의합니다.
> 피코에 *프로그램 파일을 넣는 것*은 데이터 업로드가 아니라 "코드 설치"이며 Step 1·2·7에서 다룹니다.

## 2. 준비물

| 준비물 | 설명 |
|--------|------|
| **Raspberry Pi Pico W** (또는 Pico 2 W) | **W**가 붙은 모델이어야 Wi-Fi가 됩니다. 일반 Pico는 Wi-Fi가 없어서 USB 방식(A)만 가능합니다. |
| **데이터 전송 가능한 micro-USB 케이블** (Pico 2는 USB-C가 아니라 micro-USB 그대로입니다. 구매한 모델 포트를 확인하세요) | ⚠️ **충전 전용 케이블은 안 됩니다.** 컴퓨터가 피코를 못 찾으면 거의 케이블 문제입니다. |
| 컴퓨터 (macOS / Windows / Linux) | Python 3가 설치되어 있어야 합니다 (Step 5에서 사용). |
| 공유기 Wi-Fi (**2.4GHz**) | 피코 W는 5GHz Wi-Fi를 지원하지 않습니다. 컴퓨터와 피코가 **같은 공유기**에 연결되어야 합니다. |

**내 보드가 W인지 확인하는 법:** 보드 뒷면(또는 앞면) 글씨에 `Pico W`라고 적혀 있고, 보드 한쪽 끝에
작은 금속 덮개가 씌워진 Wi-Fi 칩이 보입니다. 일반 Pico에는 그 칩이 없습니다.

**Python 설치 확인:** 터미널(맥: 터미널 앱 / 윈도우: PowerShell)에서 아래를 실행해 버전이 나오면 됩니다.

```bash
python3 --version
```

윈도우에서는 `python --version`이 동작할 수 있습니다. 안 나오면 [python.org](https://www.python.org/downloads/)에서 설치하세요.

## 3. 꼭 알아야 할 용어

| 용어 | 쉬운 설명 |
|------|-----------|
| **Pico (피코)** | 손톱만 한 초소형 컴퓨터(마이크로컨트롤러) 보드. 윈도우/맥 같은 OS 없이 **프로그램 하나만** 실행합니다. |
| **펌웨어(Firmware)** | 보드 안에 심는 기본 소프트웨어. 여기서는 "피코가 Python을 알아듣게 해 주는 번역기(MicroPython)"를 말합니다. |
| **MicroPython** | 작은 보드용으로 줄여 만든 Python. 문법은 일반 Python과 거의 같습니다. |
| **BOOTSEL 버튼** | 피코 보드의 하얀 작은 버튼. **누른 채로 USB를 꽂으면** 펌웨어를 설치할 수 있는 모드가 됩니다. |
| **`.uf2` 파일** | 펌웨어 파일. 피코가 USB 드라이브처럼 보일 때 여기에 복사하면 설치됩니다. |
| **REPL** | 한 줄 입력하면 바로 실행 결과를 보여 주는 대화형 창. 피코와 대화하는 창이라고 생각하세요. |
| **`main.py`** | 피코가 **전원이 켜질 때 자동으로 실행**하는 파일 이름. 이 이름으로 저장하면 자동 실행됩니다. |
| **Thonny** | 초보자용 무료 Python 편집기. 피코에 파일 저장·실행을 버튼으로 할 수 있어서 이 문서의 기본 도구입니다. |
| **시리얼(Serial)** | USB로 글자를 주고받는 통신. 피코가 `print()` 하면 컴퓨터가 시리얼로 받아 볼 수 있습니다. |
| **JSON** | `{"temp_c": 24.5}` 처럼 데이터를 글자로 표현하는 형식. 서로 다른 프로그램끼리 데이터를 주고받을 때 씁니다. |
| **HTTP POST** | 웹 주소로 데이터를 "보내는" 방법. 이 문서에서 피코가 서버로 값을 보낼 때 씁니다. |
| **IP 주소** | 네트워크에서 컴퓨터의 "집 주소"(예: `192.168.0.10`). 피코가 서버를 찾아갈 때 필요합니다. |

## 4. 어떤 언어를 쓸까

**결론: MicroPython을 쓰세요.** (이 문서의 모든 예제도 MicroPython입니다.)

| 언어 | 이럴 때 | 장점 | 단점 |
|------|---------|------|------|
| **MicroPython** (추천) | 센서 값을 모아 서버로 보낼 때, 처음 시작할 때 | 읽기 쉬운 문법, 한 줄씩 바로 실행해 볼 수 있음, Wi-Fi·JSON 기능이 기본 제공 | C보다 느리고 메모리를 더 씀 |
| CircuitPython | 교육용, Adafruit 센서 부품을 많이 쓸 때 | USB 드라이브에 파일을 복사하면 끝 | Wi-Fi 예제가 MicroPython보다 적음 |
| C/C++ (Pico SDK) | 아주 빠른 측정, 정밀한 시간 제어, 제품 양산 | 최고 성능 | 개발 환경 구축이 어렵고 입문자에게 부담 |

"온도·습도를 10초마다 서버로 올린다" 정도는 MicroPython으로 충분합니다.
속도가 모자라는 문제가 실제로 생겼을 때만 C/C++를 고민하세요.

## 5. 어떤 방식으로 올릴까 (A / B)

| | **방식 B — Wi-Fi** (추천) | **방식 A — USB 케이블** |
|---|---|---|
| 필요한 보드 | **Pico W / Pico 2 W** | Pico, Pico W 모두 가능 |
| 흐름 | 피코 → (Wi-Fi) → 서버 | 피코 → (USB) → 컴퓨터 → 서버 |
| 장점 | 컴퓨터에 연결하지 않고 전원만 꽂아 두면 혼자 동작 | 설정이 단순하고 Wi-Fi가 필요 없음 |
| 단점 | Wi-Fi 설정·IP 확인이 필요 | 항상 USB로 컴퓨터와 연결되어 있어야 함, 컴퓨터에 읽는 프로그램을 따로 켜 둬야 함 |

보드가 W 모델이면 **방식 B**를 권장합니다. 일반 Pico이거나 Wi-Fi 설정이 막히면 **방식 A**로 하세요.
**Step 1~5는 두 방식 모두 공통**입니다.

---

## Step 1. 피코에 MicroPython 설치

피코는 처음에는 비어 있습니다. MicroPython 펌웨어를 **딱 한 번** 설치해야 합니다.

1. 내 보드에 맞는 펌웨어(`.uf2`)를 내려받습니다.
   - Pico W → <https://micropython.org/download/RPI_PICO_W/>
   - Pico 2 W → <https://micropython.org/download/RPI_PICO2_W/>
   - 일반 Pico → <https://micropython.org/download/RPI_PICO/>
   - 페이지 위쪽 **Releases**에서 가장 위(최신 안정 버전) `.uf2` 파일을 받으세요. `nightly`(개발 중)는 피하세요.
2. 피코를 컴퓨터에서 **뽑은 상태**로, 보드의 **BOOTSEL 흰색 버튼을 누른 채** USB 케이블을 컴퓨터에 꽂습니다.
3. 버튼을 놓으면 컴퓨터에 **`RPI-RP2`라는 USB 드라이브**가 나타납니다. (Pico 2는 `RP2350`)
4. 내려받은 `.uf2` 파일을 그 드라이브에 **드래그해서 복사**합니다.
5. 복사가 끝나면 드라이브가 **저절로 사라지고** 피코가 재부팅됩니다. 설치 완료입니다.

> 드라이브가 안 나타나면: BOOTSEL을 누른 상태로 꽂았는지, 데이터용 케이블인지 확인하세요.
> 드라이브가 사라졌는데 오류 창이 뜨지 않았다면 정상입니다.

## Step 2. 코딩 도구(Thonny) 설치와 연결

1. <https://thonny.org> 에서 내 OS용 Thonny를 설치합니다.
2. 피코를 USB로 컴퓨터에 꽂습니다. (이번에는 BOOTSEL 버튼을 **누르지 않습니다**.)
3. Thonny 실행 → 오른쪽 아래 인터프리터 표시를 클릭 → **MicroPython (Raspberry Pi Pico)** 선택.
   - 메뉴에서 하려면: *Tools(도구) → Options(옵션) → Interpreter(인터프리터)*
4. 아래쪽 **Shell(셸)** 창에 아래와 같은 글자가 나오면 연결 성공입니다.

   ```
   MicroPython v1.xx ... on ...; Raspberry Pi Pico W with RP2040
   Type "help()" for more information.
   >>>
   ```

5. Shell에 `print("hello")`를 입력하고 엔터 → `hello`가 나오면 피코와 대화가 되는 것입니다.

**Thonny 사용법 기본 4가지**

| 하고 싶은 것 | 방법 |
|--------------|------|
| 코드를 **저장하지 않고 한 번 실행** | 위쪽 편집 창에 코드 입력 → 초록색 ▶ 실행 버튼 |
| 실행 **중지** | 빨간색 ■ 중지 버튼 (또는 Shell에서 `Ctrl+C`) |
| 코드를 **피코에 저장** | *File(파일) → Save as(다른 이름으로 저장)* → **Raspberry Pi Pico** 선택 → 파일 이름 입력 |
| 피코 안의 파일 보기 | *View(보기) → Files(파일)* 체크 → 아래쪽 "Raspberry Pi Pico" 목록 |

> ⚠️ "Save as" 창에서 **"This computer(이 컴퓨터)"가 아니라 "Raspberry Pi Pico"** 를 골라야 피코에 저장됩니다.

## Step 3. 첫 동작 확인 — LED 깜빡이기

피코에는 작은 LED가 달려 있습니다. 아래 코드를 편집 창에 붙여넣고 ▶ 를 누르세요.
LED가 0.5초 간격으로 깜빡이면 보드·펌웨어·도구가 전부 정상입니다.

```python
from machine import Pin
import time

led = Pin("LED", Pin.OUT)   # 보드에 달린 LED. 일반 Pico/Pico W 모두 "LED"라는 이름으로 사용 가능

while True:
    led.toggle()            # 켜져 있으면 끄고, 꺼져 있으면 켠다
    time.sleep(0.5)         # 0.5초 대기
```

멈추려면 ■ 를 누릅니다.

## Step 4. 온도 값 읽어 보기

피코 칩 안에 있는 온도 센서를 읽습니다. 전선 연결은 필요 없습니다.

```python
from machine import ADC
import time

sensor = ADC(4)              # 4번 입력 = 칩 내장 온도 센서
CONVERT = 3.3 / 65535        # 센서가 주는 숫자(0~65535)를 전압(0~3.3V)으로 바꾸는 값

while True:
    voltage = sensor.read_u16() * CONVERT
    celsius = 27 - (voltage - 0.706) / 0.001721   # 데이터시트의 변환 공식
    print("온도:", round(celsius, 1), "도")
    time.sleep(1)
```

Shell에 `온도: 24.8 도` 같은 줄이 1초마다 출력되면 성공입니다. 손가락으로 칩을 잡으면 값이 올라갑니다.

> 참고: 이 값은 **방 온도가 아니라 피코 칩 자체의 온도**입니다. 실제 방 온도보다 몇 도 높게 나오는 게 정상이며,
> 이 문서에서는 "값을 올리는 연습용"으로만 사용합니다.

## Step 5. 값을 받을 서버를 내 컴퓨터에 띄우기

피코가 보낸 값을 받아 줄 프로그램이 필요합니다. 아래 코드는 **내 컴퓨터에서 실행하는** 아주 작은 서버입니다
(설치할 것 없이 Python만 있으면 됩니다).

**5-1. 파일 만들기** — 컴퓨터의 아무 폴더(예: 바탕화면의 `pico-test`)에 `server.py`로 저장:

```python
import json
import time
from http.server import BaseHTTPRequestHandler, HTTPServer


class Handler(BaseHTTPRequestHandler):
    def do_POST(self):
        if self.path != "/data":
            self.send_error(404)
            return

        length = int(self.headers.get("Content-Length", 0))
        try:
            body = json.loads(self.rfile.read(length))
        except json.JSONDecodeError:
            self.send_error(400, "JSON 형식이 아닙니다")
            return

        body["received_at"] = time.strftime("%Y-%m-%d %H:%M:%S")  # 받은 시각은 서버가 기록
        print("수신:", body)
        with open("data.jsonl", "a", encoding="utf-8") as f:     # 파일에 한 줄씩 누적 저장
            f.write(json.dumps(body, ensure_ascii=False) + "\n")

        self.send_response(204)   # "잘 받았고 돌려줄 내용은 없음"
        self.end_headers()


print("서버 시작: 8000번 포트에서 대기 중 (끄려면 Ctrl+C)")
HTTPServer(("0.0.0.0", 8000), Handler).serve_forever()
```

**5-2. 실행** — 터미널에서 그 폴더로 이동해 실행:

```bash
cd ~/Desktop/pico-test
python3 server.py
```

윈도우는 `python server.py`. "서버 시작..." 문구가 나오고 창이 **멈춘 것처럼 대기**하면 정상입니다.
이 창은 **닫지 말고 그대로 두세요** (닫으면 서버가 꺼집니다).

**5-3. 서버가 살아 있는지 확인** — **새 터미널 창**을 열어 아래를 실행:

```bash
curl -X POST http://localhost:8000/data -H 'Content-Type: application/json' -d '{"temp_c": 24.5}'
```

서버 창에 `수신: {'temp_c': 24.5, 'received_at': '...'}` 가 찍히면 성공입니다.

**5-4. 내 컴퓨터의 IP 주소 알아내기** (방식 B에서 필요) — 새 터미널에서:

| OS | 명령 |
|----|------|
| macOS (Wi-Fi) | `ipconfig getifaddr en0` |
| Windows | `ipconfig` → "IPv4 주소" 항목 |
| Linux | `hostname -I` |

`192.168.0.10`, `192.168.1.23` 처럼 생긴 값이 나옵니다. 이것을 메모해 두세요 (아래에서 `내_컴퓨터_IP`로 부릅니다).

> ⚠️ 피코에서 서버 주소로 **`localhost`나 `127.0.0.1`을 쓰면 안 됩니다.** 피코에게 localhost는
> "피코 자기 자신"이기 때문입니다. 반드시 위에서 확인한 **컴퓨터의 IP**를 쓰세요.
>
> ⚠️ 컴퓨터의 **방화벽**이 8000번 포트 접속을 막으면 피코가 연결하지 못합니다.
> 연결이 안 되면 방화벽에서 Python의 "들어오는 연결 허용"을 승인하세요 (맥/윈도우가 처음 실행 시 물어봅니다).

---

## Step 6-B. Wi-Fi로 서버에 올리기 (Pico W)

> 방식 A(USB)를 쓸 거라면 이 절은 건너뛰고 [Step 6-A](#step-6-a-usb-케이블로-올리기)로 가세요.

### 6-B-1. Wi-Fi 정보 파일 만들기

피코에 **`secrets.py`** 라는 파일을 만들어 Wi-Fi 이름·비밀번호를 적습니다. (Thonny에서 새 파일 → 아래 입력 →
*Save as → Raspberry Pi Pico* → 이름 `secrets.py`)

```python
SSID = "내 와이파이 이름"
PASSWORD = "내 와이파이 비밀번호"
```

> 🔒 비밀번호는 코드 본문(`main.py`)에 직접 적지 않고 이 파일로 분리합니다.
> 이 파일을 Git에 올리거나 남에게 공유하지 마세요. (이 저장소에는 `secrets.py`를 올리지 않습니다.)

### 6-B-2. 전송 프로그램 만들기

서버 주소의 `내_컴퓨터_IP` 부분만 Step 5-4에서 확인한 값으로 바꾸세요. `main.py`라는 이름으로 피코에 저장합니다.

```python
import time

import network
from machine import ADC

try:
    import requests            # 최신 펌웨어
except ImportError:
    import urequests as requests   # 구버전 펌웨어

from secrets import SSID, PASSWORD

SERVER = "http://내_컴퓨터_IP:8000/data"   # 예: "http://192.168.0.10:8000/data"
INTERVAL_SEC = 10                           # 전송 간격(초)

sensor = ADC(4)
CONVERT = 3.3 / 65535


def read_celsius():
    voltage = sensor.read_u16() * CONVERT
    return 27 - (voltage - 0.706) / 0.001721


def connect_wifi():
    wlan = network.WLAN(network.STA_IF)   # "공유기에 접속하는 모드"
    wlan.active(True)
    if not wlan.isconnected():
        wlan.connect(SSID, PASSWORD)
        for _ in range(20):               # 최대 20초 기다림
            if wlan.isconnected():
                break
            print("Wi-Fi 연결 중...")
            time.sleep(1)
    if not wlan.isconnected():
        raise RuntimeError("Wi-Fi 연결 실패: SSID/비밀번호/2.4GHz 여부를 확인하세요")
    print("연결됨. 피코 IP:", wlan.ifconfig()[0])
    return wlan


wlan = connect_wifi()

while True:
    if not wlan.isconnected():            # 중간에 끊겼으면 다시 연결
        wlan = connect_wifi()

    payload = {"temp_c": round(read_celsius(), 2)}
    try:
        res = requests.post(SERVER, json=payload)
        print("전송:", payload, "응답 코드:", res.status_code)
        res.close()                       # 반드시 닫아야 메모리가 새지 않음
    except OSError as e:
        print("전송 실패:", e)             # 서버가 꺼졌어도 멈추지 않고 다음에 재시도

    time.sleep(INTERVAL_SEC)
```

> `ImportError: no module named 'requests'` 가 나오면 (펌웨어에 따라 없을 수 있음) Wi-Fi 연결 상태에서
> Shell에 아래를 한 번 실행해 설치하세요.
>
> ```python
> import mip
> mip.install("requests")
> ```

### 6-B-3. 실행하고 확인하기

1. Step 5의 서버(`python3 server.py`)가 컴퓨터에서 **켜져 있는지** 확인합니다.
2. Thonny에서 `main.py`를 연 상태로 ▶ 를 누릅니다.
3. Shell에 다음과 같이 나오면 성공입니다.

   ```
   Wi-Fi 연결 중...
   연결됨. 피코 IP: 192.168.0.45
   전송: {'temp_c': 24.8} 응답 코드: 204
   ```

4. 서버를 켜 둔 창에도 `수신: {'temp_c': 24.8, 'received_at': '...'}` 가 10초마다 올라옵니다.
5. `server.py`가 있는 폴더의 **`data.jsonl`** 파일에 같은 내용이 한 줄씩 쌓입니다. 🎉

여기까지 되면 "피코 → 서버 데이터 업로드"는 끝났습니다. 다음은 전원만 꽂아도 동작하게 만드는 [Step 7](#step-7-전원만-꽂으면-자동-실행되게-하기)입니다.

---

## Step 6-A. USB 케이블로 올리기

Wi-Fi 없이, 피코를 USB로 컴퓨터에 꽂은 채 값을 올리는 방식입니다.
피코는 값을 `print()`로 **USB 시리얼에 내보내고**, 컴퓨터의 프로그램이 그걸 읽어 서버로 전달합니다.

### 6-A-1. 피코 쪽 — 값을 한 줄씩 출력

`main.py`로 피코에 저장합니다. (JSON을 한 줄에 하나씩 출력합니다.)

```python
import json
import time
from machine import ADC

sensor = ADC(4)
CONVERT = 3.3 / 65535

while True:
    voltage = sensor.read_u16() * CONVERT
    celsius = 27 - (voltage - 0.706) / 0.001721
    print(json.dumps({"temp_c": round(celsius, 2)}))
    time.sleep(1)
```

### 6-A-2. 컴퓨터 쪽 — 시리얼로 읽어 서버로 전달

먼저 시리얼 라이브러리를 설치합니다.

```bash
pip install pyserial
```

**피코의 포트 이름 찾기:**

| OS | 포트 이름 찾는 법 | 예시 |
|----|-------------------|------|
| macOS | 터미널에서 `ls /dev/tty.usbmodem*` | `/dev/tty.usbmodem1101` |
| Linux | `ls /dev/ttyACM*` | `/dev/ttyACM0` |
| Windows | 장치 관리자 → 포트(COM & LPT) | `COM3` |

`reader.py`로 저장합니다. `PORT` 값은 위에서 찾은 이름으로 바꾸세요.

```python
import json
import urllib.request

import serial  # pip install pyserial

PORT = "/dev/tty.usbmodem1101"      # ← 내 포트 이름으로 변경
SERVER = "http://localhost:8000/data"   # 같은 컴퓨터의 서버이므로 localhost 사용 가능

with serial.Serial(PORT, 115200, timeout=2) as ser:
    print("읽는 중... (끄려면 Ctrl+C)")
    while True:
        line = ser.readline().decode(errors="ignore").strip()
        if not line.startswith("{"):
            continue                 # JSON이 아닌 줄(안내 문구 등)은 무시
        req = urllib.request.Request(
            SERVER,
            data=line.encode(),
            headers={"Content-Type": "application/json"},
        )
        urllib.request.urlopen(req, timeout=5)
        print("전달:", line)
```

### 6-A-3. 실행

1. 터미널 ①: `python3 server.py` (Step 5)
2. 터미널 ②: `python3 reader.py`
3. 서버 창에 `수신: ...` 이 1초마다 올라오고 `data.jsonl`에 쌓이면 성공입니다.

> ⚠️ **포트는 한 번에 한 프로그램만 쓸 수 있습니다.** Thonny가 피코에 연결되어 있으면 `reader.py`가
> `Resource busy` / `Access denied` 오류를 냅니다. **Thonny를 완전히 종료**하고 `reader.py`를 실행하세요.
> (Thonny로 `main.py`를 저장한 뒤에는 Thonny를 닫고, 피코를 뽑았다 다시 꽂으면 `main.py`가 자동 실행됩니다.)

---

## Step 7. 전원만 꽂으면 자동 실행되게 하기

피코는 전원이 들어오면 **파일 이름이 `main.py`인 파일을 자동으로 실행**합니다.

1. Thonny에서 완성한 코드를 *File → Save as → Raspberry Pi Pico* → 이름을 정확히 **`main.py`** 로 저장.
   (Wi-Fi 방식이면 `secrets.py`도 피코에 같이 있어야 합니다.)
2. Thonny를 닫고, 피코를 USB에서 뽑았다가 **다시 꽂거나**(또는 USB 충전기/보조배터리에 연결),
   전원이 들어오면 자동으로 시작합니다.
3. Wi-Fi 방식이면 컴퓨터와 연결하지 않고 **어디서든 전원만** 공급하면 서버로 값이 올라갑니다
   (공유기 Wi-Fi가 닿고 서버 컴퓨터가 켜져 있다면).

**자동 실행을 멈추고 코드를 고치고 싶을 때:** 피코를 컴퓨터에 꽂고 Thonny에서 **■ 중지 버튼**(또는 Shell에서 `Ctrl+C`)을
누르면 실행이 멈추고 파일을 수정할 수 있습니다. `main.py`가 계속 도는 상태에서 저장이 안 될 때도 같은 방법을 쓰세요.

---

## 문제 해결

| 증상 | 원인 / 해결 |
|------|-------------|
| `RPI-RP2` 드라이브가 안 보임 | BOOTSEL을 **누른 채로** USB를 꽂았는지 확인. 충전 전용 케이블이면 다른 케이블로 교체. |
| Thonny에서 피코가 안 보임 / `Could not find a MicroPython device` | 케이블 교체, Thonny 인터프리터가 "MicroPython (Raspberry Pi Pico)"인지 확인. 그래도 안 되면 Step 1 펌웨어 재설치. |
| 저장하니 컴퓨터에 파일이 생기고 피코엔 없음 | Save as 창에서 "This computer"를 골랐음. **"Raspberry Pi Pico"** 로 다시 저장. |
| `Wi-Fi 연결 실패` | ① SSID/비밀번호 오타(대소문자 포함) ② **5GHz 전용 Wi-Fi**는 불가, 2.4GHz 사용 ③ 공유기의 게스트망/기업망(웹 로그인 필요한 망)은 불가 |
| `전송 실패: [Errno 113] ECONNABORTED` 또는 `[Errno 110] ETIMEDOUT` | 서버를 못 찾음. ① `server.py`가 실행 중인가 ② 서버 주소에 `localhost`가 아닌 **컴퓨터 IP**를 썼는가 ③ 컴퓨터와 피코가 **같은 공유기**인가 ④ 컴퓨터 **방화벽**이 8000번 포트를 막고 있지 않은가 |
| `ImportError: no module named 'requests'` | Wi-Fi 연결 후 Shell에서 `import mip; mip.install("requests")` |
| `ImportError: no module named 'secrets'` | `secrets.py`를 **피코 안에** 저장했는지 확인 (컴퓨터 폴더가 아님). |
| `reader.py`에서 `Resource busy` | Thonny 등 다른 프로그램이 포트를 잡고 있음. 모두 종료 후 재시도. |
| 서버에 `400 JSON 형식이 아닙니다` | 보낸 내용이 JSON이 아님. 예제 코드를 그대로 사용했는지 확인. |
| `main.py`를 수정했는데 반영이 안 됨 | 피코에 저장했는지(Save as → Raspberry Pi Pico) 확인 후 USB를 뽑았다 다시 꽂기. |
| 온도 값이 방 온도보다 높음 | 정상. 칩 자체 온도이며 몇 도 높게 나옵니다. |
| 한참 돌리다 멈춤 | 응답을 `close()` 하지 않으면 메모리가 새서 멈출 수 있음. 예제처럼 `res.close()` 유지. |

> 막히면 Thonny의 Shell 창에 출력된 **영어 오류 메시지 전체**를 복사해 검색하거나 물어보세요.
> 오류 메시지가 원인을 가장 정확히 알려 줍니다.

## 다음 단계

- **다른 센서 쓰기**: 온도·습도(DHT22), 거리, 가스 센서 등을 전선으로 연결하고 `read_celsius()` 부분만 해당 센서 읽는 코드로 바꾸면
  나머지(전송 부분)는 그대로 쓸 수 있습니다.
- **여러 대 구분**: 전송 내용에 `{"device_id": "pico-1", "temp_c": 24.8}` 처럼 장치 이름을 넣으세요.
- **인터넷(외부) 서버로 보내기**: 지금 서버는 내부망 전용·무인증입니다. 외부 서버로 보낼 때는 인증 키 추가와
  HTTPS(리버스 프록시) 구성이 꼭 필요합니다. 피코에서 직접 HTTPS를 호출하는 것은 메모리 부담이 크므로,
  내부망은 HTTP로 받고 서버 앞단(Caddy 등)이 HTTPS를 처리하는 구성을 권장합니다.
- **전송 실패 대비**: Wi-Fi가 끊길 때 값을 파일에 쌓았다가 복구 후 한꺼번에 보내기.
- **멈춤 자동 복구**: 무인 운영 시 `machine.WDT`(워치독)로 멈추면 자동 재부팅.
- **속도가 부족해지면**: 그때 C/C++ Pico SDK를 검토하세요.

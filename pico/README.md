# pico — 라즈베리파이 피코 데이터 업로드 가이드

라즈베리파이 피코(Pico)에서 센서 값 등 데이터를 읽어 **PC 또는 서버로 올리는 방법**을 정리한 문서입니다.

## 1. 언어 추천

| 언어 | 추천 상황 | 장점 | 단점 |
|------|-----------|------|------|
| **MicroPython** (기본 추천) | 센서 수집 → 서버 전송, 프로토타입, 학습 | 문법이 Python, REPL로 즉시 실행, Wi-Fi/HTTP/JSON 라이브러리 내장, 업로드·디버깅 쉬움 | C보다 느리고 메모리 사용 큼, 마이크로초 단위 타이밍에는 부적합 |
| CircuitPython | 교육용, Adafruit 센서 라이브러리를 많이 쓸 때 | USB 드라이브처럼 파일 복사로 배포, 라이브러리 풍부 | Pico W 네트워크 지원이 MicroPython보다 제한적, 커뮤니티 예제 분산 |
| C/C++ (Pico SDK) | 고속 샘플링, 정밀 타이밍, 저전력, 제품화 | 최고 성능·제어 | 빌드 환경 구성 필요, 개발 속도 느림 |

**결론: 데이터를 모아 서버로 올리는 용도라면 MicroPython을 쓴다.**
성능 한계(고속 ADC, PIO 정밀 제어 등)에 부딪힐 때만 C/C++로 넘어간다.
이 문서의 예제는 모두 MicroPython 기준입니다. PC 쪽 도구와 수신 서버는 Python으로 통일해 언어를 하나로 맞춥니다.

## 2. 연결 방식 선택

| 방식 | 보드 | 흐름 | 적합한 경우 |
|------|------|------|-------------|
| A. USB 시리얼 | Pico / Pico W / Pico 2 | Pico → (USB) → PC → 서버 | 유선 연결, Wi-Fi 없는 환경, 디버깅 |
| B. Wi-Fi HTTP | **Pico W / Pico 2 W** | Pico → (Wi-Fi) → 서버 | 단독 동작하는 센서 노드 (권장) |

일반 Pico(무선 없음)는 방식 A만 가능합니다. 방식 B는 반드시 **W 모델**이 필요합니다.

## 3. 사전 준비 (공통)

1. [micropython.org/download/RPI_PICO_W](https://micropython.org/download/RPI_PICO_W/)에서 보드에 맞는 `.uf2` 다운로드
   (Pico W는 `RPI_PICO_W`, Pico 2 W는 `RPI_PICO2_W`, 무선 없는 Pico는 `RPI_PICO`).
2. **BOOTSEL 버튼을 누른 채** USB 연결 → `RPI-RP2` 드라이브가 뜨면 `.uf2` 파일을 복사. 자동 재부팅되면 설치 완료.
3. PC에 `mpremote` 설치:

```bash
pip install mpremote
mpremote connect list     # 연결된 보드 확인
mpremote                  # REPL 접속 (종료: Ctrl+X)
```

## 4. 방식 A — USB 시리얼로 PC에 올리기

Pico는 읽은 값을 `print()`로 USB 시리얼에 내보내고, PC가 읽어서 파일 저장 또는 서버 전송을 합니다.

**Pico (`main.py`)** — 내장 온도 센서를 1초마다 JSON 한 줄로 출력:

```python
import json
import time
from machine import ADC

sensor = ADC(4)  # 내장 온도 센서
CONVERT = 3.3 / 65535

while True:
    voltage = sensor.read_u16() * CONVERT
    celsius = 27 - (voltage - 0.706) / 0.001721
    print(json.dumps({"temp_c": round(celsius, 2), "ts": time.time()}))
    time.sleep(1)
```

**PC (`reader.py`)** — 시리얼 수신 후 서버로 전송:

```python
import json
import urllib.request

import serial  # pip install pyserial

PORT = "/dev/tty.usbmodem1101"  # macOS 예시. Linux: /dev/ttyACM0, Windows: COM3
SERVER = "http://localhost:8000/data"

with serial.Serial(PORT, 115200, timeout=2) as ser:
    while True:
        line = ser.readline().decode().strip()
        if not line.startswith("{"):
            continue  # REPL 배너 등 JSON 아닌 줄은 무시
        req = urllib.request.Request(
            SERVER,
            data=line.encode(),
            headers={"Content-Type": "application/json"},
        )
        urllib.request.urlopen(req, timeout=5)
```

> 포트 이름은 `mpremote connect list` 또는 `ls /dev/tty.usbmodem*`로 확인합니다.
> `mpremote` REPL이나 Thonny가 포트를 점유 중이면 `reader.py`가 열리지 않으니 먼저 종료하세요.

## 5. 방식 B — Pico W가 Wi-Fi로 서버에 직접 올리기

**Pico W (`main.py`)**:

```python
import json
import time

import network
import requests  # MicroPython 최신 펌웨어 내장. 구버전은 import urequests as requests
from machine import ADC

from secrets import SSID, PASSWORD  # 아래 secrets.py 참고

SERVER = "http://192.168.0.10:8000/data"  # 서버의 사설 IP (Pico는 localhost 불가)

sensor = ADC(4)
CONVERT = 3.3 / 65535


def connect_wifi() -> network.WLAN:
    wlan = network.WLAN(network.STA_IF)
    wlan.active(True)
    wlan.connect(SSID, PASSWORD)
    for _ in range(20):
        if wlan.isconnected():
            return wlan
        time.sleep(1)
    raise RuntimeError("Wi-Fi 연결 실패")


def read_celsius() -> float:
    voltage = sensor.read_u16() * CONVERT
    return 27 - (voltage - 0.706) / 0.001721


wlan = connect_wifi()
while True:
    if not wlan.isconnected():
        wlan = connect_wifi()  # 끊기면 재연결
    payload = {"temp_c": round(read_celsius(), 2)}
    try:
        res = requests.post(SERVER, json=payload, timeout=5)
        res.close()  # 반드시 닫아야 소켓 누수가 없다
    except OSError as e:
        print("전송 실패:", e)  # 실패해도 루프는 계속
    time.sleep(10)
```

**`secrets.py`** — Wi-Fi 비밀번호는 코드와 분리하고 **절대 커밋하지 않습니다** (`.gitignore`에 등록).

```python
SSID = "내_와이파이"
PASSWORD = "비밀번호"
```

`secrets.py`는 `secrets.example.py`(값을 비운 템플릿)만 저장소에 두고, 실제 파일은 보드에만 둡니다.

### 보드에 파일 올리기

```bash
mpremote cp main.py :main.py        # 파일 복사 (:는 보드 쪽 경로)
mpremote cp secrets.py :secrets.py
mpremote ls                         # 보드 파일 목록
mpremote reset                      # 재부팅 → main.py 자동 실행
```

`main.py`는 전원이 들어오면 자동 실행됩니다. 개발 중 즉시 실행만 하려면 `mpremote run main.py`
(보드에 저장하지 않고 실행).

## 6. 수신 서버 예제 (테스트용)

방식 A·B 모두 아래 서버로 받을 수 있습니다. 외부 의존성 없는 표준 라이브러리 버전입니다.

```python
# server.py — python3 server.py
import json
from http.server import BaseHTTPRequestHandler, HTTPServer


class Handler(BaseHTTPRequestHandler):
    def do_POST(self) -> None:
        if self.path != "/data":
            self.send_error(404)
            return
        length = int(self.headers.get("Content-Length", 0))
        try:
            body = json.loads(self.rfile.read(length))
        except json.JSONDecodeError:
            self.send_error(400, "invalid json")
            return
        print("수신:", body)
        self.send_response(204)
        self.end_headers()


HTTPServer(("0.0.0.0", 8000), Handler).serve_forever()
```

동작 확인:

```bash
curl -X POST http://localhost:8000/data -H 'Content-Type: application/json' -d '{"temp_c": 24.5}'
```

실서비스에서는 인증(API 키/토큰), HTTPS, 입력 검증, 저장소(DB)를 추가해야 합니다.

## 7. 주의사항 · 문제 해결

- **Wi-Fi는 2.4GHz만 지원** (5GHz SSID 연결 불가).
- 서버 주소에 `localhost`를 쓰면 Pico 자신을 가리킵니다. 서버의 LAN IP를 사용하세요.
- HTTPS 호출은 메모리·인증서 부담이 큽니다. 내부망은 HTTP, 외부 전송은 리버스 프록시(Caddy 등) 뒤에서 받는 구성을 권장합니다.
- 전송 주기는 **10초 이상** 권장. 너무 잦으면 Wi-Fi 칩이 불안정해지고 전력도 늘어납니다.
- 메모리가 작으므로(RAM 264KB) 큰 응답을 통째로 읽지 말고, 응답은 항상 `close()` 합니다.
- 장시간 무인 운영이면 `machine.WDT`(워치독)를 켜서 멈춤 시 자동 재부팅하게 합니다.
- 포트가 안 보임: 데이터 전송용 USB 케이블인지 확인(충전 전용 케이블은 안 됨).
- `main.py` 수정이 안 먹힘: `mpremote reset` 또는 USB 재연결.
- 오류 로그가 필요하면 `mpremote`로 접속해 `Ctrl+D`(소프트 리셋)로 `main.py` 출력을 확인합니다.

## 8. 다음 단계

- 여러 센서/보드: 페이로드에 `device_id`를 넣어 구분.
- 전송 실패 보존: 로컬 파일에 쌓았다가 연결 복구 시 일괄 전송.
- 단방향 푸시 대신 구독이 필요하면 MQTT(`umqtt.simple`) 사용.
- 고속 샘플링이 필요해지면 C/C++ Pico SDK로 전환.

# pico — 라즈베리파이 피코 데이터 업로드

루트 [`../CLAUDE.md`](../CLAUDE.md)의 저장소 공통 규칙을 따른다. 이 문서는 pico 전용 규칙이다.

## 스택

- 보드: Raspberry Pi Pico W / Pico 2 W (무선 없는 Pico는 USB 시리얼 방식만)
- 펌웨어 언어: **MicroPython** (기본). 고속 샘플링 등 필요 시에만 C/C++ Pico SDK.
- PC·서버 도구: Python 3 (`mpremote`, `pyserial`)

## 규칙

- Wi-Fi SSID/비밀번호는 `secrets.py`에만 두고 **커밋 금지**(`.gitignore`). 저장소에는 `secrets.example.py`만 둔다.
- Pico 코드는 메모리가 작으므로 큰 문자열·응답을 통째로 다루지 않고, `requests` 응답은 항상 `close()`한다.
- 서버 주소는 `localhost` 대신 LAN IP를 쓴다.
- 코드 주석·문서는 한국어, 식별자는 영어.

## 검증 (로컬)

- 보드 필요: `mpremote connect list`, `mpremote run main.py`로 실기 동작 확인.
- 수신 서버: README 6절의 `server.py`를 실행한 뒤 `curl -X POST http://localhost:8000/data -H 'Content-Type: application/json' -d '{"temp_c": 24.5}'`가 204를 반환하는지 확인.
- CI/CD 없음. 위 검증을 로컬에서 마친 뒤 머지한다.

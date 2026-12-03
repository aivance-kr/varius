# Torrefactio (로스팅 기록 정리) 프로젝트 가이드

> 저장소 공통 규칙은 [`../CLAUDE.md`](../CLAUDE.md)에서 상속된다(PR 없이 직접 머지, CI/CD 없음·로컬 검증).
> 이 파일은 `Torrefactio/` 프로젝트 고유의 스택·규칙만 다룬다.
> Python 프로젝트이므로 전역 PHP 규칙은 적용하지 않는다.

## 프로젝트 개요

Artisan 로스팅 로그(`.alog`) 폴더를 읽어 로스팅 한 회를 한 행으로 정리하고, CSV 또는 Google 시트로 내보내는 CLI.
프로젝트명 *Torrefactio*는 라틴어로 "볶음·로스팅"이다.

- **원본 위치**: 사용자의 개인 네이버 MYBOX. MYBOX는 공개 API가 없으므로 **MacBook의 MYBOX 동기화 폴더**를
  로컬 경로로 읽는다. 클라우드 API로 직접 가져오는 방식은 쓰지 않는다.
- **로스터**: Kaldi Fortis, 온도 단위 ℃.
- **생두명·투입량은 파일명에서 뽑는다.** Artisan의 `beans`·`weight` 입력칸은 비워 두고 쓰기 때문이다.
  파일명이 규칙에 맞지 않을 때만 Artisan 값으로 대신한다.

## 파일명 규칙

`YY-MM-DD_HHMM-<생두명>[-]<그램>g[-<메모>].alog`

- `26-11-24_1516-아바케노2차-250g-대승이판매용.alog` → 생두 `아바케노2차`, 250g, 메모 `대승이판매용`
- `26-11-03_1014-아제레워시드259g.alog` → 그램 앞 `-` 생략도 허용
- macOS는 한글 파일명을 NFD로 돌려주므로 반드시 NFC로 정규화한다(`filename.py`).

## 구조

| 파일 | 역할 |
|---|---|
| `torrefactio/alog.py` | `.alog` 읽기. **`ast.literal_eval`만 사용**하고 `eval`은 절대 쓰지 않는다 |
| `torrefactio/filename.py` | 파일명 → 날짜·시각·생두·그램·메모 |
| `torrefactio/record.py` | `COLUMNS`(시트 열 순서)와 `.alog` → 행 변환, 폴더 탐색 |
| `torrefactio/output.py` | CSV 저장, Google 시트에 **파일명 기준 중복 없이** 이어 붙이기 |
| `torrefactio/cli.py` | 명령행 진입점 |

## 데이터 규칙

- `.alog`의 `computed` 값을 쓴다. 1차 크랙(`FCs_time`)을 찍지 않은 회차는 크랙·구간·DTR 열을 **빈칸**으로 둔다
  (1차 크랙이 없으면 메일라드·발현 구간의 경계가 정해지지 않기 때문이다).
- 날짜·시각은 Artisan의 `roastisodate`·`roasttime`이 우선, 없으면 파일명.
- 시트에는 `RAW`로 쓴다. `11:18` 같은 시간 문자열이 시각으로 바뀌지 않게 하기 위함이다.
- 열을 바꿀 때는 `COLUMNS`만 고치면 되지만, **이미 쓰인 시트의 열 순서와 어긋나므로** 새 탭을 쓰도록 안내한다.

## 보안·개인정보

- 저장소가 공개 저장소다. 실제 로스팅 기록 파일과 서비스 계정 JSON은 **커밋하지 않는다**(`.gitignore`에 `*.json`, `*.csv`).
  테스트는 필요한 키만 남긴 합성 데이터로 작성한다.

## 개발·검증 명령

```bash
cd Torrefactio
python3 -m unittest discover -s tests -t .          # 테스트 (표준 라이브러리만 필요)
python3 -m torrefactio <폴더>                          # 표준출력으로 CSV 미리보기
```

- Python 3.9 이상(macOS 기본 python3 포함)에서 돌아가야 한다. `match` 문, `X | Y` 타입 표기는 쓰지 않는다.
- 런타임 의존성은 없다. Google 시트 출력만 선택 의존성 `gspread`(`pip install -e '.[sheets]'`)를 쓴다.

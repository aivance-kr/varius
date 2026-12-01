# Torrefactio

Artisan 로스팅 로그(`.alog`)가 든 폴더를 읽어 **날짜·생두·투입량·로스팅 분석값**을 한 줄씩 표로 정리하고,
CSV 파일이나 Google 시트로 저장합니다.

## 뽑아내는 값

- **기본**: 날짜, 시각, 생두, 투입량(g), 메모, 로스터, 파일명, Artisan 로스팅·커핑 노트
- **이벤트**: 투입·터닝포인트·건조 종료(150℃)·1차 크랙·배출의 시간과 BT/ET, 총 로스팅 시간, 최고 ET, AUC
- **구간 분석**: 건조·메일라드·발현 구간 시간과 비율(DTR), 구간별 평균 RoR
- **곡선 분석**: 최대 RoR과 시점, 1차 크랙·배출 시점 RoR, 발현 중 온도 상승, RoR 크래시·플릭 여부,
  배출 버튼 지연 보정, 댐퍼·화력 조작 기록
- **종합 평가**: 위 값으로 만든 짧은 평가 문장(일반적인 기준이며 생두·로스터마다 다를 수 있음)

생두·투입량·메모는 파일명에서 읽습니다. 파일명은 다음처럼 짓습니다.

```
26-11-24_1516-아바케노2차-250g-대승이판매용.alog
26-11-03_1014-아제레워시드259g.alog
```

1차 크랙을 찍지 않은 로스팅은 크랙·구간·DTR 칸이 비어 있습니다.

## 설치 (macOS)

```bash
cd Torrefactio
python3 -m venv .venv && source .venv/bin/activate
pip install -e '.[sheets]'     # Google 시트까지 쓸 때. CSV만 쓰면 pip install -e .
```

## 사용법

네이버 MYBOX 앱으로 로스팅 기록 폴더를 맥북에 동기화한 뒤, 그 폴더 경로를 넘깁니다.
MYBOX가 "온라인 전용"으로 두는 파일은 읽을 때 내려받으므로 처음 한 번은 느릴 수 있습니다.

```bash
# 미리보기 (화면에 CSV 출력)
torrefactio ~/MYBOX/로스팅기록

# CSV로 저장
torrefactio ~/MYBOX/로스팅기록 --csv ~/Desktop/로스팅기록.csv

# Google 시트에 새 기록만 추가 (같은 파일명은 다시 넣지 않음)
torrefactio ~/MYBOX/로스팅기록 \
  --sheet "https://docs.google.com/spreadsheets/d/..." \
  --credentials ~/.config/torrefactio/service-account.json
```

매번 경로를 쓰기 번거로우면 환경변수로 지정합니다.

```bash
export TORREFACTIO_DIR=~/MYBOX/로스팅기록
export TORREFACTIO_SHEET="https://docs.google.com/spreadsheets/d/..."
export TORREFACTIO_CREDENTIALS=~/.config/torrefactio/service-account.json
torrefactio
```

## Google 시트 준비 (처음 한 번)

1. Google Cloud 콘솔에서 프로젝트를 만들고 **Google Sheets API**를 켭니다.
2. 서비스 계정을 만들고 JSON 키를 내려받아 저장소 밖(예: `~/.config/torrefactio/`)에 둡니다.
3. 기록을 넣을 스프레드시트를 만들고, 서비스 계정 이메일(`...@...iam.gserviceaccount.com`)에 **편집자**로 공유합니다.
4. 기본으로 `로스팅기록` 탭에 씁니다(없으면 만듭니다). 다른 탭은 `--worksheet 이름`으로 지정합니다.

## 테스트

```bash
python3 -m unittest discover -s tests -t .
```

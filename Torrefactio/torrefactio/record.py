"""`.alog` 한 개를 시트 한 행으로 바꾼다."""

from __future__ import annotations

import unicodedata
from pathlib import Path
from typing import Any, Optional

from .alog import load_alog
from .analysis import analyze, assess
from .filename import parse_filename

COLUMNS = [
    "날짜",
    "시각",
    "생두",
    "투입량(g)",
    "메모",
    "투입 BT(℃)",
    "투입 ET(℃)",
    "터닝포인트 시간",
    "터닝포인트 BT(℃)",
    "건조 종료 시간",
    "1차 크랙 시간",
    "1차 크랙 BT(℃)",
    "배출 시간",
    "배출 BT(℃)",
    "배출 ET(℃)",
    "총 로스팅 시간",
    "건조 구간",
    "건조 비율(%)",
    "메일라드 구간",
    "메일라드 비율(%)",
    "발현 구간",
    "발현 비율(DTR %)",
    "건조 평균 RoR(℃/분)",
    "메일라드 평균 RoR(℃/분)",
    "발현 평균 RoR(℃/분)",
    "최대 RoR(℃/분)",
    "최대 RoR 시점",
    "1차 크랙 RoR(℃/분)",
    "배출 RoR(℃/분)",
    "발현 온도 상승(℃)",
    "RoR 크래시",
    "RoR 플릭",
    "최고 ET(℃)",
    "AUC",
    "조작 기록",
    "종합 평가",
    "로스팅 노트",
    "커핑 노트",
    "로스터",
    "파일명",
]

KEY_COLUMN = "파일명"


def _num(value: Any) -> Optional[float]:
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        return None
    return float(value)


def _positive(value: Any) -> Optional[float]:
    n = _num(value)
    return n if n is not None and n > 0 else None


def mmss(seconds: Optional[float]) -> str:
    if seconds is None:
        return ""
    total = int(round(seconds))
    return f"{total // 60}:{total % 60:02d}"


def _temp(value: Any) -> Any:
    n = _num(value)
    return "" if n is None or n <= 0 else round(n, 1)


def _r1(value: Optional[float]) -> Any:
    return "" if value is None else round(value, 1)


def _pct(part: Optional[float], whole: Optional[float]) -> Any:
    return round(part / whole * 100, 1) if part is not None and whole else ""


def build_row(data: dict[str, Any], filename: str) -> dict[str, Any]:
    """파싱된 `.alog` dict와 파일명으로 COLUMNS 순서의 행을 만든다."""
    filename = unicodedata.normalize("NFC", filename)
    info = parse_filename(Path(filename).stem)
    c = data.get("computed") or {}
    if not isinstance(c, dict):
        c = {}
    a = analyze(data)

    # 날짜·시각은 Artisan 기록값이 우선, 없으면 파일명.
    date = data.get("roastisodate") or info.date or ""
    roasttime = str(data.get("roasttime") or "")
    time = roasttime[:5] if len(roasttime) >= 5 else (info.time or "")

    # 생두·투입량은 파일명이 우선(Artisan 입력칸을 비워 두고 쓰는 경우가 많음), 없으면 Artisan 값.
    bean = info.bean or str(data.get("beans") or "").strip()
    grams = info.grams
    if grams is None:
        weight = data.get("weight")
        if isinstance(weight, (list, tuple)) and weight:
            w = _positive(weight[0])
            unit = str(weight[2]).lower() if len(weight) > 2 else "g"
            if w is not None:
                grams = w * 1000 if unit == "kg" else w

    # 시점 값은 곡선 분석값이 우선(배출 지연 보정 포함), 곡선이 없으면 Artisan computed.
    fcs = a.fc_time if a.fc_time is not None else _positive(c.get("FCs_time"))
    drop = a.drop_time if a.drop_time is not None else (_positive(c.get("DROP_time")) or _positive(c.get("totaltime")))
    dev = a.dev_time if a.dev_time is not None else (drop - fcs if fcs and drop and drop > fcs else None)
    drop_bt = a.drop_bt if a.drop_bt is not None else _num(c.get("DROP_BT"))
    drop_et = a.drop_et if a.drop_et is not None else _num(c.get("DROP_ET"))

    return {
        "날짜": date,
        "시각": time,
        "생두": bean,
        "투입량(g)": "" if grams is None else (int(grams) if grams.is_integer() else grams),
        "메모": info.memo,
        "투입 BT(℃)": _temp(c.get("CHARGE_BT")),
        "투입 ET(℃)": _temp(c.get("CHARGE_ET")),
        "터닝포인트 시간": mmss(_positive(c.get("TP_time"))),
        "터닝포인트 BT(℃)": _temp(c.get("TP_BT")),
        "건조 종료 시간": mmss(a.dry_end_time),
        "1차 크랙 시간": mmss(fcs),
        "1차 크랙 BT(℃)": _temp(c.get("FCs_BT")) if fcs else "",
        "배출 시간": mmss(drop),
        "배출 BT(℃)": _temp(drop_bt),
        "배출 ET(℃)": _temp(drop_et),
        "총 로스팅 시간": mmss(drop),
        "건조 구간": mmss(a.dry_time),
        "건조 비율(%)": _pct(a.dry_time, drop),
        "메일라드 구간": mmss(a.maillard_time),
        "메일라드 비율(%)": _pct(a.maillard_time, drop),
        "발현 구간": mmss(dev),
        "발현 비율(DTR %)": _pct(dev, drop),
        "건조 평균 RoR(℃/분)": _r1(a.dry_ror),
        "메일라드 평균 RoR(℃/분)": _r1(a.maillard_ror),
        "발현 평균 RoR(℃/분)": _r1(a.dev_ror),
        "최대 RoR(℃/분)": _r1(a.max_ror),
        "최대 RoR 시점": mmss(a.max_ror_time),
        "1차 크랙 RoR(℃/분)": _r1(a.fc_ror),
        "배출 RoR(℃/분)": _r1(a.drop_ror),
        "발현 온도 상승(℃)": _r1(a.dev_rise),
        "RoR 크래시": "예" if a.crash else "",
        "RoR 플릭": "예" if a.flick else "",
        "최고 ET(℃)": _temp(c.get("MET")),
        "AUC": int(c["AUC"]) if _num(c.get("AUC")) is not None else "",
        "조작 기록": ", ".join(a.events),
        "종합 평가": " ".join(assess(a)),
        "로스팅 노트": str(data.get("roastingnotes") or "").strip(),
        "커핑 노트": str(data.get("cuppingnotes") or "").strip(),
        "로스터": str(data.get("roastertype") or ""),
        "파일명": filename,
    }


def record_from_file(path: Path) -> dict[str, Any]:
    return build_row(load_alog(path), path.name)


def find_alogs(folder: Path) -> list[Path]:
    """폴더 아래(하위 폴더 포함)의 `.alog` 파일을 이름순으로 돌려준다. 숨김 파일은 건너뛴다."""
    files = [
        p
        for p in folder.rglob("*")
        if p.is_file() and p.suffix.lower() == ".alog" and not any(part.startswith(".") for part in p.relative_to(folder).parts)
    ]
    return sorted(files, key=lambda p: unicodedata.normalize("NFC", p.name))

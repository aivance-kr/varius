"""`.alog` 한 개를 시트 한 행으로 바꾼다."""

from __future__ import annotations

import unicodedata
from pathlib import Path
from typing import Any, Optional

from .alog import load_alog
from .filename import parse_filename

COLUMNS = [
    "날짜",
    "시각",
    "생두",
    "투입량(g)",
    "메모",
    "투입 온도(℃)",
    "터닝포인트 시간",
    "터닝포인트 온도(℃)",
    "1차 크랙 시간",
    "1차 크랙 온도(℃)",
    "배출 시간",
    "배출 온도(℃)",
    "총 로스팅 시간",
    "건조 구간",
    "메일라드 구간",
    "발현 구간",
    "발현 비율(DTR %)",
    "AUC",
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


def build_row(data: dict[str, Any], filename: str) -> dict[str, Any]:
    """파싱된 `.alog` dict와 파일명으로 COLUMNS 순서의 행을 만든다."""
    filename = unicodedata.normalize("NFC", filename)
    info = parse_filename(Path(filename).stem)
    c = data.get("computed") or {}
    if not isinstance(c, dict):
        c = {}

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

    fcs = _positive(c.get("FCs_time"))
    drop = _positive(c.get("DROP_time")) or _positive(c.get("totaltime"))
    dtr = round((drop - fcs) / drop * 100, 1) if fcs and drop and drop > fcs else ""

    row = {
        "날짜": date,
        "시각": time,
        "생두": bean,
        "투입량(g)": "" if grams is None else (int(grams) if grams.is_integer() else grams),
        "메모": info.memo,
        "투입 온도(℃)": _temp(c.get("CHARGE_BT")),
        "터닝포인트 시간": mmss(_positive(c.get("TP_time"))),
        "터닝포인트 온도(℃)": _temp(c.get("TP_BT")),
        "1차 크랙 시간": mmss(fcs),
        "1차 크랙 온도(℃)": _temp(c.get("FCs_BT")) if fcs else "",
        "배출 시간": mmss(drop),
        "배출 온도(℃)": _temp(c.get("DROP_BT")),
        "총 로스팅 시간": mmss(_positive(c.get("totaltime")) or drop),
        "건조 구간": mmss(_positive(c.get("dryphasetime"))) if fcs else "",
        "메일라드 구간": mmss(_positive(c.get("midphasetime"))) if fcs else "",
        "발현 구간": mmss(_positive(c.get("finishphasetime"))) if fcs else "",
        "발현 비율(DTR %)": dtr,
        "AUC": int(c["AUC"]) if _num(c.get("AUC")) is not None else "",
        "로스터": str(data.get("roastertype") or ""),
        "파일명": filename,
    }
    return row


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

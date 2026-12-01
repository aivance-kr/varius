"""로스팅 파일명 해석.

규칙: `YY-MM-DD_HHMM-<생두명>[-]<그램>g[-<메모>].alog`
  예) `26-11-24_1516-아바케노2차-250g-대승이판매용.alog`
      `26-11-03_1014-아제레워시드259g.alog`   (그램 앞 `-` 생략)
"""

from __future__ import annotations

import re
import unicodedata
from dataclasses import dataclass
from typing import Optional

_PREFIX = re.compile(r"^(\d{2})-(\d{2})-(\d{2})_(\d{2})(\d{2})-(.+)$")
_BODY = re.compile(r"^(?P<bean>.*?)-?(?P<grams>\d+(?:\.\d+)?)\s*g(?:-(?P<memo>.*))?$", re.IGNORECASE)


@dataclass(frozen=True)
class FilenameInfo:
    date: Optional[str]  # YYYY-MM-DD
    time: Optional[str]  # HH:MM
    bean: str
    grams: Optional[float]
    memo: str


def parse_filename(stem: str) -> FilenameInfo:
    """확장자를 뗀 파일명을 해석한다. 규칙에 맞지 않는 부분은 비워 둔다."""
    # macOS 파일시스템은 한글 파일명을 NFD(자모 분리)로 돌려주므로 NFC로 합친다.
    stem = unicodedata.normalize("NFC", stem).strip()

    date = time = None
    rest = stem
    m = _PREFIX.match(stem)
    if m:
        yy, mo, dd, hh, mi, rest = m.groups()
        date = f"20{yy}-{mo}-{dd}"
        time = f"{hh}:{mi}"

    b = _BODY.match(rest)
    if b:
        grams = float(b.group("grams"))
        bean = b.group("bean").strip(" -_")
        memo = (b.group("memo") or "").strip(" -_")
        return FilenameInfo(date, time, bean, grams, memo)
    return FilenameInfo(date, time, rest.strip(" -_"), None, "")

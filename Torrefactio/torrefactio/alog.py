"""Artisan `.alog` 파일 읽기.

`.alog`는 Python dict 리터럴(repr) 텍스트다. `ast.literal_eval`로만 읽고 `eval`은 쓰지 않는다.
"""

from __future__ import annotations

import ast
from pathlib import Path
from typing import Any


class AlogError(ValueError):
    """`.alog` 파일을 dict로 읽을 수 없을 때."""


def load_alog(path: Path) -> dict[str, Any]:
    raw = path.read_bytes()
    try:
        text = raw.decode("utf-8")
    except UnicodeDecodeError:
        text = raw.decode("latin-1")
    try:
        data = ast.literal_eval(text)
    except (ValueError, SyntaxError, MemoryError, RecursionError) as exc:
        raise AlogError(f"{path.name}: Artisan 로그 형식이 아닙니다 ({exc.__class__.__name__})") from exc
    if not isinstance(data, dict):
        raise AlogError(f"{path.name}: 최상위 값이 dict가 아닙니다")
    return data

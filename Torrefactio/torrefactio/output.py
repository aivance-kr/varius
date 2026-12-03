"""CSV·Google 시트 출력."""

from __future__ import annotations

import csv
from pathlib import Path
from typing import Any, Iterable, Protocol, TextIO

from .record import COLUMNS, KEY_COLUMN


def write_csv_stream(rows: Iterable[dict[str, Any]], f: TextIO) -> int:
    writer = csv.DictWriter(f, fieldnames=COLUMNS)
    writer.writeheader()
    count = 0
    for row in rows:
        writer.writerow(row)
        count += 1
    return count


def write_csv(rows: Iterable[dict[str, Any]], path: Path) -> int:
    # utf-8-sig: 엑셀·Numbers에서 열어도 한글이 깨지지 않게 BOM을 붙인다.
    with path.open("w", newline="", encoding="utf-8-sig") as f:
        return write_csv_stream(rows, f)


class Worksheet(Protocol):
    def get_all_values(self) -> list[list[str]]: ...

    def append_rows(self, values: list[list[Any]], value_input_option: str = ...) -> Any: ...


def append_new_rows(ws: Worksheet, rows: Iterable[dict[str, Any]]) -> int:
    """시트에 없는 파일명의 행만 이어 붙인다. 빈 시트면 머리글부터 쓴다. 추가한 행 수를 돌려준다."""
    existing = ws.get_all_values()
    to_write: list[list[Any]] = []
    if not existing or not any(cell.strip() for cell in existing[0]):
        to_write.append(list(COLUMNS))
        seen: set[str] = set()
    else:
        header = existing[0]
        if KEY_COLUMN not in header:
            raise ValueError(f"시트 첫 행에 '{KEY_COLUMN}' 열이 없습니다. 빈 시트나 이 도구가 만든 시트를 지정하세요.")
        idx = header.index(KEY_COLUMN)
        seen = {r[idx] for r in existing[1:] if len(r) > idx and r[idx]}

    added = 0
    for row in rows:
        key = row[KEY_COLUMN]
        if key in seen:
            continue
        seen.add(key)
        to_write.append([row[c] for c in COLUMNS])
        added += 1
    if to_write:
        # RAW: "11:18" 같은 문자열을 시각으로 바꾸지 않고, 수식으로도 해석하지 않는다.
        ws.append_rows(to_write, value_input_option="RAW")
    return added


def open_worksheet(credentials: Path, spreadsheet: str, worksheet: str) -> Worksheet:
    """서비스 계정으로 시트를 연다. 탭이 없으면 만든다. `spreadsheet`는 ID 또는 URL."""
    try:
        import gspread
    except ImportError as exc:  # pragma: no cover - 선택 의존성
        raise SystemExit("Google 시트 출력에는 gspread가 필요합니다: pip install -e '.[sheets]'") from exc

    client = gspread.service_account(filename=str(credentials))
    book = client.open_by_url(spreadsheet) if spreadsheet.startswith("http") else client.open_by_key(spreadsheet)
    try:
        return book.worksheet(worksheet)
    except gspread.WorksheetNotFound:
        return book.add_worksheet(title=worksheet, rows=1000, cols=len(COLUMNS))

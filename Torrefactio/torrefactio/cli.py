"""명령행 진입점: `python -m torrefactio <폴더> [--csv 파일] [--sheet ID]`."""

from __future__ import annotations

import argparse
import os
import sys
from pathlib import Path
from typing import Optional, Sequence

from .alog import AlogError
from .output import append_new_rows, open_worksheet, write_csv, write_csv_stream
from .record import find_alogs, record_from_file

ENV_DIR = "TORREFACTIO_DIR"
ENV_SHEET = "TORREFACTIO_SHEET"
ENV_CREDENTIALS = "TORREFACTIO_CREDENTIALS"


def build_parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(
        prog="torrefactio",
        description="Artisan 로스팅 로그(.alog) 폴더를 읽어 CSV 또는 Google 시트로 정리한다.",
    )
    p.add_argument("folder", nargs="?", help=f".alog 폴더 (생략 시 환경변수 {ENV_DIR})")
    p.add_argument("--csv", type=Path, help="CSV로 저장할 경로")
    p.add_argument("--sheet", help=f"Google 스프레드시트 ID 또는 URL (생략 시 환경변수 {ENV_SHEET})")
    p.add_argument("--worksheet", default="로스팅기록", help="시트 탭 이름 (기본: 로스팅기록)")
    p.add_argument("--credentials", type=Path, help=f"서비스 계정 JSON 경로 (생략 시 환경변수 {ENV_CREDENTIALS})")
    return p


def main(argv: Optional[Sequence[str]] = None) -> int:
    args = build_parser().parse_args(argv)
    folder_arg = args.folder or os.environ.get(ENV_DIR)
    if not folder_arg:
        print(f"폴더를 인자로 주거나 {ENV_DIR} 환경변수를 지정하세요.", file=sys.stderr)
        return 2
    folder = Path(folder_arg).expanduser()
    if not folder.is_dir():
        print(f"폴더가 없습니다: {folder}", file=sys.stderr)
        return 2

    sheet = args.sheet or os.environ.get(ENV_SHEET)
    rows, failed = [], 0
    for path in find_alogs(folder):
        try:
            rows.append(record_from_file(path))
        except (AlogError, OSError) as exc:
            failed += 1
            print(f"건너뜀: {exc}", file=sys.stderr)
    print(f".alog {len(rows)}개 읽음" + (f", {failed}개 실패" if failed else ""), file=sys.stderr)

    if args.csv:
        write_csv(rows, args.csv.expanduser())
        print(f"CSV 저장: {args.csv}", file=sys.stderr)
    if sheet:
        cred = args.credentials or (Path(os.environ[ENV_CREDENTIALS]) if os.environ.get(ENV_CREDENTIALS) else None)
        if not cred:
            print(f"--credentials 또는 {ENV_CREDENTIALS}로 서비스 계정 JSON을 지정하세요.", file=sys.stderr)
            return 2
        ws = open_worksheet(cred.expanduser(), sheet, args.worksheet)
        added = append_new_rows(ws, rows)
        print(f"시트에 새 기록 {added}개 추가", file=sys.stderr)
    if not args.csv and not sheet:
        write_csv_stream(rows, sys.stdout)
    return 1 if failed and not rows else 0

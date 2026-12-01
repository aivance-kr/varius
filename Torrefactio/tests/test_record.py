import io
import tempfile
import unittest
from pathlib import Path

from torrefactio.alog import AlogError, load_alog
from torrefactio.cli import main
from torrefactio.output import append_new_rows, write_csv_stream
from torrefactio.record import COLUMNS, build_row, find_alogs

# 실제 Artisan 로그의 필요한 키만 남긴 합성 데이터(실제 기록 파일은 커밋하지 않는다).
WITH_FC = {
    "roastisodate": "2026-11-24",
    "roasttime": "15:16:04",
    "beans": "",
    "weight": [0.0, 0, "g"],
    "roastertype": "Kaldi Fortis",
    "computed": {
        "CHARGE_BT": 149.9,
        "TP_time": 48.0,
        "TP_BT": 58.5,
        "FCs_time": 678.0,
        "FCs_BT": 194.8,
        "DROP_time": 814.0,
        "DROP_BT": 207.0,
        "totaltime": 814.0,
        "dryphasetime": 186.0,
        "midphasetime": 492.0,
        "finishphasetime": 136.0,
        "AUC": 1182,
    },
}
NO_FC = {
    "roastisodate": "2026-11-03",
    "roasttime": "10:14:07",
    "beans": "",
    "weight": [0.0, 0, "g"],
    "roastertype": "Kaldi Fortis",
    "computed": {"CHARGE_BT": 171.1, "TP_time": 48.0, "TP_BT": 66.4, "DROP_time": 454.0, "DROP_BT": 184.2, "AUC": 584},
}


class BuildRowTest(unittest.TestCase):
    def test_roast_with_first_crack(self):
        row = build_row(WITH_FC, "26-11-24_1516-아바케노2차-250g-대승이판매용.alog")
        self.assertEqual(list(row), COLUMNS)
        self.assertEqual(row["날짜"], "2026-11-24")
        self.assertEqual(row["시각"], "15:16")
        self.assertEqual(row["생두"], "아바케노2차")
        self.assertEqual(row["투입량(g)"], 250)
        self.assertEqual(row["메모"], "대승이판매용")
        self.assertEqual(row["투입 BT(℃)"], 149.9)
        self.assertEqual(row["터닝포인트 시간"], "0:48")
        self.assertEqual(row["1차 크랙 시간"], "11:18")
        self.assertEqual(row["1차 크랙 BT(℃)"], 194.8)
        self.assertEqual(row["배출 시간"], "13:34")
        self.assertEqual(row["배출 BT(℃)"], 207.0)
        self.assertEqual(row["총 로스팅 시간"], "13:34")
        self.assertEqual(row["발현 구간"], "2:16")
        self.assertEqual(row["건조 구간"], "")  # 곡선이 없으면 구간을 나누지 않는다
        self.assertEqual(row["발현 비율(DTR %)"], 16.7)
        self.assertEqual(row["AUC"], 1182)

    def test_roast_without_first_crack_leaves_crack_columns_blank(self):
        row = build_row(NO_FC, "26-11-03_1014-아제레워시드259g.alog")
        self.assertEqual(row["생두"], "아제레워시드")
        self.assertEqual(row["투입량(g)"], 259)
        self.assertEqual(row["1차 크랙 시간"], "")
        self.assertEqual(row["1차 크랙 BT(℃)"], "")
        self.assertEqual(row["발현 비율(DTR %)"], "")
        self.assertEqual(row["배출 시간"], "7:34")
        self.assertEqual(row["총 로스팅 시간"], "7:34")

    def test_falls_back_to_artisan_fields_when_filename_has_no_grams(self):
        data = dict(NO_FC, beans="케냐 AA", weight=[0.3, 0.26, "Kg"])
        row = build_row(data, "로스팅-그래프.alog")
        self.assertEqual(row["생두"], "로스팅-그래프")  # 파일명이 우선
        self.assertEqual(row["투입량(g)"], 300)


class FilesTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self.tmp.name)
        (self.dir / "2026-11").mkdir()
        (self.dir / "2026-11" / "26-11-24_1516-아바케노2차-250g-대승이판매용.alog").write_text(repr(WITH_FC), encoding="utf-8")
        (self.dir / "26-11-03_1014-아제레워시드259g.alog").write_text(repr(NO_FC), encoding="utf-8")
        (self.dir / ".hidden.alog").write_text(repr(NO_FC), encoding="utf-8")
        (self.dir / "broken.alog").write_text("__import__('os')", encoding="utf-8")

    def tearDown(self):
        self.tmp.cleanup()

    def test_find_alogs_recurses_and_skips_hidden(self):
        names = [p.name for p in find_alogs(self.dir)]
        self.assertEqual(len(names), 3)
        self.assertNotIn(".hidden.alog", names)

    def test_load_alog_refuses_code(self):
        with self.assertRaises(AlogError):
            load_alog(self.dir / "broken.alog")

    def test_cli_writes_csv_and_skips_broken(self):
        out = self.dir / "out.csv"
        code = main([str(self.dir), "--csv", str(out)])
        self.assertEqual(code, 0)
        text = out.read_text(encoding="utf-8-sig")
        self.assertTrue(text.startswith("날짜,시각,생두"))
        self.assertIn("아바케노2차", text)
        self.assertEqual(len(text.strip().splitlines()), 3)


class FakeWorksheet:
    def __init__(self, values=None):
        self.values = values or []

    def get_all_values(self):
        return [list(r) for r in self.values]

    def append_rows(self, values, value_input_option="RAW"):
        assert value_input_option == "RAW"
        self.values.extend(values)


class SheetTest(unittest.TestCase):
    def test_writes_header_then_appends_only_new_files(self):
        ws = FakeWorksheet()
        a = build_row(WITH_FC, "a-250g.alog")
        b = build_row(NO_FC, "b-259g.alog")
        self.assertEqual(append_new_rows(ws, [a]), 1)
        self.assertEqual(ws.values[0], COLUMNS)
        self.assertEqual(append_new_rows(ws, [a, b]), 1)
        self.assertEqual(len(ws.values), 3)

    def test_rejects_foreign_sheet(self):
        with self.assertRaises(ValueError):
            append_new_rows(FakeWorksheet([["이름", "값"]]), [build_row(NO_FC, "x.alog")])

    def test_csv_stream(self):
        buf = io.StringIO()
        self.assertEqual(write_csv_stream([build_row(NO_FC, "x.alog")], buf), 1)


if __name__ == "__main__":
    unittest.main()

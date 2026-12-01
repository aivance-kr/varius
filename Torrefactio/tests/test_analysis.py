import unittest

from torrefactio.analysis import analyze, assess
from torrefactio.record import build_row


def make_curve(late_drop_seconds=0, crash=False):
    """2초 간격 합성 곡선. 0초 투입(BT 200) → 60초 TP(80) → RoR 20 / 12 / 6(크래시면 1) ℃/분."""
    t, bt = [], []
    sec = 0
    while sec <= 720:
        if sec <= 60:
            v = 200 - 120 * sec / 60
        elif sec <= 300:
            v = 80 + 20 * (sec - 60) / 60
        elif sec <= 540:
            v = 160 + 12 * (sec - 300) / 60
        else:
            v = 208 + (1 if crash else 6) * (sec - 540) / 60
        t.append(float(sec))
        bt.append(round(v, 2))
        sec += 2
    drop_i = len(t) - 1
    for k in range(1, late_drop_seconds // 2 + 1):
        t.append(720.0 + 2 * k)
        bt.append(bt[drop_i] - 0.5 * k)
    drop_i = len(t) - 1
    fc_i = t.index(540.0)
    return {
        "timex": t,
        "temp1": [150.0] * len(t),
        "temp2": bt,
        "timeindex": [0, 0, fc_i, 0, 0, 0, drop_i, 0],
        "specialevents": [t.index(100.0)],
        "specialeventstype": [2],
        "specialeventsvalue": [5],
        "specialeventsStrings": ["50%"],
        "etypes": ["공기", "드럼", "댐퍼", "버너", "--"],
        "computed": {"CHARGE_BT": 200.0, "TP_time": 60.0, "TP_BT": 80.0, "FCs_time": 540.0, "FCs_BT": 208.0},
    }


class AnalyzeTest(unittest.TestCase):
    def test_phases_and_ror(self):
        a = analyze(make_curve())
        self.assertAlmostEqual(a.dry_end_time, 270, delta=2)
        self.assertAlmostEqual(a.dry_ror, 20, delta=0.3)
        self.assertAlmostEqual(a.maillard_ror, 12.9, delta=0.3)
        self.assertAlmostEqual(a.dev_ror, 6, delta=0.1)
        self.assertAlmostEqual(a.max_ror, 20, delta=0.3)
        self.assertAlmostEqual(a.fc_ror, 12, delta=0.1)
        self.assertAlmostEqual(a.dev_rise, 18, delta=0.1)
        self.assertEqual(a.dev_time, 180)
        self.assertFalse(a.crash)
        self.assertFalse(a.drop_corrected)
        self.assertEqual(a.events, ["1:40 댐퍼 50%"])

    def test_late_drop_button_is_corrected(self):
        a = analyze(make_curve(late_drop_seconds=20))
        self.assertTrue(a.drop_corrected)
        self.assertEqual(a.drop_time, 720)
        self.assertEqual(a.recorded_drop_time, 740)
        self.assertIn("20초 늦게", " ".join(assess(a)))

    def test_crash_detected(self):
        a = analyze(make_curve(crash=True))
        self.assertTrue(a.crash)
        self.assertTrue(any("크래시" in n for n in assess(a)))

    def test_no_curve(self):
        a = analyze({})
        self.assertIsNone(a.drop_time)
        self.assertEqual(assess(a), ["온도 곡선이 없어 분석하지 못했습니다."])

    def test_row_uses_curve_values(self):
        row = build_row(make_curve(), "26-12-01_0900-테스트-250g.alog")
        self.assertEqual(row["건조 구간"], "4:30")
        self.assertEqual(row["메일라드 구간"], "4:30")
        self.assertEqual(row["발현 구간"], "3:00")
        self.assertEqual(row["발현 비율(DTR %)"], 25.0)
        self.assertEqual(row["건조 비율(%)"] + row["메일라드 비율(%)"] + row["발현 비율(DTR %)"], 100.0)
        self.assertEqual(row["조작 기록"], "1:40 댐퍼 50%")
        self.assertTrue(row["종합 평가"])


if __name__ == "__main__":
    unittest.main()

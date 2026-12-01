import unicodedata
import unittest

from torrefactio.filename import parse_filename


class ParseFilenameTest(unittest.TestCase):
    def test_full_pattern_with_memo(self):
        info = parse_filename("26-11-24_1516-아바케노2차-250g-대승이판매용")
        self.assertEqual(info.date, "2026-11-24")
        self.assertEqual(info.time, "15:16")
        self.assertEqual(info.bean, "아바케노2차")
        self.assertEqual(info.grams, 250)
        self.assertEqual(info.memo, "대승이판매용")

    def test_grams_without_dash(self):
        info = parse_filename("26-11-03_1014-아제레워시드259g")
        self.assertEqual(info.bean, "아제레워시드")
        self.assertEqual(info.grams, 259)
        self.assertEqual(info.memo, "")

    def test_bean_with_dash_and_digits(self):
        info = parse_filename("26-12-01_0900-에티오피아-예가체프G1-300g")
        self.assertEqual(info.bean, "에티오피아-예가체프G1")
        self.assertEqual(info.grams, 300)

    def test_nfd_name_from_macos_is_normalized(self):
        nfd = unicodedata.normalize("NFD", "26-11-03_1014-아제레워시드259g")
        self.assertEqual(parse_filename(nfd).bean, "아제레워시드")

    def test_no_grams(self):
        info = parse_filename("26-11-03_1014-테스트")
        self.assertEqual(info.bean, "테스트")
        self.assertIsNone(info.grams)

    def test_free_form_name(self):
        info = parse_filename("로스팅-그래프")
        self.assertIsNone(info.date)
        self.assertEqual(info.bean, "로스팅-그래프")


if __name__ == "__main__":
    unittest.main()

//! 파일명 정리(업로드용, 로컬 OS용, 표시용).

use unicode_normalization::UnicodeNormalization;

use crate::sniff::ImageType;

/// 파일명의 최대 길이(UTF-8 바이트).
const MAX_NAME_BYTES: usize = 255;
/// 이름을 만들 때 쓰는 ID 뒷부분의 길이.
const ID_SUFFIX_LEN: usize = 8;

/// 업로드된 파일명에서 디렉터리 성분과 제어 문자를 제거하고 NFC로 정규화한다.
///
/// 쓸 수 있는 이름이 남지 않으면 `None`이다. OS별 금지 문자는 내려받는 쪽이 [`local_name`]으로 처리한다.
pub fn sanitize_upload(raw: &str) -> Option<String> {
    let mut name: String = strip(raw).nfc().collect();
    truncate(&mut name);
    (!is_empty_name(&name)).then_some(name)
}

/// 이름이 없는 항목의 이름을 ID로 만든다.
pub fn default_name(id: &str, image: Option<ImageType>) -> String {
    let suffix = id_suffix(id);
    match image {
        Some(image) => format!("image-{suffix}.{}", image.ext()),
        None => format!("file-{suffix}"),
    }
}

/// 텍스트 항목을 내려받을 때 쓰는 이름을 만든다.
pub fn text_name(id: &str) -> String {
    format!("text-{}.txt", id_suffix(id))
}

/// 서버가 준 이름을 로컬에 저장할 수 있는 파일명으로 바꾼다. 공백은 밑줄이 되고, 남는 이름이 없으면 `file`이다.
pub fn local_name(name: &str, windows: bool) -> String {
    let mut name = strip(name).replace(is_bidi_control, "");
    if windows {
        name = name.replace(['<', '>', ':', '"', '|', '?', '*'], "_");
    }
    truncate(&mut name);
    if windows {
        trim_windows_end(&mut name);
        if is_windows_reserved(&name) {
            name.insert(0, '_');
            truncate(&mut name);
            trim_windows_end(&mut name);
        }
    }
    // 셸에서 따옴표 없이 바로 쓸 수 있게 공백을 밑줄로 바꾼다(바이트 길이는 늘지 않는다)
    name = name.replace(char::is_whitespace, "_");
    if is_empty_name(&name) {
        return "file".to_string();
    }
    name
}

/// 터미널에 출력할 문자열의 제어 문자와 양방향 제어 문자를 U+FFFD로 바꾼다.
pub fn display_safe(s: &str) -> String {
    s.replace(|c: char| c.is_control() || is_bidi_control(c), "\u{fffd}")
}

fn id_suffix(id: &str) -> &str {
    let start = id.len().saturating_sub(ID_SUFFIX_LEN);
    id.get(start..).unwrap_or(id)
}

/// 글자 순서를 바꿔 확장자를 위장할 수 있는 양방향 제어 문자인지 확인한다.
///
/// 결합 이모지를 깨뜨리지 않도록 서식 문자 전체가 아니라 이 범위만 다룬다.
fn is_bidi_control(c: char) -> bool {
    matches!(
        c,
        '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
    )
}

/// 마지막 경로 성분만 남기고 제어 문자를 지운다. 올린 OS를 알 수 없으므로 `/`와 `\`를 모두 구분자로 본다.
fn strip(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or_default();
    base.replace(char::is_control, "")
}

/// 문자 경계를 지키며 최대 길이로 자른다.
fn truncate(name: &mut String) {
    // `floor_char_boundary`는 Rust 1.91부터라 최소 버전(1.89)에서 쓸 수 없다
    let mut end = name.len().min(MAX_NAME_BYTES);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    name.truncate(end);
}

/// 파일명이 될 수 없는 빈 이름과 디렉터리 참조인지 확인한다.
fn is_empty_name(name: &str) -> bool {
    matches!(name, "" | "." | "..")
}

/// Windows가 허용하지 않는 끝의 점과 공백을 지운다.
fn trim_windows_end(name: &mut String) {
    name.truncate(name.trim_end_matches(['.', ' ']).len());
}

/// 첫 점 앞부분이 Windows 예약 이름인지 확인한다. `CON .txt`처럼 점 앞에 공백이 있어도 예약 이름이다.
fn is_windows_reserved(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    let upper = stem.to_ascii_uppercase();
    if matches!(
        upper.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) {
        return true;
    }
    // Windows는 위 첨자 ¹²³도 포트 번호로 해석한다
    upper
        .strip_prefix("COM")
        .or_else(|| upper.strip_prefix("LPT"))
        .is_some_and(|port| {
            let mut chars = port.chars();
            matches!(
                (chars.next(), chars.next()),
                (Some('1'..='9' | '¹' | '²' | '³'), None)
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 업로드_이름() {
        assert_eq!(
            sanitize_upload("../../etc/passwd").as_deref(),
            Some("passwd")
        );
        assert_eq!(sanitize_upload("C:\\tmp\\a.txt").as_deref(), Some("a.txt"));
        assert_eq!(sanitize_upload("a\n\u{0}b").as_deref(), Some("ab"));
        // NFD → NFC
        assert_eq!(
            sanitize_upload("\u{1112}\u{1161}\u{11ab}.txt").as_deref(),
            Some("한.txt")
        );
        for bad in ["", "/", "..", ".", "a/"] {
            assert_eq!(sanitize_upload(bad), None, "{bad}");
        }
        let long = sanitize_upload(&"가".repeat(200)).unwrap();
        assert_eq!(long.len(), 255);
        assert!(long.chars().all(|c| c == '가'));
    }

    #[test]
    fn 업로드_이름_경계() {
        // 제어 문자를 지운 뒤에 점만 남는 이름도 거부한다
        for bad in [".\0.", "\n", "a/\u{7f}", "a\\..", "\u{85}"] {
            assert_eq!(sanitize_upload(bad), None, "{bad:?}");
        }
        assert_eq!(sanitize_upload("a/b\\c").as_deref(), Some("c"));
        // 점으로 시작하거나 OS별 금지 문자가 있는 이름은 그대로 둔다
        for keep in [".env", "...", "a<b>:c?.txt", "CON"] {
            assert_eq!(sanitize_upload(keep).as_deref(), Some(keep));
        }
        // 255바이트가 문자 중간이면 그 문자를 버린다
        let long = sanitize_upload(&format!("a{}", "가".repeat(200))).unwrap();
        assert_eq!(long.len(), 253);
        assert_eq!(long, format!("a{}", "가".repeat(84)));
        // 길이는 NFC 정규화 이후를 기준으로 한다
        let nfd = "\u{1112}\u{1161}\u{11ab}".repeat(85);
        assert_eq!(sanitize_upload(&nfd).unwrap(), "한".repeat(85));
    }

    #[test]
    fn 기본_이름() {
        let id = "01890000-0000-7000-8000-00003fa91c02";
        assert_eq!(default_name(id, Some(ImageType::Png)), "image-3fa91c02.png");
        assert_eq!(default_name(id, None), "file-3fa91c02");
        assert_eq!(text_name(id), "text-3fa91c02.txt");
        assert_eq!(text_name(""), "text-.txt");
    }

    #[test]
    fn 기본_이름은_짧은_id도_받는다() {
        assert_eq!(default_name("ab", None), "file-ab");
        assert_eq!(default_name("", None), "file-");
    }

    #[test]
    fn 로컬_이름() {
        assert_eq!(local_name("a<b>:c?.txt", true), "a_b__c_.txt");
        assert_eq!(local_name("CON.txt", true), "_CON.txt");
        assert_eq!(local_name("com1", true), "_com1");
        assert_eq!(local_name("a. ", true), "a");
        assert_eq!(local_name("a:b", false), "a:b");
        assert_eq!(local_name("../x", false), "x");
        assert_eq!(local_name("..", false), "file");
    }

    #[test]
    fn 로컬_이름_예약어() {
        for name in ["con", "PRN", "aux", "Nul", "COM9", "lpt1", "NUL.tar.gz"] {
            assert_eq!(local_name(name, true), format!("_{name}"));
            assert_eq!(local_name(name, false), name);
        }
        // 점 앞에 공백이 있어도 예약어다(공백은 밑줄이 된다)
        assert_eq!(local_name("CON .txt", true), "_CON_.txt");
        assert_eq!(local_name("CON .txt", false), "CON_.txt");
        for name in ["COM0", "COM10", "CONSOLE", "a.CON", "LPT"] {
            assert_eq!(local_name(name, true), name);
        }
        // 끝의 점·공백을 떼면 예약어가 되는 이름
        assert_eq!(local_name("CON. ", true), "_CON");
    }

    #[test]
    fn 로컬_이름은_공백을_밑줄로_바꾼다() {
        // 셸에서 따옴표 없이 바로 쓸 수 있어야 한다
        for windows in [true, false] {
            assert_eq!(local_name("Tab 1 widget.png", windows), "Tab_1_widget.png");
            assert_eq!(local_name("a\u{3000}b\u{a0}c.txt", windows), "a_b_c.txt");
        }
        // Windows는 끝의 공백을 먼저 떼고 바꾼다
        assert_eq!(local_name("a b. ", true), "a_b");
    }

    #[test]
    fn 로컬_이름은_빈_결과면_file이다() {
        for windows in [true, false] {
            for name in ["", ".", "a/", "a\\..", "\0"] {
                assert_eq!(local_name(name, windows), "file", "{name:?} {windows}");
            }
        }
        assert_eq!(local_name(" . ", true), "file");
    }

    #[test]
    fn 로컬_이름은_제어_문자를_지운다() {
        for windows in [true, false] {
            assert_eq!(local_name("a\0\u{1b}b.txt", windows), "ab.txt");
        }
    }

    #[test]
    fn 로컬_이름은_255바이트를_넘지_않는다() {
        for windows in [true, false] {
            assert_eq!(local_name(&"가".repeat(200), windows).len(), 255);
        }
        // 접두사를 붙이거나 자른 뒤에도 길이와 끝 문자 규칙을 지킨다
        let reserved = local_name(&format!("CON.{}", "a".repeat(251)), true);
        assert_eq!(reserved.len(), 255);
        assert!(reserved.starts_with("_CON."));
        assert_eq!(
            local_name(&format!("{}.txt", "a".repeat(254)), true),
            "a".repeat(254)
        );
        assert_eq!(
            local_name(&format!("CON{}x", " ".repeat(300)), true),
            "_CON"
        );
    }

    #[test]
    fn 표시용() {
        assert_eq!(display_safe("a\u{1b}[31m\n"), "a\u{fffd}[31m\u{fffd}");
    }

    #[test]
    fn 표시용_치환_범위() {
        assert_eq!(display_safe("한글 📦.txt"), "한글 📦.txt");
        // DEL과 C1 제어 문자(U+009B는 CSI)
        assert_eq!(display_safe("\u{7f}\u{9b}31m"), "\u{fffd}\u{fffd}31m");
    }

    #[test]
    fn 로컬_이름_특수_장치() {
        for name in ["COM¹", "com².txt", "LPT³", "lpt¹", "CONIN$", "conout$.log"] {
            assert_eq!(local_name(name, true), format!("_{name}"));
            assert_eq!(local_name(name, false), name);
        }
        for name in ["COM⁴", "COM¹1", "CONIN", "CONERR$"] {
            assert_eq!(local_name(name, true), name);
        }
    }

    #[test]
    fn 양방향_제어_문자() {
        for c in [
            '\u{61c}', '\u{200e}', '\u{200f}', '\u{202a}', '\u{202e}', '\u{2066}', '\u{2069}',
        ] {
            assert_eq!(display_safe(&format!("a{c}gpj.exe")), "a\u{fffd}gpj.exe");
            for windows in [true, false] {
                assert_eq!(local_name(&format!("a{c}gpj.exe"), windows), "agpj.exe");
                assert_eq!(local_name(&format!(".{c}."), windows), "file");
            }
            assert_eq!(local_name(&format!("C{c}ON"), true), "_CON");
            // 저장되는 원래 이름은 바꾸지 않는다
            let raw = format!("a{c}b");
            assert_eq!(sanitize_upload(&raw), Some(raw));
        }
        // 범위 바로 밖과 결합 이모지(U+200D)는 그대로 둔다
        for keep in ["👨\u{200d}👩\u{200d}👧.png", "a\u{202f}b", "a\u{2065}b"] {
            assert_eq!(display_safe(keep), keep);
            // U+202F는 공백 문자라 밑줄이 된다
            assert_eq!(
                local_name(keep, true),
                keep.replace(char::is_whitespace, "_")
            );
        }
    }
}

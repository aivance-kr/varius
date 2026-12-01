//! 이미지 시그니처 판별.

/// 인라인 미리보기를 허용하는 이미지 종류.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageType {
    Png,
    Jpeg,
    Gif,
    Webp,
}

impl ImageType {
    /// 응답의 `Content-Type`으로 쓸 MIME 타입.
    pub fn mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Gif => "image/gif",
            Self::Webp => "image/webp",
        }
    }

    /// 점을 뺀 파일 확장자.
    pub fn ext(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Gif => "gif",
            Self::Webp => "webp",
        }
    }
}

/// 모든 시그니처를 판별하는 데 필요한 앞부분 길이.
pub const SNIFF_LEN: usize = 12;

/// 앞부분 바이트로 이미지 종류를 판별한다. 이미지가 아니거나 시그니처보다 짧으면 `None`이다.
pub fn sniff(head: &[u8]) -> Option<ImageType> {
    match head {
        [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n', ..] => Some(ImageType::Png),
        [0xff, 0xd8, 0xff, ..] => Some(ImageType::Jpeg),
        [b'G', b'I', b'F', b'8', b'7' | b'9', b'a', ..] => Some(ImageType::Gif),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Some(ImageType::Webp),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 시그니처() {
        assert_eq!(sniff(b"\x89PNG\r\n\x1a\n....").unwrap().mime(), "image/png");
        assert_eq!(sniff(b"\xff\xd8\xff").unwrap().ext(), "jpg");
        assert_eq!(sniff(b"GIF89a").unwrap().mime(), "image/gif");
        assert_eq!(sniff(b"RIFF\0\0\0\0WEBP").unwrap().mime(), "image/webp");
        for no in [&b""[..], b"RIFF\0\0\0\0WAVE", b"<svg", b"\x89PN"] {
            assert_eq!(sniff(no), None);
        }
    }

    #[test]
    fn 시그니처_경계() {
        assert_eq!(sniff(b"GIF87a"), Some(ImageType::Gif));
        // 시그니처가 중간에서 끊기거나 앞에 다른 바이트가 있으면 이미지가 아니다
        for no in [
            &b"\x89PNG\r\n\x1a"[..],
            b"\xff\xd8",
            b"GIF88a",
            b"RIFF\0\0\0\0WEB",
            b" GIF89a",
        ] {
            assert_eq!(sniff(no), None, "{no:?}");
        }
    }

    #[test]
    fn 판별_길이만_읽어도_결과가_같다() {
        let cases: [(&[u8], ImageType); 4] = [
            (b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR", ImageType::Png),
            (b"\xff\xd8\xff\xe0\0\x10JFIF\0\x01\x01", ImageType::Jpeg),
            (b"GIF89a\x01\0\x01\0\0\0\0;", ImageType::Gif),
            (b"RIFF\0\0\0\0WEBPVP8 ", ImageType::Webp),
        ];
        for (data, expected) in cases {
            assert_eq!(sniff(data), Some(expected));
            assert_eq!(sniff(&data[..SNIFF_LEN]), Some(expected));
        }
    }

    #[test]
    fn 종류별_mime과_확장자() {
        for (image, mime, ext) in [
            (ImageType::Png, "image/png", "png"),
            (ImageType::Jpeg, "image/jpeg", "jpg"),
            (ImageType::Gif, "image/gif", "gif"),
            (ImageType::Webp, "image/webp", "webp"),
        ] {
            assert_eq!(image.mime(), mime);
            assert_eq!(image.ext(), ext);
        }
    }
}

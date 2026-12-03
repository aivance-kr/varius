//! OS 클립보드 읽기·쓰기와 RGBA ↔ PNG 변환.
//!
//! OS 클립보드는 트레이트로 분리해 디스플레이 없는 환경에서도 메모리 대역으로 테스트한다.
//! 클립보드 내용에는 비밀번호·토큰이 있을 수 있으므로 내용은 어디에도 기록하지 않는다.

use std::io::Cursor;

use image::{
    ExtendedColorType, ImageEncoder, ImageFormat, ImageReader, Limits, codecs::png::PngEncoder,
};

use crate::{
    Error,
    sniff::{ImageType, sniff},
};

/// 디코딩할 PNG의 최대 가로·세로 픽셀.
const MAX_SIDE: u32 = 16384;
/// PNG 디코딩에 허용하는 최대 메모리.
const MAX_ALLOC: u64 = 512 << 20;

/// 클립보드 내용. 이미지는 PNG로 주고받는다.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Clip {
    Text(String),
    Png(Vec<u8>),
}

/// OS 클립보드. 동기 API이므로 `spawn_blocking` 안에서만 쓴다.
pub trait Clipboard {
    /// 이미지가 있으면 이미지를, 없으면 텍스트를 읽는다.
    fn read(&mut self) -> Result<Clip, Error>;
    fn write(&mut self, clip: Clip) -> Result<(), Error>;
}

/// 클립보드를 여는 함수. 실제로 쓸 때만 초기화하도록 지연시킨다.
pub type OpenClipboard = Box<dyn FnOnce() -> Result<Box<dyn Clipboard>, Error> + Send>;

/// `arboard`로 OS 클립보드를 여는 함수. 데스크톱(macOS·Windows·Linux)에서만 있다.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub use self::os::system;

/// 디코딩한 이미지의 픽셀.
struct Rgba {
    width: usize,
    height: usize,
    pixels: Vec<u8>,
}

/// RGBA 픽셀을 PNG로 인코딩한다.
pub fn rgba_to_png(width: usize, height: usize, rgba: &[u8]) -> Result<Vec<u8>, Error> {
    let invalid = || Error::new("클립보드 이미지 형식이 올바르지 않습니다");
    let expected = width
        .checked_mul(height)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(invalid)?;
    if rgba.len() != expected {
        return Err(invalid());
    }
    let w = u32::try_from(width).map_err(|_| invalid())?;
    let h = u32::try_from(height).map_err(|_| invalid())?;
    let mut png = Vec::new();
    PngEncoder::new(&mut png)
        .write_image(rgba, w, h, ExtendedColorType::Rgba8)
        .map_err(|e| Error::new(format!("이미지를 PNG로 변환하지 못했습니다: {e}")))?;
    Ok(png)
}

/// PNG를 RGBA 픽셀로 디코딩한다. 압축 폭탄을 막도록 크기와 메모리를 제한한다.
pub fn png_to_rgba(png: &[u8]) -> Result<(usize, usize, Vec<u8>), Error> {
    let image = decode(png, ImageFormat::Png)?;
    Ok((image.width, image.height, image.pixels))
}

/// 허브가 받는 이미지(PNG/JPEG/GIF/WebP)를 클립보드용 PNG로 바꾼다. PNG는 그대로 돌려준다.
/// GIF는 첫 프레임만 쓴다.
pub fn to_png(bytes: &[u8]) -> Result<Vec<u8>, Error> {
    let format = match sniff(bytes) {
        Some(ImageType::Png) => return Ok(bytes.to_vec()),
        Some(ImageType::Jpeg) => ImageFormat::Jpeg,
        Some(ImageType::Gif) => ImageFormat::Gif,
        Some(ImageType::Webp) => ImageFormat::WebP,
        None => return Err(Error::new("PNG·JPEG·GIF·WebP 이미지가 아닙니다")),
    };
    let image = decode(bytes, format)?;
    rgba_to_png(image.width, image.height, &image.pixels)
}

/// 크기와 메모리를 제한해 디코딩한다(압축 폭탄 방지).
fn decode(bytes: &[u8], format: ImageFormat) -> Result<Rgba, Error> {
    let failed = |e: image::ImageError| Error::new(format!("PNG 이미지를 읽지 못했습니다: {e}"));
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_ALLOC);
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    reader.limits(limits);
    let image = reader.decode().map_err(failed)?.into_rgba8();
    let width = usize::try_from(image.width()).unwrap_or(usize::MAX);
    let height = usize::try_from(image.height()).unwrap_or(usize::MAX);
    Ok(Rgba {
        width,
        height,
        pixels: image.into_raw(),
    })
}

/// OS 클립보드(`arboard`). 모바일에는 없다.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod os {
    use super::{Clip, Clipboard, OpenClipboard, png_to_rgba, rgba_to_png};
    use crate::Error;

    /// `arboard`로 OS 클립보드를 여는 함수.
    pub fn system() -> OpenClipboard {
        Box::new(|| {
            let clipboard = arboard::Clipboard::new().map_err(|e| unavailable(&e))?;
            Ok(Box::new(System(clipboard)) as Box<dyn Clipboard>)
        })
    }

    struct System(arboard::Clipboard);

    impl Clipboard for System {
        fn read(&mut self) -> Result<Clip, Error> {
            match self.0.get_image() {
                Ok(image) => {
                    return rgba_to_png(image.width, image.height, &image.bytes).map(Clip::Png);
                }
                Err(arboard::Error::ContentNotAvailable) => {}
                Err(e) => return Err(failed(&e)),
            }
            match self.0.get_text() {
                Ok(text) => Ok(Clip::Text(text)),
                Err(arboard::Error::ContentNotAvailable) => {
                    Err(Error::new("클립보드에 보낼 이미지나 텍스트가 없습니다"))
                }
                Err(e) => Err(failed(&e)),
            }
        }

        fn write(&mut self, clip: Clip) -> Result<(), Error> {
            // 디코딩에 실패해도 기존 내용이 남도록 쓰기 전에 변환한다
            let image = match clip {
                Clip::Text(text) => Err(text),
                Clip::Png(png) => {
                    let (width, height, rgba) = png_to_rgba(&png)?;
                    Ok(arboard::ImageData {
                        width,
                        height,
                        bytes: rgba.into(),
                    })
                }
            };
            let set = self.0.set();
            // Linux는 프로세스가 끝나면 내용이 사라지므로 다른 프로그램이 가져갈 때까지 기다린다
            #[cfg(target_os = "linux")]
            let set = {
                use arboard::SetExtLinux;
                set.wait()
            };
            match image {
                Ok(image) => set.image(image),
                Err(text) => set.text(text),
            }
            .map_err(|e| failed(&e))
        }
    }

    /// 클립보드를 열지 못했을 때의 오류. 디스플레이 없는 서버·ssh 세션이 흔한 원인이라 그 사실을 먼저 알린다.
    fn unavailable(e: &arboard::Error) -> Error {
        Error::new(format!(
            "이 기기에서는 OS 클립보드를 쓸 수 없습니다(디스플레이 없는 서버나 ssh 세션). \
             `--clipboard`는 Mac·Windows처럼 화면이 있는 기기에서 씁니다 (원인: {e})"
        ))
    }

    fn failed(e: &arboard::Error) -> Error {
        Error::new(format!("OS 클립보드를 사용하지 못했습니다: {e}"))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn 클립보드가_없으면_화면_있는_기기를_안내() {
            let m = unavailable(&arboard::Error::ClipboardNotSupported).into_message();
            assert!(
                m.starts_with("이 기기에서는 OS 클립보드를 쓸 수 없습니다"),
                "{m}"
            );
            assert!(m.contains("Mac·Windows"), "{m}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixels() -> Vec<u8> {
        (0..16).map(|i| i * 15).collect()
    }

    #[test]
    fn png는_그대로() {
        let png = rgba_to_png(2, 2, &pixels()).unwrap();
        assert_eq!(to_png(&png).unwrap(), png);
    }

    #[test]
    fn 다른_형식은_png로_변환() {
        // 2×2 GIF를 만들어 PNG로 바꾼 뒤 크기를 확인한다
        let mut gif = Vec::new();
        image::codecs::gif::GifEncoder::new(&mut gif)
            .encode(&pixels(), 2, 2, ExtendedColorType::Rgba8)
            .unwrap();
        let png = to_png(&gif).unwrap();
        let (w, h, _) = png_to_rgba(&png).unwrap();
        assert_eq!((w, h), (2, 2));
    }

    #[test]
    fn 이미지가_아니면_오류() {
        assert!(to_png(b"hello").is_err());
    }
}

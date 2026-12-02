//! OS 클립보드 읽기·쓰기와 `push --clipboard`·`pull --clipboard`.
//!
//! OS 클립보드는 트레이트로 분리해 디스플레이 없는 환경에서도 메모리 대역으로 테스트한다.
//! 클립보드 내용에는 비밀번호·토큰이 있을 수 있으므로 내용은 어디에도 기록하지 않는다.

use std::io::{self, Cursor, Write};

use image::{
    ExtendedColorType, ImageEncoder, ImageFormat, ImageReader, Limits, codecs::png::PngEncoder,
};
use tokio::task::spawn_blocking;

use super::{
    CliError,
    client::Client,
    download::transfer_failed,
    pull::latest,
    push::{push_text, report},
};
use crate::{
    model::{Item, Kind},
    units::format_size,
};

/// 클립보드 이미지로 내려받을 수 있는 최대 크기.
const MAX_DOWNLOAD: u64 = 100 << 20;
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
    fn read(&mut self) -> Result<Clip, CliError>;
    fn write(&mut self, clip: Clip) -> Result<(), CliError>;
}

/// 클립보드를 여는 함수. 실제로 쓸 때만 초기화하도록 지연시킨다.
pub type OpenClipboard = Box<dyn FnOnce() -> Result<Box<dyn Clipboard>, CliError> + Send>;

/// `arboard`로 OS 클립보드를 여는 함수.
pub fn system() -> OpenClipboard {
    Box::new(|| {
        let clipboard = arboard::Clipboard::new().map_err(|e| unavailable(&e))?;
        Ok(Box::new(System(clipboard)) as Box<dyn Clipboard>)
    })
}

struct System(arboard::Clipboard);

impl Clipboard for System {
    fn read(&mut self) -> Result<Clip, CliError> {
        match self.0.get_image() {
            Ok(image) => {
                return rgba_to_png(image.width, image.height, &image.bytes).map(Clip::Png);
            }
            Err(arboard::Error::ContentNotAvailable) => {}
            Err(e) => return Err(failed(&e)),
        }
        match self.0.get_text() {
            Ok(text) => Ok(Clip::Text(text)),
            Err(arboard::Error::ContentNotAvailable) => Err(CliError::Runtime(
                "클립보드에 보낼 이미지나 텍스트가 없습니다".to_string(),
            )),
            Err(e) => Err(failed(&e)),
        }
    }

    fn write(&mut self, clip: Clip) -> Result<(), CliError> {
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
fn unavailable(e: &arboard::Error) -> CliError {
    CliError::Runtime(format!(
        "이 기기에서는 OS 클립보드를 쓸 수 없습니다(디스플레이 없는 서버나 ssh 세션). \
         `--clipboard`는 Mac·Windows처럼 화면이 있는 기기에서 씁니다 (원인: {e})"
    ))
}

fn failed(e: &arboard::Error) -> CliError {
    CliError::Runtime(format!("OS 클립보드를 사용하지 못했습니다: {e}"))
}

/// OS 클립보드의 이미지를 우선, 없으면 텍스트를 보낸다.
pub async fn push_clipboard(client: &Client, open: OpenClipboard) -> Result<(), CliError> {
    let clip = blocking(move || {
        open()
            .map_err(|e| {
                hint(
                    e,
                    "여기서는 `명령 | vectio push`나 `vectio push <파일>`로 보내세요",
                )
            })?
            .read()
    })
    .await?;
    let item = match clip {
        Clip::Text(text) => push_text(text, client).await?,
        Clip::Png(png) => {
            let len = png.len() as u64;
            client.upload("file", None, png.into(), Some(len)).await?
        }
    };
    let _ = writeln!(io::stderr(), "{}", report(&item));
    Ok(())
}

/// 최신 텍스트나 PNG 이미지를 OS 클립보드에 넣는다. 파일 항목은 보지 않는다.
pub async fn pull_clipboard(client: &Client, open: OpenClipboard) -> Result<(), CliError> {
    let item = latest(client, &[Kind::Text, Kind::Image], None)
        .await?
        .ok_or_else(|| CliError::Runtime("허브에 텍스트나 이미지가 없습니다".to_string()))?;
    // 지원하지 않는 항목이면 클립보드를 열지 않고 끝낸다
    if item.kind == Kind::Image && item.mime != "image/png" {
        return Err(CliError::Runtime(
            "PNG가 아닌 이미지는 클립보드에 넣을 수 없습니다. `vectio pull --file <이름>`으로 내려받으세요"
                .to_string(),
        ));
    }
    let body = fetch(client, &item).await?;
    let clip = match item.kind {
        Kind::Text => Clip::Text(
            String::from_utf8(body)
                .map_err(|_| CliError::Runtime("UTF-8 텍스트가 아닙니다".to_string()))?,
        ),
        Kind::Image | Kind::File => Clip::Png(body),
    };
    let what = if item.kind == Kind::Text {
        "텍스트"
    } else {
        "이미지"
    };
    blocking(move || {
        open()
            .map_err(|e| hint(e, "여기서는 `vectio pull`(텍스트 출력)이나 `vectio pull --file <이름>`으로 받으세요"))?
            .write(clip)
    })
    .await?;
    let _ = writeln!(
        io::stderr(),
        "클립보드에 {what}를 넣었습니다 ({})",
        format_size(item.size)
    );
    Ok(())
}

/// 본문을 메모리로 받되 [`MAX_DOWNLOAD`]를 넘으면 중단한다.
async fn fetch(client: &Client, item: &Item) -> Result<Vec<u8>, CliError> {
    let too_large = || {
        CliError::Runtime(format!(
            "클립보드에는 {}까지 넣을 수 있습니다. `vectio pull --file`로 내려받으세요",
            format_size(MAX_DOWNLOAD)
        ))
    };
    if item.size > MAX_DOWNLOAD {
        return Err(too_large());
    }
    let mut response = client.content(&item.id).await?;
    let mut body = Vec::new();
    // 서버가 알린 크기를 믿지 않고 받은 양으로 상한을 지킨다
    while let Some(chunk) = response.chunk().await.map_err(|e| transfer_failed(&e))? {
        if (body.len() + chunk.len()) as u64 > MAX_DOWNLOAD {
            return Err(too_large());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// 클립보드를 열지 못한 오류에 대체 방법을 덧붙인다.
fn hint(e: CliError, alternative: &str) -> CliError {
    let message = match e {
        CliError::Runtime(m) | CliError::Usage(m) => m,
    };
    CliError::Runtime(format!("{message}. {alternative}"))
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, CliError> + Send + 'static,
) -> Result<T, CliError> {
    spawn_blocking(f)
        .await
        .map_err(|e| CliError::Runtime(format!("클립보드 작업이 중단되었습니다: {e}")))?
}

/// RGBA 픽셀을 PNG로 인코딩한다.
pub fn rgba_to_png(width: usize, height: usize, rgba: &[u8]) -> Result<Vec<u8>, CliError> {
    let invalid = || CliError::Runtime("클립보드 이미지 형식이 올바르지 않습니다".to_string());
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
        .map_err(|e| CliError::Runtime(format!("이미지를 PNG로 변환하지 못했습니다: {e}")))?;
    Ok(png)
}

/// PNG를 RGBA 픽셀로 디코딩한다. 압축 폭탄을 막도록 크기와 메모리를 제한한다.
pub fn png_to_rgba(png: &[u8]) -> Result<(usize, usize, Vec<u8>), CliError> {
    let failed =
        |e: image::ImageError| CliError::Runtime(format!("PNG 이미지를 읽지 못했습니다: {e}"));
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_ALLOC);
    let mut reader = ImageReader::with_format(Cursor::new(png), ImageFormat::Png);
    reader.limits(limits);
    let image = reader.decode().map_err(failed)?.into_rgba8();
    let width = usize::try_from(image.width()).unwrap_or(usize::MAX);
    let height = usize::try_from(image.height()).unwrap_or(usize::MAX);
    Ok((width, height, image.into_raw()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 클립보드가_없으면_화면_있는_기기를_안내() {
        let CliError::Runtime(m) = unavailable(&arboard::Error::ClipboardNotSupported) else {
            panic!("실행 오류여야 한다");
        };
        assert!(
            m.starts_with("이 기기에서는 OS 클립보드를 쓸 수 없습니다"),
            "{m}"
        );
        assert!(m.contains("Mac·Windows"), "{m}");
    }
}

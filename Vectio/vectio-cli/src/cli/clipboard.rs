//! `push --clipboard`·`pull --clipboard`.
//!
//! OS 클립보드 접근과 PNG 변환은 `vectio_core::clipboard`에 있다.
//! 클립보드 내용에는 비밀번호·토큰이 있을 수 있으므로 내용은 어디에도 기록하지 않는다.

use std::io::{self, Write};

use tokio::task::spawn_blocking;
use vectio_core::{
    client::Client,
    clipboard::{Clip, OpenClipboard},
    model::{Item, Kind},
    units::format_size,
};

use super::{
    CliError,
    download::transfer_failed,
    pull::latest,
    push::{push_text, report},
};

/// 클립보드 이미지로 내려받을 수 있는 최대 크기.
const MAX_DOWNLOAD: u64 = 100 << 20;

/// OS 클립보드의 이미지를 우선, 없으면 텍스트를 보낸다.
pub async fn push_clipboard(client: &Client, open: OpenClipboard) -> Result<(), CliError> {
    let clip = blocking(move || {
        let mut clipboard = open().map_err(|e| {
            hint(
                e.into(),
                "여기서는 `명령 | vectio push`나 `vectio push <파일>`로 보내세요",
            )
        })?;
        Ok(clipboard.read()?)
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
        let mut clipboard = open().map_err(|e| {
            hint(
                e.into(),
                "여기서는 `vectio pull`(텍스트 출력)이나 `vectio pull --file <이름>`으로 받으세요",
            )
        })?;
        Ok(clipboard.write(clip)?)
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

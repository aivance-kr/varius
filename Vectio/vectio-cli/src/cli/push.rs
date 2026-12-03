//! `push` 명령.

use std::{
    ffi::OsString,
    io::{self, IsTerminal, Read, Write},
    path::{Path, PathBuf},
    thread,
};

use clap::Args;
use futures_util::{StreamExt, stream};
use reqwest::Body;
use tokio::{fs::File, io::AsyncReadExt, sync::mpsc};
use tokio_util::io::ReaderStream;

use vectio_core::{
    client::Client,
    model::{Item, Kind},
    names::display_safe,
    sniff::{SNIFF_LEN, sniff},
    units::{DEFAULT_MAX_TEXT, format_size},
};

use super::{CliError, clipboard};

/// 파일과 `stdin`을 읽는 단위.
const CHUNK: usize = 64 * 1024;
/// 전송이 느릴 때 미리 읽어 두는 조각 수.
const QUEUE: usize = 4;

const NAME_HINT: &str = "파일로 보내려면 --name <이름>을 지정하세요";

#[derive(Debug, Args)]
#[group(multiple = false)]
pub struct PushArgs {
    /// 존재하는 파일이면 파일로, 아니면 텍스트로 보낸다. 생략하면 stdin을 보낸다
    #[arg(value_name = "값")]
    value: Option<OsString>,
    /// 파일이 있어도 텍스트로 보낸다
    #[arg(long, value_name = "값")]
    text: Option<String>,
    /// 파일을 보낸다
    #[arg(long, value_name = "경로")]
    file: Option<PathBuf>,
    /// OS 클립보드의 이미지나 텍스트를 보낸다
    #[arg(long)]
    clipboard: bool,
    /// stdin을 이 이름의 파일로 보낸다
    #[arg(long, value_name = "이름")]
    name: Option<String>,
}

/// 항목 하나를 올리고 무엇으로 보냈는지 `stderr`에 알린다.
pub async fn run(args: PushArgs, client: &Client) -> Result<(), CliError> {
    let item = if args.clipboard {
        return clipboard::push_clipboard(client, vectio_core::clipboard::system()).await;
    } else if let Some(text) = args.text {
        push_text(text, client).await?
    } else if let Some(path) = args.file {
        push_file(&path, client).await?
    } else if let Some(value) = args.value {
        push_value(value, client).await?
    } else {
        push_stdin(args.name, client).await?
    };
    // 이미 보냈으므로 알리지 못해도 성공이다
    let _ = writeln!(io::stderr(), "{}", report(&item));
    Ok(())
}

pub(super) fn report(item: &Item) -> String {
    let kind = match item.kind {
        Kind::Text => "텍스트",
        Kind::Image => "이미지",
        Kind::File => "파일",
    };
    let size = format_size(item.size);
    match &item.name {
        Some(name) => format!("{kind}로 보냈습니다: {} ({size})", display_safe(name)),
        None => format!("{kind}로 보냈습니다 ({size})"),
    }
}

async fn push_value(value: OsString, client: &Client) -> Result<Item, CliError> {
    let path = Path::new(&value);
    match tokio::fs::metadata(path).await {
        Ok(_) => push_file(path, client).await,
        Err(e) if is_missing(&e) => {
            let text = value.into_string();
            let text = text.map_err(|_| runtime("텍스트가 올바른 유니코드가 아닙니다"))?;
            push_text(text, client).await
        }
        // 있을지도 모르는 파일의 경로를 텍스트로 보내지 않는다
        Err(e) => Err(CliError::Runtime(format!(
            "파일인지 확인하지 못했습니다: {e}. 텍스트로 보내려면 --text를 쓰세요"
        ))),
    }
}

/// 그런 경로가 있을 수 없다는 오류인지 확인한다.
fn is_missing(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory | io::ErrorKind::InvalidFilename
    )
}

pub(super) async fn push_text(text: String, client: &Client) -> Result<Item, CliError> {
    if text.is_empty() {
        return Err(runtime("보낼 텍스트가 비어 있습니다"));
    }
    let len = text.len() as u64;
    if len > DEFAULT_MAX_TEXT {
        return Err(CliError::Runtime(format!(
            "텍스트는 {}까지 보낼 수 있습니다. 파일로 저장해 보내세요",
            format_size(DEFAULT_MAX_TEXT)
        )));
    }
    Ok(client.upload("text", None, text.into(), Some(len)).await?)
}

pub(super) async fn push_file(path: &Path, client: &Client) -> Result<Item, CliError> {
    let failed = |e: io::Error| {
        let path = display_safe(&path.to_string_lossy());
        CliError::Runtime(format!("파일을 열지 못했습니다: {path}: {e}"))
    };
    // FIFO는 열기만 해도 멈추므로 먼저 확인한다
    let metadata = tokio::fs::metadata(path).await.map_err(failed)?;
    if metadata.is_dir() {
        return Err(runtime("디렉터리는 보낼 수 없습니다"));
    }
    if !metadata.is_file() {
        return Err(runtime("일반 파일이 아니어서 보낼 수 없습니다"));
    }
    let file = File::open(path).await.map_err(failed)?;
    let len = file.metadata().await.map_err(failed)?.len();
    // 보내는 동안 파일이 늘어나도 알린 길이만 보낸다
    let body = Body::wrap_stream(ReaderStream::with_capacity(file.take(len), CHUNK));
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
    Ok(client.upload("file", name, body, Some(len)).await?)
}

async fn push_stdin(name: Option<String>, client: &Client) -> Result<Item, CliError> {
    if io::stdin().is_terminal() {
        return Err(CliError::Usage(
            "보낼 값이 없습니다. 값을 인자로 주거나 파이프로 넘기세요".to_string(),
        ));
    }
    let mut input = Input::open()?;
    let mut head = Vec::new();
    // 이름이 있으면 종류를 판별하지 않으므로 빈 입력인지만 본다
    let needed = if name.is_some() { 1 } else { SNIFF_LEN };
    input.fill(&mut head, needed).await?;
    if head.is_empty() {
        return Err(runtime("입력이 비어 있습니다"));
    }
    if name.is_some() || sniff(&head).is_some() {
        return Ok(client
            .upload("file", name, input.into_body(head), None)
            .await?);
    }

    // 상한을 한 바이트라도 넘으면 더 읽지 않는다
    let limit = usize::try_from(DEFAULT_MAX_TEXT).unwrap_or(usize::MAX);
    input.fill(&mut head, limit.saturating_add(1)).await?;
    if head.len() > limit {
        return Err(CliError::Runtime(format!(
            "텍스트는 {}까지 보낼 수 있습니다. {NAME_HINT}",
            format_size(DEFAULT_MAX_TEXT)
        )));
    }
    let text = String::from_utf8(head)
        .map_err(|_| CliError::Runtime(format!("UTF-8 텍스트가 아닙니다. {NAME_HINT}")))?;
    push_text(text, client).await
}

/// `stdin`을 조각으로 읽는다.
struct Input {
    chunks: mpsc::Receiver<io::Result<Vec<u8>>>,
}

impl Input {
    /// 런타임 밖의 스레드에서 읽는다. `tokio::io::stdin`은 진행 중인 읽기가 끝날 때까지 종료를 막는다.
    fn open() -> Result<Self, CliError> {
        let (sender, chunks) = mpsc::channel(QUEUE);
        thread::Builder::new()
            .spawn(move || {
                let mut stdin = io::stdin().lock();
                let mut buffer = vec![0; CHUNK];
                loop {
                    let chunk = match stdin.read(&mut buffer) {
                        Ok(0) => break,
                        Ok(n) => Ok(buffer.iter().take(n).copied().collect()),
                        Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                        Err(e) => Err(e),
                    };
                    let failed = chunk.is_err();
                    if sender.blocking_send(chunk).is_err() || failed {
                        break;
                    }
                }
            })
            .map_err(read_failed)?;
        Ok(Self { chunks })
    }

    /// `buffer`가 `len`바이트 이상이 되거나 입력이 끝날 때까지 읽는다.
    async fn fill(&mut self, buffer: &mut Vec<u8>, len: usize) -> Result<(), CliError> {
        while buffer.len() < len
            && let Some(chunk) = self.chunks.recv().await
        {
            buffer.extend(chunk.map_err(read_failed)?);
        }
        Ok(())
    }

    /// `head`에 이어 나머지 입력을 보내는 본문.
    fn into_body(self, head: Vec<u8>) -> Body {
        let rest = stream::unfold(self.chunks, |mut chunks| async move {
            Some((chunks.recv().await?, chunks))
        });
        Body::wrap_stream(stream::iter([Ok(head)]).chain(rest))
    }
}

fn read_failed(e: io::Error) -> CliError {
    CliError::Runtime(format!("입력을 읽지 못했습니다: {e}"))
}

fn runtime(message: &str) -> CliError {
    CliError::Runtime(message.to_string())
}

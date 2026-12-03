//! `pull` 명령.

use std::{
    io::{self, Write},
    path::PathBuf,
};

use clap::Args;
use reqwest::Response;
use tokio::io::AsyncWriteExt;
use unicode_normalization::UnicodeNormalization;

use vectio_core::{
    client::Client,
    model::{Item, Kind},
    names::{display_safe, local_name},
    units::format_size,
};

use super::{
    CliError, clipboard,
    download::{destination, save, transfer_failed},
};

#[derive(Debug, Args)]
pub struct PullArgs {
    /// 이 이름의 최신 파일이나 이미지를 저장한다. 생략하면 최신 텍스트를 출력한다.
    /// 공백 든 이름은 따옴표 없이 적어도 단어를 공백 하나로 이어 찾는다
    #[arg(long, value_name = "이름", num_args = 1..)]
    file: Option<Vec<String>>,
    /// 저장할 경로. 기존 디렉터리면 그 안에 저장한다
    #[arg(long, value_name = "경로", requires = "file")]
    output: Option<PathBuf>,
    /// 이미 있는 파일을 덮어쓴다
    #[arg(long, requires = "file")]
    force: bool,
    /// 최신 텍스트나 이미지를 OS 클립보드에 넣는다
    #[arg(long, conflicts_with_all = ["file", "output", "force"])]
    clipboard: bool,
}

/// 최신 항목 하나를 받는다.
pub async fn run(args: PullArgs, client: &Client) -> Result<(), CliError> {
    if args.clipboard {
        return clipboard::pull_clipboard(client, vectio_core::clipboard::system()).await;
    }
    match args.file {
        Some(words) => pull_file(&words.join(" "), args.output, args.force, client).await,
        None => pull_text(client).await,
    }
}

async fn pull_text(client: &Client) -> Result<(), CliError> {
    let item = latest(client, &[Kind::Text], None)
        .await?
        .ok_or_else(|| runtime("허브에 텍스트가 없습니다"))?;
    print(client.content(&item.id).await?).await
}

async fn pull_file(
    name: &str,
    output: Option<PathBuf>,
    force: bool,
    client: &Client,
) -> Result<(), CliError> {
    // 서버는 이름을 NFC로 저장한다
    let name: String = name.nfc().collect();
    let item = latest(client, &[Kind::Image, Kind::File], Some(&name))
        .await?
        .ok_or_else(|| {
            CliError::Runtime(format!("허브에 파일이 없습니다: {}", display_safe(&name)))
        })?;
    // 허브가 고른 이름으로 작업 디렉터리의 다른 파일을 만들거나 덮어쓰지 않게 한다
    if item.name.as_deref() != Some(name.as_str()) {
        return Err(runtime("허브가 요청하지 않은 파일을 보냈습니다"));
    }
    let local = local_name(&name, cfg!(windows));
    let dest = destination(output, &local).await?;
    save(client.content(&item.id).await?, &dest, force).await?;
    // 이미 저장했으므로 알리지 못해도 성공이다
    let _ = writeln!(
        io::stderr(),
        "저장했습니다: {} ({})",
        display_safe(&dest.to_string_lossy()),
        format_size(item.size)
    );
    Ok(())
}

pub(super) async fn latest(
    client: &Client,
    kinds: &[Kind],
    name: Option<&str>,
) -> Result<Option<Item>, CliError> {
    Ok(client.list(kinds, name, 1).await?.into_iter().next())
}

/// 본문을 `stdout`에 그대로 쓴다.
async fn print(mut response: Response) -> Result<(), CliError> {
    let mut stdout = tokio::io::stdout();
    loop {
        let chunk = response.chunk().await.map_err(|e| transfer_failed(&e))?;
        let written = match &chunk {
            Some(chunk) => stdout.write_all(chunk).await,
            None => stdout.flush().await,
        };
        match written {
            Ok(()) if chunk.is_some() => {}
            Ok(()) => return Ok(()),
            // `pull | head`처럼 읽는 쪽이 먼저 닫혀도 정상이다
            Err(e) if e.kind() == io::ErrorKind::BrokenPipe => return Ok(()),
            Err(e) => {
                return Err(CliError::Runtime(format!("출력하지 못했습니다: {e}")));
            }
        }
    }
}

fn runtime(message: &str) -> CliError {
    CliError::Runtime(message.to_string())
}

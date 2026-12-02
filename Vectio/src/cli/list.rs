//! `list` 명령.

use std::{
    io,
    time::{SystemTime, UNIX_EPOCH},
};

use clap::Args;
use tokio::io::AsyncWriteExt;

use super::{
    CliError,
    client::{Client, kind_name},
};
use crate::{
    model::Item,
    names::display_safe,
    units::{format_relative, format_size},
};

#[derive(Debug, Args)]
pub struct ListArgs {
    /// 출력할 최대 개수(1~500)
    #[arg(long, value_name = "개수", default_value_t = 50,
          value_parser = clap::value_parser!(u16).range(1..=500))]
    limit: u16,
}

/// 최신순 목록을 한 줄에 하나씩 출력한다.
pub async fn run(args: ListArgs, client: &Client) -> Result<(), CliError> {
    let items = client.list(&[], None, usize::from(args.limit)).await?;
    let now = now_ms();
    let text: String = items.iter().map(|item| line(now, item)).collect();
    match print(&text).await {
        // `list | head`처럼 읽는 쪽이 먼저 닫혀도 정상이다
        Err(e) if e.kind() != io::ErrorKind::BrokenPipe => {
            Err(CliError::Runtime(format!("출력하지 못했습니다: {e}")))
        }
        Ok(()) | Err(_) => Ok(()),
    }
}

async fn print(text: &str) -> io::Result<()> {
    let mut stdout = tokio::io::stdout();
    stdout.write_all(text.as_bytes()).await?;
    stdout.flush().await
}

/// `<상대 시간>\t<종류>\t<크기>\t<이름 또는 미리보기>` 한 줄.
fn line(now_ms: u64, item: &Item) -> String {
    let label = item.name.as_deref().or(item.preview.as_deref());
    format!(
        "{}\t{}\t{}\t{}\n",
        format_relative(now_ms, item.created_at),
        kind_name(item.kind),
        format_size(item.size),
        display_safe(label.unwrap_or_default()),
    )
}

fn now_ms() -> u64 {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    u64::try_from(now.as_millis()).unwrap_or(u64::MAX)
}

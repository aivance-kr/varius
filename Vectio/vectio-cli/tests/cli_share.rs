//! `share` 명령과 경로만 넘긴 실행: 알림 없이(`VECTIO_NO_NOTIFY`) 업로드 결과만 확인한다.

mod common;

use std::process::{Command, Output};

use common::TestServer;
use vectio_core::{client::Client, model::Kind};

fn run(url: &str, dir: &std::path::Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_vectio"))
        .args(args)
        .env("VECTIO_URL", url)
        .env("VECTIO_NO_NOTIFY", "1")
        .current_dir(dir)
        .output()
        .unwrap()
}

#[tokio::test]
async fn 경로만_넘기면_파일을_올린다() {
    let server = TestServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a b.txt"), b"hello").unwrap();
    std::fs::write(dir.path().join("c.txt"), b"world").unwrap();
    let url = server.url.clone();
    let path = dir.path().to_owned();
    let output = tokio::task::spawn_blocking(move || run(&url, &path, &["a b.txt", "c.txt"]))
        .await
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stdout.is_empty());
    let items = Client::new(&server.url)
        .unwrap()
        .list(&[], None, 500)
        .await
        .unwrap();
    assert_eq!(items.len(), 2);
    assert!(items.iter().all(|i| i.kind == Kind::File));
}

#[tokio::test]
async fn share_명령은_실패하면_종료코드_1() {
    let server = TestServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let url = server.url.clone();
    let path = dir.path().to_owned();
    let output = tokio::task::spawn_blocking(move || run(&url, &path, &["share", "없는-파일"]))
        .await
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("파일을 열지 못했습니다"));
}

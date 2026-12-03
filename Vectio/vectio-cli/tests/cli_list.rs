//! CLI 클라이언트와 `list` 명령: 실제 바이너리와 서버로 확인한다.

mod common;

use std::{
    path::{Path, PathBuf},
    process::{Output, Stdio},
    time::Duration,
};

use common::TestServer;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    process::Command,
    time::timeout,
};
use vectio_cli::cli::CliError;
use vectio_core::{
    client::Client,
    model::Kind,
    settings::{APP_IDENTIFIER, FILE_NAME},
};

/// `list`를 실행할 명령. 테스트를 실행한 환경의 설정(`VECTIO_URL`, 앱 설정 파일)은 쓰지 않는다.
fn list(url: Option<&str>, args: &[&str]) -> Command {
    list_with_config(url, args, &empty_config())
}

/// 앱 설정 디렉터리의 기준 위치를 `config`로 바꾼 `list` 명령.
fn list_with_config(url: Option<&str>, args: &[&str], config: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_vectio"));
    command
        .arg("list")
        .args(args)
        .env_remove("VECTIO_URL")
        .env("HOME", config)
        .env("APPDATA", config)
        .env("XDG_CONFIG_HOME", config)
        .stdin(Stdio::null())
        .kill_on_drop(true);
    if let Some(url) = url {
        command.env("VECTIO_URL", url);
    }
    command
}

/// 앱 설정 파일이 없는 기준 위치(만들지 않는다).
fn empty_config() -> PathBuf {
    std::env::temp_dir().join("vectio-test-no-config")
}

/// `HOME`·`APPDATA`·`XDG_CONFIG_HOME`이 `base`일 때 앱 설정 파일을 쓴다.
fn write_app_settings(base: &Path, content: &str) {
    let dir = if cfg!(target_os = "macos") {
        base.join("Library/Application Support")
    } else {
        base.to_path_buf()
    };
    let path = dir.join(APP_IDENTIFIER).join(FILE_NAME);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

async fn output(mut command: Command) -> Output {
    timeout(Duration::from_secs(10), command.output())
        .await
        .expect("프로세스가 끝나지 않음")
        .unwrap()
}

/// 성공한 실행의 `stdout`.
async fn stdout(command: Command) -> String {
    let output = output(command).await;
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(0), "{stderr}");
    assert!(stderr.is_empty(), "{stderr}");
    String::from_utf8(output.stdout).unwrap()
}

/// 실행 오류로 끝난 실행의 `stderr`.
async fn failure(command: Command) -> String {
    let output = output(command).await;
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(!stderr.contains("panicked"), "{stderr}");
    stderr
}

/// 요청 하나에 정해진 응답을 보내는 서버의 주소.
async fn fake(status: &str, headers: &str, body: &str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let length = body.len();
    let response = format!(
        "HTTP/1.1 {status}\r\n{headers}Content-Length: {length}\r\nConnection: close\r\n\r\n{body}"
    );
    tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut request = Vec::new();
        while !request.ends_with(b"\r\n\r\n") {
            request.push(stream.read_u8().await.unwrap());
        }
        stream.write_all(response.as_bytes()).await.unwrap();
    });
    url
}

async fn upload_text(client: &Client, text: &'static str) -> vectio_core::model::Item {
    client
        .upload("text", None, text.into(), None)
        .await
        .unwrap()
}

#[tokio::test]
async fn 주소_설정_없음() {
    for url in [None, Some("")] {
        let stderr = failure(list(url, &[])).await;
        assert!(stderr.contains("VECTIO_URL=http://"), "{stderr}");
    }
}

#[tokio::test]
async fn 주소가_없으면_앱_설정의_주소를_쓴다() {
    let server = TestServer::start().await;
    let config = tempfile::tempdir().unwrap();
    write_app_settings(
        config.path(),
        &format!(r#"{{"server_url":"{}/"}}"#, server.url),
    );
    assert_eq!(stdout(list_with_config(None, &[], config.path())).await, "");
}

#[tokio::test]
async fn 환경변수가_앱_설정보다_우선한다() {
    let server = TestServer::start().await;
    let config = tempfile::tempdir().unwrap();
    write_app_settings(config.path(), r#"{"server_url":"http://127.0.0.1:1/"}"#);
    let command = list_with_config(Some(&server.url), &[], config.path());
    assert_eq!(stdout(command).await, "");
}

#[tokio::test]
async fn 앱_설정이_손상되면_실패한다() {
    let config = tempfile::tempdir().unwrap();
    for content in ["{not json", r#"{"server_url":"ftp://hub"}"#] {
        write_app_settings(config.path(), content);
        let stderr = failure(list_with_config(None, &[], config.path())).await;
        assert!(stderr.contains("앱 설정"), "{stderr}");
    }
}

#[tokio::test]
async fn 잘못된_주소() {
    for url in ["martin-server:8080", "ftp://127.0.0.1", "http://", "abc"] {
        let stderr = failure(list(Some(url), &[])).await;
        assert!(stderr.contains("VECTIO_URL"), "{url}: {stderr}");
    }
}

#[tokio::test]
async fn 닫힌_포트() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);
    let url = format!("http://user:secret@{addr}");
    let stderr = failure(list(Some(&url), &[])).await;
    assert!(stderr.contains(&addr.to_string()), "{stderr}");
    assert!(!stderr.contains("secret"), "{stderr}");
}

#[tokio::test]
async fn 프록시를_쓰지_않는다() {
    let server = TestServer::start().await;
    let mut command = list(Some(&server.url), &[]);
    for name in ["HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy"] {
        command.env(name, "http://127.0.0.1:1");
    }
    command.env_remove("NO_PROXY").env_remove("no_proxy");
    assert_eq!(stdout(command).await, "");
}

#[tokio::test]
async fn 리다이렉트를_따르지_않는다() {
    let server = TestServer::start().await;
    let location = format!("Location: {}\r\n", server.items_url());
    let url = fake("302 Found", &location, "").await;
    let stderr = failure(list(Some(&url), &[])).await;
    assert!(stderr.contains("302"), "{stderr}");
}

#[tokio::test]
async fn 서버_오류_메시지() {
    let body = r#"{"error":{"code":"INTERNAL_ERROR","message":"점검\u001b[31m 중"}}"#;
    let url = fake("500 Internal Server Error", "", body).await;
    let stderr = failure(list(Some(&url), &[])).await;
    assert!(
        stderr.contains("점검") && !stderr.contains('\u{1b}'),
        "{stderr}"
    );
}

#[tokio::test]
async fn 허브가_아닌_응답() {
    for (status, body) in [("200 OK", "<html>"), ("502 Bad Gateway", "<html>")] {
        let url = fake(status, "", body).await;
        let stderr = failure(list(Some(&url), &[])).await;
        assert!(!stderr.contains("<html>"), "{stderr}");
    }
}

#[tokio::test]
async fn 지나치게_긴_응답() {
    let body = " ".repeat(8 << 20);
    let url = fake("200 OK", "", &body).await;
    let stderr = failure(list(Some(&url), &[])).await;
    assert!(stderr.contains("너무"), "{stderr}");
}

#[tokio::test]
async fn 목록() {
    let server = TestServer::start().await;
    assert_eq!(stdout(list(Some(&server.url), &[])).await, "");

    // 끝의 '/'를 허용한다
    let url = format!("{}/", server.url);
    let client = Client::new(&url).unwrap();
    upload_text(&client, "hello").await;
    let name = Some("한글 파일.txt".to_string());
    let body = vec![0; 2048].into();
    client.upload("file", name, body, Some(2048)).await.unwrap();

    let file = "방금\tfile\t2KB\t한글 파일.txt\n";
    let text = "방금\ttext\t5B\thello\n";
    let all = stdout(list(Some(&url), &[])).await;
    assert_eq!(all, format!("{file}{text}"));
    let one = stdout(list(Some(&url), &["--limit", "1"])).await;
    assert_eq!(one, file);
}

#[tokio::test]
async fn 기본은_50개() {
    let server = TestServer::start().await;
    let client = Client::new(&server.url).unwrap();
    for _ in 0..51 {
        upload_text(&client, "a").await;
    }
    let all = stdout(list(Some(&server.url), &[])).await;
    assert_eq!(all.lines().count(), 50);
    let all = stdout(list(Some(&server.url), &["--limit", "500"])).await;
    assert_eq!(all.lines().count(), 51);
}

#[tokio::test]
async fn 제어_문자() {
    let server = TestServer::start().await;
    let client = Client::new(&server.url).unwrap();
    let item = upload_text(&client, "a\u{1b}[31mb\nc\td\u{202e}").await;
    // 서버는 바꾸지 않고 주므로 CLI가 처리해야 한다
    assert!(item.preview.unwrap().contains('\u{1b}'));
    let all = stdout(list(Some(&server.url), &[])).await;
    assert!(
        !all.contains(['\u{1b}', '\u{202e}']) && all.contains("[31mb"),
        "{all:?}"
    );
    assert_eq!(all.lines().count(), 1);
    assert_eq!(all.matches('\t').count(), 3);
}

#[tokio::test]
async fn 사용법() {
    for args in [["--limit", "0"], ["--limit", "501"], ["--limit", "a"]] {
        // 주소 설정보다 사용법을 먼저 검사한다
        let output = output(list(None, &args)).await;
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(output.stdout.is_empty() && !output.stderr.is_empty());
    }
}

#[cfg(unix)]
#[tokio::test]
async fn 닫힌_파이프() {
    let server = TestServer::start().await;
    upload_text(&Client::new(&server.url).unwrap(), "a").await;
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let mut command = list(Some(&server.url), &[]);
    command.stdout(writer).stderr(Stdio::piped());
    let output = timeout(
        Duration::from_secs(10),
        command.spawn().unwrap().wait_with_output(),
    );
    let output = output.await.expect("프로세스가 끝나지 않음").unwrap();
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty());
}

#[tokio::test]
async fn 조건_조회와_원본() {
    let server = TestServer::start().await;
    let client = Client::new(&server.url).unwrap();
    let text = upload_text(&client, "본문\r\n").await;
    let mut files = Vec::new();
    for name in ["가 &=#.bin", "b.bin"] {
        let name = Some(name.to_string());
        files.push(client.upload("file", name, "x".into(), None).await.unwrap());
    }

    let found = client.list(&[Kind::Text], None, 500).await.unwrap();
    assert_eq!(found, std::slice::from_ref(&text));
    let kinds = [Kind::Image, Kind::File];
    let found = client.list(&kinds, Some("가 &=#.bin"), 1).await.unwrap();
    assert_eq!(found, [files.remove(0)]);

    let mut response = client.content(&text.id).await.unwrap();
    let chunk = response.chunk().await.unwrap().unwrap();
    assert_eq!(chunk, "본문\r\n".as_bytes());

    let missing = client.content("01890a5d-ac96-774b-bcce-b302099a8057");
    let error = missing.await.unwrap_err();
    // CLI에서는 실행 오류(종료 코드 1)가 된다
    assert!(matches!(CliError::from(error), CliError::Runtime(_)));
    let invalid = client.upload("text", None, vec![0xff].into(), None);
    let error = invalid.await.unwrap_err();
    // CLI에서는 실행 오류(종료 코드 1)가 된다
    assert!(matches!(CliError::from(error), CliError::Runtime(_)));
}

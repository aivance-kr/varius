//! `push` 명령: 실제 바이너리와 서버로 확인한다.

mod common;

use std::{
    ffi::OsStr,
    path::Path,
    process::{Output, Stdio},
    time::Duration,
};

use common::TestServer;
use tokio::{
    io::AsyncWriteExt,
    net::TcpListener,
    process::{Child, Command},
    time::timeout,
};
use vectio::{
    cli::client::Client,
    model::{Item, Kind},
};

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

/// 서버와 작업 디렉터리.
struct Env {
    server: TestServer,
    dir: tempfile::TempDir,
}

impl Env {
    async fn start() -> Self {
        Self {
            server: TestServer::start().await,
            dir: tempfile::tempdir().unwrap(),
        }
    }

    fn write(&self, name: &str, body: &[u8]) {
        std::fs::write(self.dir.path().join(name), body).unwrap();
    }

    /// 작업 디렉터리에서 인자로 보낸다. `stdin`은 비어 있다.
    async fn push<S: AsRef<OsStr>>(&self, args: &[S]) -> Output {
        self.pipe(args, b"").await
    }

    /// `stdin`으로 `input`을 넘긴다.
    async fn pipe<S: AsRef<OsStr>>(&self, args: &[S], input: &[u8]) -> Output {
        let mut child = spawn(&self.server.url, self.dir.path(), args);
        let mut stdin = child.stdin.take().unwrap();
        // 프로세스가 다 읽지 않고 끝나면 쓰기는 실패한다
        let _ = stdin.write_all(input).await;
        drop(stdin);
        finish(child, Duration::from_secs(10)).await
    }

    fn client(&self) -> Client {
        Client::new(&self.server.url).unwrap()
    }

    async fn items(&self) -> Vec<Item> {
        self.client().list(&[], None, 500).await.unwrap()
    }

    /// 성공한 실행이 만든 유일한 항목과 원본. `stderr`도 확인한다.
    async fn sent(&self, output: Output, kind: Kind, label: &str) -> (Item, Vec<u8>) {
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert_eq!(output.status.code(), Some(0), "{stderr}");
        assert!(output.stdout.is_empty());
        assert_eq!(stderr.lines().count(), 1, "{stderr}");
        assert!(stderr.contains(label), "{stderr}");
        let mut items = self.items().await;
        assert_eq!(items.len(), 1);
        let item = items.remove(0);
        assert_eq!(item.kind, kind);
        let mut response = self.client().content(&item.id).await.unwrap();
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.unwrap() {
            body.extend_from_slice(&chunk);
        }
        (item, body)
    }

    /// 항목 없이 `code`로 끝난 실행의 `stderr`.
    async fn failed(&self, output: Output, code: i32) -> String {
        let stderr = failure(output, code);
        assert!(self.items().await.is_empty());
        stderr
    }
}

fn spawn<S: AsRef<OsStr>>(url: &str, dir: &Path, args: &[S]) -> Child {
    Command::new(env!("CARGO_BIN_EXE_vectio"))
        .arg("push")
        .args(args)
        .env("VECTIO_URL", url)
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap()
}

async fn finish(child: Child, limit: Duration) -> Output {
    timeout(limit, child.wait_with_output())
        .await
        .expect("프로세스가 끝나지 않음")
        .unwrap()
}

fn failure(output: Output, code: i32) -> String {
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(code), "{stderr}");
    assert!(output.stdout.is_empty());
    assert!(
        !stderr.is_empty() && !stderr.contains("panicked"),
        "{stderr}"
    );
    stderr
}

#[tokio::test]
async fn 존재하는_파일() {
    let env = Env::start().await;
    // 여러 조각으로 나뉘는 크기
    let body: Vec<u8> = (0..1_000_000u32).map(|n| n as u8).collect();
    env.write("한글 파일.bin", &body);
    let output = env.push(&["한글 파일.bin"]).await;
    let (item, sent) = env.sent(output, Kind::File, "파일").await;
    assert_eq!(item.name.as_deref(), Some("한글 파일.bin"));
    assert!(sent == body);
}

#[tokio::test]
async fn 경로는_이름에_넣지_않는다() {
    let env = Env::start().await;
    env.write("a.txt", b"hi");
    let path = env.dir.path().join("a.txt");
    let output = env.push(&[OsStr::new("--file"), path.as_os_str()]).await;
    let (item, _) = env.sent(output, Kind::File, "파일").await;
    assert_eq!(item.name.as_deref(), Some("a.txt"));
}

#[tokio::test]
async fn 이미지_파일() {
    let env = Env::start().await;
    env.write("shot.png", PNG);
    let output = env.push(&["shot.png"]).await;
    env.sent(output, Kind::Image, "이미지").await;
}

#[tokio::test]
async fn 빈_파일() {
    let env = Env::start().await;
    env.write("empty.txt", b"");
    let output = env.push(&["empty.txt"]).await;
    let (item, body) = env.sent(output, Kind::File, "파일").await;
    assert_eq!(item.size, 0);
    assert!(body.is_empty());
}

#[tokio::test]
async fn 없는_경로는_텍스트() {
    let long = "가".repeat(5_000);
    // 이름이 너무 길거나 파일 아래를 가리켜도 존재하지 않는 경로다
    for value in ["./missing.txt", "a.txt/b", &long] {
        let env = Env::start().await;
        env.write("a.txt", b"hi");
        let output = env.push(&[value]).await;
        let (_, body) = env.sent(output, Kind::Text, "텍스트").await;
        assert_eq!(body, value.as_bytes());
    }
}

#[tokio::test]
async fn 디렉터리() {
    let env = Env::start().await;
    for args in [&["."][..], &["--file", "."]] {
        let stderr = env.failed(env.push(args).await, 1).await;
        assert!(stderr.contains("디렉터리"), "{stderr}");
    }
}

#[cfg(unix)]
#[tokio::test]
async fn 일반_파일이_아닌_경로() {
    let env = Env::start().await;
    let fifo = env.dir.path().join("fifo");
    let status = std::process::Command::new("mkfifo").arg(&fifo).status();
    assert!(status.unwrap().success());
    for args in [&["fifo"][..], &["--file", "fifo"], &["/dev/null"]] {
        env.failed(env.push(args).await, 1).await;
    }
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn 유니코드가_아닌_텍스트() {
    use std::os::unix::ffi::OsStrExt;
    let env = Env::start().await;
    let output = env.push(&[OsStr::from_bytes(b"\xff")]).await;
    env.failed(output, 1).await;
}

#[tokio::test]
async fn 빈_텍스트() {
    let env = Env::start().await;
    for args in [&[""][..], &["--text", ""]] {
        env.failed(env.push(args).await, 1).await;
    }
}

#[tokio::test]
async fn 강제_텍스트() {
    let env = Env::start().await;
    env.write("a.txt", b"hi");
    let output = env.push(&["--text", "./a.txt"]).await;
    let (_, body) = env.sent(output, Kind::Text, "텍스트").await;
    assert_eq!(body, b"./a.txt");
}

#[tokio::test]
async fn 강제_파일이_없음() {
    let env = Env::start().await;
    let output = env.push(&["--file", "missing"]).await;
    env.failed(output, 1).await;
}

#[tokio::test]
async fn 함께_쓸_수_없는_옵션() {
    let env = Env::start().await;
    for args in [
        &["--text", "a", "--file", "b"][..],
        &["값", "--name", "n"],
        &["값", "--text", "a"],
        &["값", "--clipboard"],
        &["--clipboard", "--name", "n"],
        &["a", "b"],
    ] {
        env.failed(env.push(args).await, 2).await;
    }
}

#[tokio::test]
async fn 파이프_텍스트() {
    let env = Env::start().await;
    // 문자가 읽기 단위 경계에 걸린다
    let text = format!("a{}\r\n\n", "한🙂".repeat(50_000));
    let output = env.pipe::<&str>(&[], text.as_bytes()).await;
    let (_, body) = env.sent(output, Kind::Text, "텍스트").await;
    assert!(body == text.as_bytes());
}

#[tokio::test]
async fn 파이프_이미지() {
    let env = Env::start().await;
    let mut png = PNG.to_vec();
    // 이미지는 텍스트 상한을 적용받지 않는다
    png.resize(3 << 20, 7);
    let output = env.pipe::<&str>(&[], &png).await;
    let (_, body) = env.sent(output, Kind::Image, "이미지").await;
    assert!(body == png);
}

#[tokio::test]
async fn 나눠_쓴_시그니처() {
    let env = Env::start().await;
    let mut child = spawn::<&str>(&env.server.url, env.dir.path(), &[]);
    let mut stdin = child.stdin.take().unwrap();
    for byte in PNG {
        stdin.write_all(&[*byte]).await.unwrap();
        stdin.flush().await.unwrap();
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    drop(stdin);
    let output = finish(child, Duration::from_secs(10)).await;
    let (_, body) = env.sent(output, Kind::Image, "이미지").await;
    assert_eq!(body, PNG);
}

#[tokio::test]
async fn 파이프_바이너리() {
    let env = Env::start().await;
    let stderr = env.failed(env.pipe::<&str>(&[], &[0xff, 0]).await, 1).await;
    assert!(stderr.contains("--name"), "{stderr}");
}

#[tokio::test]
async fn 파이프_이름() {
    let env = Env::start().await;
    let output = env.pipe(&["--name", "a.bin"], &[0xff, 0]).await;
    let (item, body) = env.sent(output, Kind::File, "파일").await;
    assert_eq!(item.name.as_deref(), Some("a.bin"));
    assert_eq!(body, [0xff, 0]);
}

#[tokio::test]
async fn 파이프_큰_파일() {
    let env = Env::start().await;
    let body: Vec<u8> = (0..5_000_000u32).map(|n| n as u8).collect();
    let output = env.pipe(&["--name", "a.bin"], &body).await;
    let (_, sent) = env.sent(output, Kind::File, "파일").await;
    assert!(sent == body);
}

#[tokio::test]
async fn 텍스트_상한() {
    let env = Env::start().await;
    let mut text = "a".repeat((1 << 20) + 1);
    let stderr = env
        .failed(env.pipe::<&str>(&[], text.as_bytes()).await, 1)
        .await;
    assert!(stderr.contains("1MB"), "{stderr}");

    text.pop();
    let output = env.pipe::<&str>(&[], text.as_bytes()).await;
    let (item, _) = env.sent(output, Kind::Text, "텍스트").await;
    assert_eq!(item.size, 1 << 20);
}

#[tokio::test]
async fn 끝나지_않는_텍스트는_상한에서_멈춘다() {
    let env = Env::start().await;
    let mut child = spawn::<&str>(&env.server.url, env.dir.path(), &[]);
    let mut stdin = child.stdin.take().unwrap();
    let _ = stdin.write_all(&vec![b'a'; 2 << 20]).await;
    let output = finish(child, Duration::from_secs(5)).await;
    env.failed(output, 1).await;
    drop(stdin);
}

#[tokio::test]
async fn 빈_파이프() {
    let env = Env::start().await;
    for args in [&[][..], &["--name", "a.bin"]] {
        env.failed(env.push(args).await, 1).await;
    }
}

#[tokio::test]
async fn 인자가_있으면_표준_입력을_읽지_않는다() {
    for args in [&["hello"][..], &["--text", "hello"]] {
        let env = Env::start().await;
        let mut child = spawn(&env.server.url, env.dir.path(), args);
        let stdin = child.stdin.take().unwrap();
        let output = finish(child, Duration::from_secs(5)).await;
        let (_, body) = env.sent(output, Kind::Text, "텍스트").await;
        assert_eq!(body, b"hello");
        drop(stdin);
    }
}

#[tokio::test]
async fn 전송에_실패하면_열린_표준_입력을_기다리지_않는다() {
    // 응답 없이 연결을 닫는 허브
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let hub = tokio::spawn(async move { drop(listener.accept().await.unwrap()) });
    let dir = tempfile::tempdir().unwrap();
    let mut child = spawn(&url, dir.path(), &["--name", "a.log"]);
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(b"line\n").await.unwrap();
    stdin.flush().await.unwrap();
    let output = finish(child, Duration::from_secs(5)).await;
    failure(output, 1);
    hub.await.unwrap();
    drop(stdin);
}

#[tokio::test]
async fn 출력에_제어_문자가_없다() {
    let env = Env::start().await;
    let output = env.pipe(&["--name", "a\u{202e}b.bin"], b"x").await;
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(0), "{stderr}");
    assert!(!stderr.contains('\u{202e}'), "{stderr:?}");
}

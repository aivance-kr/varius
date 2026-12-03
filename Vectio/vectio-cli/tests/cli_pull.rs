//! `pull` 명령: 실제 바이너리와 서버로 확인한다.

mod common;

use std::{
    ffi::OsStr,
    path::Path,
    process::{Output, Stdio},
    time::Duration,
};

use common::{TestServer, item};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    process::Command,
    time::timeout,
};
use vectio_core::model::{Item, ItemList, Kind};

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

    async fn text(&self, body: &[u8]) -> Item {
        item(self.server.upload("text", None, body.to_vec()).await).await
    }

    async fn file(&self, name: &str, body: &[u8]) -> Item {
        item(self.server.upload("file", Some(name), body.to_vec()).await).await
    }

    async fn pull<S: AsRef<OsStr>>(&self, args: &[S]) -> Output {
        output_of(command(&self.server.url, self.dir.path(), args)).await
    }

    fn write(&self, name: &str, body: &[u8]) {
        std::fs::write(self.dir.path().join(name), body).unwrap();
    }

    fn read(&self, name: &str) -> Vec<u8> {
        std::fs::read(self.dir.path().join(name)).unwrap()
    }

    fn names(&self) -> Vec<String> {
        names(self.dir.path())
    }
}

/// 디렉터리에 있는 이름. 남은 임시 파일도 포함한다.
fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn command<S: AsRef<OsStr>>(url: &str, dir: &Path, args: &[S]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_vectio"));
    command.arg("pull").args(args);
    prepare(&mut command, url, dir);
    command
}

fn prepare(command: &mut Command, url: &str, dir: &Path) {
    command
        .env("VECTIO_URL", url)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
}

async fn output_of(mut command: Command) -> Output {
    let child = command.spawn().unwrap();
    timeout(Duration::from_secs(10), child.wait_with_output())
        .await
        .expect("프로세스가 끝나지 않음")
        .unwrap()
}

/// 성공한 실행의 `stdout`.
fn success(output: Output) -> Vec<u8> {
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(0), "{stderr}");
    output.stdout
}

/// 파일을 저장한 실행의 `stderr`.
fn saved(output: Output) -> String {
    let stderr = String::from_utf8(output.stderr.clone()).unwrap();
    assert!(success(output).is_empty());
    assert_eq!(stderr.lines().count(), 1, "{stderr}");
    stderr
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

/// 목록에는 `name`인 파일 하나를, 원본에는 `content`를 원시 응답으로 주는 가짜 허브.
///
/// `hold`면 원본을 보낸 뒤 연결을 닫지 않는다.
async fn fake(name: &str, content: &'static str, hold: bool) -> String {
    let list = ItemList {
        items: vec![Item {
            id: "01890a5d-ac96-774b-bcce-b302099a8057".to_string(),
            kind: Kind::File,
            name: Some(name.to_string()),
            size: 100,
            mime: "application/octet-stream".to_string(),
            preview: None,
            created_at: 0,
            expires_at: u64::MAX,
        }],
        next_before: None,
    };
    let list = serde_json::to_string(&list).unwrap();
    let list = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n{list}",
        list.len()
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let mut held = Vec::new();
        loop {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n") {
                let byte = stream.read_u8().await.unwrap();
                request.push(byte);
            }
            let request = String::from_utf8(request).unwrap();
            let is_content = request.lines().next().unwrap().contains("/content");
            let response = if is_content { content } else { &list };
            stream.write_all(response.as_bytes()).await.unwrap();
            if hold && is_content {
                held.push(stream);
            }
        }
    });
    url
}

/// 알린 길이보다 짧은 원본.
const SHORT: &str = "HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\npartial";

#[tokio::test]
async fn 최신_텍스트() {
    let env = Env::start().await;
    let stderr = failure(env.pull::<&str>(&[]).await, 1);
    assert!(stderr.contains("텍스트"), "{stderr}");

    env.text(b"old").await;
    let text = "한글\r\n\n끝 \u{1f600}".as_bytes();
    env.text(text).await;
    env.file("a.txt", b"file").await;
    assert_eq!(success(env.pull::<&str>(&[]).await), text);
    assert!(env.names().is_empty());
}

#[tokio::test]
async fn 여러_조각으로_오는_텍스트() {
    let env = Env::start().await;
    let text = "가나다\r\n".repeat(90_000);
    env.text(text.as_bytes()).await;
    assert!(success(env.pull::<&str>(&[]).await) == text.as_bytes());
}

#[cfg(unix)]
#[tokio::test]
async fn 닫힌_파이프() {
    let env = Env::start().await;
    env.text(&vec![b'a'; 1 << 20]).await;
    let (reader, writer) = std::io::pipe().unwrap();
    let mut command = command::<&str>(&env.server.url, env.dir.path(), &[]);
    command.stdout(writer);
    let child = command.spawn().unwrap();
    // 부모에 남은 쓰기 쪽도 닫는다
    drop(command);
    drop(reader);
    let output = timeout(Duration::from_secs(10), child.wait_with_output());
    let output = output.await.expect("프로세스가 끝나지 않음").unwrap();
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty(), "{:?}", output.stderr);
}

#[tokio::test]
async fn 파일_저장() {
    let env = Env::start().await;
    // 여러 조각으로 나뉘는 크기
    let body: Vec<u8> = (0..1_000_000u32).map(|n| n as u8).collect();
    env.file("한글.bin", b"old").await;
    env.file("한글.bin", &body).await;
    env.file("other.bin", b"other").await;
    let stderr = saved(env.pull(&["--file", "한글.bin"]).await);
    assert!(stderr.contains("한글.bin"), "{stderr}");
    assert_eq!(env.names(), ["한글.bin"]);
    assert!(env.read("한글.bin") == body);

    // NFD로 찾아도 서버의 NFC 이름으로 저장한다
    std::fs::remove_file(env.dir.path().join("한글.bin")).unwrap();
    let nfd = "\u{1112}\u{1161}\u{11ab}\u{1100}\u{1173}\u{11af}.bin";
    saved(env.pull(&["--file", nfd]).await);
    assert_eq!(env.names(), ["한글.bin"]);
}

#[tokio::test]
async fn 공백_든_이름은_따옴표_없이도_받는다() {
    let env = Env::start().await;
    env.file("Tab 1 widget.png", PNG).await;
    // 셸이 쪼갠 단어들을 공백 하나로 이어 이름으로 쓴다. 뒤의 옵션은 그대로 옵션이다
    saved(
        env.pull(&["--file", "Tab", "1", "widget.png", "--force"])
            .await,
    );
    // 저장 이름은 공백이 밑줄이 된다
    assert_eq!(env.read("Tab_1_widget.png"), PNG);
}

#[tokio::test]
async fn 공백이_있는_이름은_밑줄로_저장() {
    let env = Env::start().await;
    env.file("Tab 1 widget.png", PNG).await;
    let stderr = saved(env.pull(&["--file", "Tab 1 widget.png"]).await);
    assert!(stderr.contains("Tab_1_widget.png"), "{stderr}");
    assert_eq!(env.names(), ["Tab_1_widget.png"]);
    assert_eq!(env.read("Tab_1_widget.png"), PNG);
}

#[tokio::test]
async fn 이미지와_빈_파일() {
    let env = Env::start().await;
    let image = env.file("shot.png", PNG).await;
    assert_eq!(image.kind, Kind::Image);
    saved(env.pull(&["--file", "shot.png"]).await);
    assert_eq!(env.read("shot.png"), PNG);

    env.file("empty.txt", b"").await;
    saved(env.pull(&["--file", "empty.txt"]).await);
    assert_eq!(env.read("empty.txt"), b"");
}

#[tokio::test]
async fn 없는_파일() {
    let env = Env::start().await;
    env.text(b"a.txt").await;
    env.file("a.txt.bak", b"x").await;
    let stderr = failure(env.pull(&["--file", "a.txt"]).await, 1);
    assert!(stderr.contains("a.txt"), "{stderr}");
    assert!(env.names().is_empty());
}

#[tokio::test]
async fn 덮어쓰기_방지() {
    let env = Env::start().await;
    env.file("a.txt", b"new").await;
    env.write("a.txt", b"old");
    let stderr = failure(env.pull(&["--file", "a.txt"]).await, 1);
    assert!(stderr.contains("--force"), "{stderr}");
    assert_eq!(env.read("a.txt"), b"old");
    assert_eq!(env.names(), ["a.txt"]);

    saved(env.pull(&["--file", "a.txt", "--force"]).await);
    assert_eq!(env.read("a.txt"), b"new");
    assert_eq!(env.names(), ["a.txt"]);
}

#[tokio::test]
async fn 디렉터리는_덮어쓰지_않는다() {
    let env = Env::start().await;
    env.file("a", b"new").await;
    std::fs::create_dir(env.dir.path().join("a")).unwrap();
    for args in [&["--file", "a"][..], &["--file", "a", "--force"]] {
        failure(env.pull(args).await, 1);
        assert_eq!(env.names(), ["a"]);
        assert!(names(&env.dir.path().join("a")).is_empty());
    }
}

#[cfg(unix)]
#[tokio::test]
async fn 일반_파일이_아니면_덮어쓰지_않는다() {
    use std::os::unix::{fs::FileTypeExt, net::UnixListener};
    let env = Env::start().await;
    env.file("a", b"new").await;
    let path = env.dir.path().join("a");
    let _socket = UnixListener::bind(&path).unwrap();
    failure(env.pull(&["--file", "a", "--force"]).await, 1);
    let metadata = std::fs::symlink_metadata(&path).unwrap();
    assert!(metadata.file_type().is_socket());
    assert_eq!(env.names(), ["a"]);
}

#[cfg(unix)]
#[tokio::test]
async fn 심볼릭_링크의_대상은_바꾸지_않는다() {
    let env = Env::start().await;
    env.file("link", b"new").await;
    env.write("target", b"old");
    // 대상이 없는 링크도 있는 것으로 본다
    std::os::unix::fs::symlink("missing", env.dir.path().join("link")).unwrap();
    failure(env.pull(&["--file", "link"]).await, 1);
    assert_eq!(env.names(), ["link", "target"]);

    std::fs::remove_file(env.dir.path().join("link")).unwrap();
    std::os::unix::fs::symlink("target", env.dir.path().join("link")).unwrap();
    saved(env.pull(&["--file", "link", "--force"]).await);
    assert_eq!(env.read("target"), b"old");
    assert_eq!(env.read("link"), b"new");
}

#[tokio::test]
async fn output() {
    let env = Env::start().await;
    env.file("a.txt", b"body").await;
    let pull = async |output: &str| env.pull(&["--file", "a.txt", "--output", output]).await;

    let stderr = saved(pull("b.txt").await);
    assert!(stderr.contains("b.txt"), "{stderr}");
    assert_eq!(env.read("b.txt"), b"body");

    let sub = env.dir.path().join("sub");
    std::fs::create_dir(&sub).unwrap();
    saved(pull("sub").await);
    assert_eq!(names(&sub), ["a.txt"]);
    saved(pull("sub/c.txt").await);
    saved(pull(sub.join("d.txt").to_str().unwrap()).await);
    assert_eq!(names(&sub), ["a.txt", "c.txt", "d.txt"]);

    // 없는 디렉터리는 만들지 않는다
    for missing in ["missing/a.txt", "missing/"] {
        failure(pull(missing).await, 1);
    }
    assert_eq!(env.names(), ["b.txt", "sub"]);
}

#[cfg(unix)]
#[tokio::test]
async fn 권한() {
    use std::os::unix::fs::PermissionsExt;
    let env = Env::start().await;
    env.file("a.txt", b"body").await;
    let mut command = Command::new("sh");
    command
        .args(["-c", "umask 022; exec \"$0\" \"$@\""])
        .arg(env!("CARGO_BIN_EXE_vectio"))
        .args(["pull", "--file", "a.txt"]);
    prepare(&mut command, &env.server.url, env.dir.path());
    saved(output_of(command).await);
    let metadata = std::fs::metadata(env.dir.path().join("a.txt")).unwrap();
    assert_eq!(metadata.permissions().mode() & 0o7777, 0o644);
}

#[tokio::test]
async fn 중단된_전송() {
    let url = fake("a.txt", SHORT, false).await;
    let dir = tempfile::tempdir().unwrap();
    failure(
        output_of(command(&url, dir.path(), &["--file", "a.txt"])).await,
        1,
    );
    assert!(names(dir.path()).is_empty());

    // 교체하려던 파일도 그대로 남긴다
    std::fs::write(dir.path().join("a.txt"), b"old").unwrap();
    let args = ["--file", "a.txt", "--force"];
    failure(output_of(command(&url, dir.path(), &args)).await, 1);
    assert_eq!(names(dir.path()), ["a.txt"]);
    assert_eq!(std::fs::read(dir.path().join("a.txt")).unwrap(), b"old");
}

#[cfg(unix)]
#[tokio::test]
async fn 종료_신호() {
    let url = fake("a.txt", SHORT, true).await;
    for signal in ["INT", "TERM"] {
        let dir = tempfile::tempdir().unwrap();
        let child = command(&url, dir.path(), &["--file", "a.txt"])
            .spawn()
            .unwrap();
        common::eventually("임시 파일 생성", || !names(dir.path()).is_empty()).await;
        let pid = child.id().unwrap().to_string();
        let status = Command::new("kill").args(["-s", signal, &pid]).status();
        assert!(status.await.unwrap().success());
        let output = timeout(Duration::from_secs(5), child.wait_with_output());
        failure(output.await.expect("끝나지 않음").unwrap(), 1);
        assert!(names(dir.path()).is_empty(), "{signal}");
    }
}

#[tokio::test]
async fn 서버가_준_경로를_쓰지_않는다() {
    const BODY: &str = "HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nbody";
    let url = fake("../../evil\u{1b}.txt", BODY, false).await;
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("a/b");
    std::fs::create_dir_all(&dir).unwrap();
    let args = ["--file", "../../evil\u{1b}.txt"];
    let stderr = saved(output_of(command(&url, &dir, &args)).await);
    assert!(!stderr.contains('\u{1b}'), "{stderr:?}");
    assert_eq!(names(&dir), ["evil.txt"]);
    assert_eq!(names(root.path()), ["a"]);
}

#[tokio::test]
async fn 요청하지_않은_이름으로_저장하지_않는다() {
    const BODY: &str = "HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nbody";
    let url = fake(".envrc", BODY, false).await;
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(".envrc"), b"old").unwrap();
    let args = ["--file", "a.txt", "--force"];
    failure(output_of(command(&url, dir.path(), &args)).await, 1);
    assert_eq!(names(dir.path()), [".envrc"]);
    let body = std::fs::read(dir.path().join(".envrc")).unwrap();
    assert_eq!(body, b"old");
}

#[tokio::test]
async fn 사용법() {
    let dir = tempfile::tempdir().unwrap();
    for args in [
        &["--force"][..],
        &["--output", "a"],
        &["--clipboard", "--force"],
        &["--clipboard", "--output", "a"],
        &["--file", "a", "--clipboard"],
        &["a"],
    ] {
        // 주소 설정보다 사용법을 먼저 검사한다
        failure(output_of(command("", dir.path(), args)).await, 2);
    }
}

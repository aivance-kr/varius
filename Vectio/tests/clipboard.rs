//! OS 클립보드 push·pull: 메모리 대역으로 확인한다.

mod common;

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use common::{TestServer, item};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};
use vectio::{
    cli::{
        CliError,
        client::Client,
        clipboard::{
            Clip, Clipboard, OpenClipboard, png_to_rgba, pull_clipboard, push_clipboard,
            rgba_to_png,
        },
    },
    model::{Item, ItemList, Kind},
};

/// 메모리 클립보드. 열렸는지도 기록한다.
#[derive(Clone, Default)]
struct Memory {
    clip: Arc<Mutex<Option<Clip>>>,
    opened: Arc<AtomicBool>,
}

impl Memory {
    fn with(clip: Clip) -> Self {
        let memory = Self::default();
        *memory.clip.lock().unwrap() = Some(clip);
        memory
    }

    fn open(&self) -> OpenClipboard {
        let memory = self.clone();
        Box::new(move || {
            memory.opened.store(true, Ordering::SeqCst);
            Ok(Box::new(memory) as Box<dyn Clipboard>)
        })
    }

    fn get(&self) -> Option<Clip> {
        self.clip.lock().unwrap().clone()
    }

    fn opened(&self) -> bool {
        self.opened.load(Ordering::SeqCst)
    }
}

impl Clipboard for Memory {
    fn read(&mut self) -> Result<Clip, CliError> {
        self.get()
            .ok_or_else(|| CliError::Runtime("클립보드가 비어 있습니다".to_string()))
    }

    fn write(&mut self, clip: Clip) -> Result<(), CliError> {
        *self.clip.lock().unwrap() = Some(clip);
        Ok(())
    }
}

fn message(e: CliError) -> String {
    match e {
        CliError::Runtime(m) => m,
        CliError::Usage(m) => panic!("사용법 오류가 아니어야 한다: {m}"),
    }
}

/// 2×2 RGBA 픽셀.
fn pixels() -> Vec<u8> {
    (0..16).map(|i| i * 15).collect()
}

async fn latest(client: &Client) -> Item {
    client.list(&[], None, 1).await.unwrap().remove(0)
}

#[tokio::test]
async fn 이미지_전송() {
    let server = TestServer::start().await;
    let client = Client::new(&server.url).unwrap();
    let png = rgba_to_png(2, 2, &pixels()).unwrap();
    let memory = Memory::with(Clip::Png(png.clone()));
    push_clipboard(&client, memory.open()).await.unwrap();
    let item = latest(&client).await;
    assert_eq!(item.kind, Kind::Image);
    assert_eq!(item.mime, "image/png");
    assert_eq!(item.size, png.len() as u64);
}

#[tokio::test]
async fn 텍스트_전송() {
    let server = TestServer::start().await;
    let client = Client::new(&server.url).unwrap();
    let memory = Memory::with(Clip::Text("한글 \u{1f600}".to_string()));
    push_clipboard(&client, memory.open()).await.unwrap();
    let item = latest(&client).await;
    assert_eq!(item.kind, Kind::Text);
    let body = client
        .content(&item.id)
        .await
        .unwrap()
        .bytes()
        .await
        .unwrap();
    assert_eq!(&body[..], "한글 \u{1f600}".as_bytes());
}

#[tokio::test]
async fn 빈_텍스트는_오류() {
    let server = TestServer::start().await;
    let client = Client::new(&server.url).unwrap();
    let memory = Memory::with(Clip::Text(String::new()));
    let error = message(push_clipboard(&client, memory.open()).await.unwrap_err());
    assert!(error.contains("비어"), "{error}");
    assert!(client.list(&[], None, 1).await.unwrap().is_empty());
}

#[tokio::test]
async fn 최신_텍스트나_png를_넣고_파일은_무시() {
    let server = TestServer::start().await;
    let client = Client::new(&server.url).unwrap();

    item(
        server
            .upload("text", None, "한글".as_bytes().to_vec())
            .await,
    )
    .await;
    item(server.upload("file", Some("a.txt"), b"file".to_vec()).await).await;
    let memory = Memory::default();
    pull_clipboard(&client, memory.open()).await.unwrap();
    assert_eq!(memory.get(), Some(Clip::Text("한글".to_string())));

    let png = rgba_to_png(2, 2, &pixels()).unwrap();
    item(server.upload("file", None, png).await).await;
    item(server.upload("file", Some("b.txt"), b"file".to_vec()).await).await;
    let memory = Memory::default();
    pull_clipboard(&client, memory.open()).await.unwrap();
    let Some(Clip::Png(got)) = memory.get() else {
        panic!("PNG가 들어가야 한다");
    };
    assert_eq!(png_to_rgba(&got).unwrap(), (2, 2, pixels()));
}

#[tokio::test]
async fn jpeg는_클립보드를_열지_않고_오류() {
    let server = TestServer::start().await;
    let client = Client::new(&server.url).unwrap();
    item(
        server
            .upload(
                "file",
                Some("p.jpg"),
                b"\xff\xd8\xff\xe0\0\x10JFIF\0".to_vec(),
            )
            .await,
    )
    .await;
    let memory = Memory::default();
    let error = message(pull_clipboard(&client, memory.open()).await.unwrap_err());
    assert!(error.contains("pull --file"), "{error}");
    assert!(!memory.opened());
}

#[tokio::test]
async fn 허브가_비면_오류() {
    let server = TestServer::start().await;
    let client = Client::new(&server.url).unwrap();
    let memory = Memory::default();
    pull_clipboard(&client, memory.open()).await.unwrap_err();
    assert!(!memory.opened());
}

const LIMIT: u64 = 100 << 20;

/// 목록에 PNG 항목 하나를 내주는 가짜 서버. 본문 요청이 왔는지 기록한다.
/// `size`는 목록에 적는 크기, `body`는 본문으로 보낼 바이트 수(`Content-Length` 없이 연결을 닫아 끝낸다).
async fn fake(size: u64, body: u64) -> (String, Arc<AtomicBool>) {
    let list = ItemList {
        items: vec![Item {
            id: "01890a5d-ac96-774b-bcce-b302099a8057".to_string(),
            kind: Kind::Image,
            name: Some("big.png".to_string()),
            size,
            mime: "image/png".to_string(),
            preview: None,
            created_at: 0,
            expires_at: u64::MAX,
        }],
        next_before: None,
    };
    let list = serde_json::to_string(&list).unwrap();
    let list = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{list}",
        list.len()
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let requested = Arc::new(AtomicBool::new(false));
    let flag = requested.clone();
    tokio::spawn(async move {
        loop {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n") {
                request.push(stream.read_u8().await.unwrap());
            }
            let request = String::from_utf8(request).unwrap();
            if !request.lines().next().unwrap().contains("/content") {
                stream.write_all(list.as_bytes()).await.unwrap();
                continue;
            }
            flag.store(true, Ordering::SeqCst);
            tokio::spawn(async move {
                let head =
                    "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nConnection: close\r\n\r\n";
                if stream.write_all(head.as_bytes()).await.is_err() {
                    return;
                }
                let chunk = vec![0u8; 64 * 1024];
                let mut sent = 0;
                while sent < body {
                    if stream.write_all(&chunk).await.is_err() {
                        return;
                    }
                    sent += chunk.len() as u64;
                }
            });
        }
    });
    (url, requested)
}

#[tokio::test]
async fn 목록_크기가_상한을_넘으면_본문을_받지_않음() {
    let (url, requested) = fake(LIMIT + 1, 0).await;
    let client = Client::new(&url).unwrap();
    let memory = Memory::default();
    let error = message(pull_clipboard(&client, memory.open()).await.unwrap_err());
    assert!(error.contains("100"), "{error}");
    assert!(!requested.load(Ordering::SeqCst));
    assert!(!memory.opened());
}

#[tokio::test]
async fn 크기보다_많이_보내도_상한에서_중단() {
    let (url, requested) = fake(10, LIMIT * 2).await;
    let client = Client::new(&url).unwrap();
    let memory = Memory::default();
    let error = message(pull_clipboard(&client, memory.open()).await.unwrap_err());
    assert!(error.contains("100"), "{error}");
    assert!(requested.load(Ordering::SeqCst));
    assert!(!memory.opened());
}

#[test]
fn png_왕복() {
    let png = rgba_to_png(2, 2, &pixels()).unwrap();
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert_eq!(png_to_rgba(&png).unwrap(), (2, 2, pixels()));
}

#[test]
fn 너무_큰_png는_오류() {
    let png = rgba_to_png(16385, 1, &vec![0; 16385 * 4]).unwrap();
    png_to_rgba(&png).unwrap_err();
}

#[test]
fn rgba_길이가_맞지_않으면_오류() {
    rgba_to_png(2, 2, &[0; 15]).unwrap_err();
    rgba_to_png(2, 2, &[0; 17]).unwrap_err();
    rgba_to_png(usize::MAX, 2, &[]).unwrap_err();
}

#[tokio::test]
async fn 클립보드를_열지_못하면_안내() {
    let server = TestServer::start().await;
    let client = Client::new(&server.url).unwrap();
    item(server.upload("text", None, b"text".to_vec()).await).await;
    let fail = || -> OpenClipboard {
        Box::new(|| Err(CliError::Runtime("디스플레이가 없습니다".to_string())))
    };
    // 실행 오류(코드 1)여야 하고, 클립보드 없이 쓸 수 있는 명령을 안내해야 한다
    let push = message(push_clipboard(&client, fail()).await.unwrap_err());
    assert!(push.contains("| vectio push"), "{push}");
    assert!(push.contains("vectio push <파일>"), "{push}");
    let pull = message(pull_clipboard(&client, fail()).await.unwrap_err());
    assert!(pull.contains("`vectio pull`"), "{pull}");
    assert!(pull.contains("vectio pull --file <이름>"), "{pull}");
}

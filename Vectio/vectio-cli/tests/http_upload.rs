//! 업로드 API와 서버 기동·종료.

mod common;

use std::{net::SocketAddr, time::Duration};

use common::{BOUNDARY, TestServer, client, config, error_code, eventually, field, item, read_all};
use reqwest::multipart::{Form, Part};
use tokio::{
    io::AsyncWriteExt,
    net::{TcpListener, TcpStream},
};
use vectio_cli::server::{ServeError, Server};
use vectio_core::model::Kind;

const KB: usize = 1024;

fn content(body: &[u8]) -> Part {
    Part::bytes(body.to_vec())
}

async fn assert_error(r: reqwest::Response, status: u16, code: &str) {
    assert_eq!(r.status(), status);
    assert_eq!(error_code(r).await, code);
}

#[tokio::test]
async fn 텍스트와_파일_업로드() {
    let s = TestServer::start().await;
    let text = item(s.upload("text", Some("무시.txt"), "한글🙂".into()).await).await;
    assert_eq!((text.kind, text.size, text.name), (Kind::Text, 10, None));
    assert_eq!(text.preview.as_deref(), Some("한글🙂"));

    let file = item(s.upload("file", Some("../a.txt"), vec![0xff; 3]).await).await;
    assert_eq!((file.kind, file.size), (Kind::File, 3));
    assert_eq!(file.name.as_deref(), Some("a.txt"));

    let image = item(s.upload("file", None, b"\x89PNG\r\n\x1a\n".to_vec()).await).await;
    assert_eq!(image.kind, Kind::Image);
    assert!(image.name.unwrap().starts_with("image-"));

    // 쓸 수 없는 이름은 없는 것으로 본다
    let unnamed = item(s.upload("file", Some(".."), vec![1]).await).await;
    assert!(unnamed.name.unwrap().starts_with("file-"));
    assert_eq!(s.entries("items"), 4);
}

#[tokio::test]
async fn 빈_파일_업로드() {
    let s = TestServer::start().await;
    let file = item(s.upload("file", Some("empty.txt"), Vec::new()).await).await;
    assert_eq!((file.kind, file.size), (Kind::File, 0));
}

#[tokio::test]
async fn 큰_파일을_그대로_저장() {
    let s = TestServer::start().await;
    let body: Vec<u8> = (0..20 * KB * KB).map(|i| (i % 251) as u8).collect();
    let file = item(s.upload("file", Some("big"), body.clone()).await).await;
    let path = s.dir.path().join("data/items").join(file.id).join("data");
    assert!(std::fs::read(path).unwrap() == body);
}

#[tokio::test]
async fn content_뒤의_필드는_읽지_않음() {
    let s = TestServer::start().await;
    let form = Form::new().text("kind", "text");
    let form = form.part("content", content(b"a")).text("name", "b");
    assert_eq!(item(s.post(form).await).await.size, 1);
}

#[tokio::test]
async fn 필드_순서_오류() {
    let s = TestServer::start().await;
    let kind = |value: &'static str| Form::new().text("kind", value);
    let forms = [
        Form::new()
            .part("content", content(b"a"))
            .text("kind", "file"),
        Form::new().text("name", "a").text("kind", "file"),
        kind("file")
            .text("other", "x")
            .part("content", content(b"a")),
        kind("file").text("kind", "file"),
        kind("file").text("name", "a").text("name", "b"),
        kind("image").part("content", content(b"a")),
        kind("").part("content", content(b"a")),
        kind("file").part("name", content(&[0xff])),
        kind("file").text("name", "a"),
        kind("file"),
    ];
    for form in forms {
        assert_error(s.post(form).await, 400, "INVALID_REQUEST").await;
    }

    let plain = client().post(s.items_url()).body("{}");
    assert_error(plain.send().await.unwrap(), 400, "INVALID_REQUEST").await;
    assert_eq!(s.entries("items"), 0);
}

#[tokio::test]
async fn 긴_필드() {
    let s = TestServer::start().await;
    let long_kind = s.upload(&"a".repeat(17), None, vec![1]).await;
    assert_error(long_kind, 400, "INVALID_REQUEST").await;
    let long_name = s.upload("file", Some(&"a".repeat(4097)), vec![1]).await;
    assert_error(long_name, 400, "INVALID_REQUEST").await;
    let name = item(s.upload("file", Some(&"a".repeat(4096)), vec![1]).await).await;
    assert_eq!(name.name.unwrap().len(), 255);
}

#[tokio::test]
async fn 상한() {
    let s = TestServer::with(|c| {
        c.limits.max_file = KB as u64;
        c.limits.max_text = 10;
    })
    .await;
    let ok = item(s.upload("file", None, vec![1; KB]).await).await;
    assert_eq!(ok.size, KB as u64);
    for size in [KB + 1, KB + 64 * KB + 1, 1024 * KB] {
        let r = s.upload("file", None, vec![1; size]).await;
        assert_error(r, 413, "ITEM_TOO_LARGE").await;
    }
    let text = s.upload("text", None, vec![b'a'; 11]).await;
    assert_error(text, 413, "ITEM_TOO_LARGE").await;
    eventually("임시 파일 회수", || s.entries("tmp") == 0).await;
}

#[tokio::test]
async fn 본문_한도를_필드_앞에서_넘어도_같은_코드() {
    let s = TestServer::with(|c| {
        c.limits.max_file = KB as u64;
        c.limits.max_text = KB as u64;
    })
    .await;
    // 첫 경계 앞의 서문만으로 본문 한도(1KB+64KB)를 넘긴다
    let body = vec![b'x'; 100 * KB];
    let mut stream = s.raw_upload(body.len(), &body).await;
    let response = read_all(&mut stream).await;
    assert!(response.starts_with("HTTP/1.1 413"), "{response}");
    assert!(response.contains("ITEM_TOO_LARGE"));
}

#[tokio::test]
async fn 필드_앞부분을_끝없이_보내면_거부() {
    let s = TestServer::start().await;
    let length = 60 * KB * KB;
    let mut stream = s.raw_upload(length, b"").await;
    let chunk = vec![b'x'; 64 * KB];
    let mut sent = 0;
    // 서버가 끊으면 쓰기가 실패한다. 응답은 연결 재설정으로 사라질 수 있어 확인하지 않는다
    while sent < length && stream.write_all(&chunk).await.is_ok() {
        sent += chunk.len();
    }
    assert!(sent < length / 2, "{sent}바이트를 받음");
    // 서버는 계속 동작한다
    item(s.upload("text", None, vec![b'a']).await).await;
}

#[tokio::test]
async fn 전체_상한() {
    let s = TestServer::with(|c| c.limits.max_total = 10).await;
    item(s.upload("file", None, vec![1; 6]).await).await;
    let full = s.upload("file", None, vec![1; 5]).await;
    assert_error(full, 507, "STORAGE_FULL").await;
    item(s.upload("file", None, vec![1; 4]).await).await;
}

#[tokio::test]
async fn 잘못된_텍스트() {
    let s = TestServer::start().await;
    let r = s.upload("text", None, vec![b'a', 0xff]).await;
    assert_error(r, 422, "INVALID_TEXT").await;
    assert_eq!(s.entries("items"), 0);
}

#[tokio::test]
async fn 유휴() {
    let s = TestServer::with(|c| c.idle = Duration::from_millis(200)).await;
    let kind = field("kind", "file");
    let in_content = format!("{kind}\r\n{}", field("content", "abc"));
    // 본문, 필드 값, 필드 헤더 어디에서 멈추든 같다
    let in_value = field("kind", "fi");
    let in_header = format!("{kind}\r\n--{BOUNDARY}\r\nContent-Dis");
    for body in [in_content, in_value, in_header, String::new()] {
        let mut stream = s.raw_upload(1000, body.as_bytes()).await;
        let response = read_all(&mut stream).await;
        assert!(response.starts_with("HTTP/1.1 408"), "{body}: {response}");
        assert!(response.contains("UPLOAD_TIMEOUT"));
    }
    eventually("임시 파일 회수", || s.entries("tmp") == 0).await;
}

#[tokio::test]
async fn 연결_끊김_회수() {
    let s = TestServer::start().await;
    let body = format!("{}\r\n{}", field("kind", "file"), field("content", "abc"));
    let stream = s.raw_upload(1000, body.as_bytes()).await;
    eventually("수신 시작", || s.entries("tmp") == 1).await;
    drop(stream);
    eventually("임시 파일 회수", || s.entries("tmp") == 0).await;
    assert_eq!(s.entries("items"), 0);
}

#[tokio::test]
async fn 없는_경로와_메서드() {
    let s = TestServer::start().await;
    let missing = client().get(format!("{}/nope", s.url)).send().await;
    assert_error(missing.unwrap(), 404, "NOT_FOUND").await;

    let method = client().patch(s.items_url()).send().await.unwrap();
    assert!(method.headers()["allow"].to_str().unwrap().contains("POST"));
    assert_error(method, 405, "INVALID_REQUEST").await;
}

#[tokio::test]
async fn 잘못된_바인딩() {
    let dir = tempfile::tempdir().unwrap();
    for bad in ["0.0.0.0:0", "192.168.0.9:0", "[::]:0"] {
        let mut cfg = config(&dir);
        cfg.binds.push(bad.parse().unwrap());
        let result = Server::bind(cfg).await;
        assert!(matches!(result, Err(ServeError::Address(_))), "{bad}");
    }
    let mut none = config(&dir);
    none.binds.clear();
    assert!(Server::bind(none).await.is_err());

    let used = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let used_addr = used.local_addr().unwrap();
    let mut cfg = config(&dir);
    cfg.binds.push(used_addr);
    match Server::bind(cfg).await {
        Err(ServeError::Bind(addr, _)) => assert_eq!(addr, used_addr),
        _ => panic!("사용 중인 주소에 바인딩됨"),
    }
    // 주소를 모두 열기 전에는 저장소를 만들지 않는다
    assert!(!dir.path().join("data").exists());
}

#[tokio::test]
async fn 여러_주소에_바인딩() {
    let dir = tempfile::tempdir().unwrap();
    let mut cfg = config(&dir);
    cfg.binds.push(SocketAddr::from(([127, 0, 0, 1], 0)));
    let server = Server::bind(cfg).await.unwrap();
    let addrs = server.addrs();
    assert_eq!(addrs.len(), 2);
    assert!(addrs.iter().all(|a| a.port() != 0));
    let task = tokio::spawn(server.run(std::future::pending()));
    for addr in addrs {
        let r = client().get(format!("http://{addr}/없는경로")).send().await;
        assert_eq!(r.unwrap().status(), 404);
    }
    task.abort();
}

#[tokio::test]
async fn 진행_중_요청을_기다림() {
    let mut s = TestServer::start().await;
    let head = format!("{}\r\n{}", field("kind", "text"), field("content", "abc"));
    let tail = format!("def\r\n--{BOUNDARY}--\r\n");
    let length = head.len() + tail.len();
    let mut stream = s.raw_upload(length, head.as_bytes()).await;
    eventually("수신 시작", || s.entries("tmp") == 1).await;

    s.signal();
    let mut refused = false;
    for _ in 0..100 {
        refused = TcpStream::connect(s.addr).await.is_err();
        if refused {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(refused, "종료 신호 뒤에도 새 연결을 받음");

    stream.write_all(tail.as_bytes()).await.unwrap();
    let response = read_all(&mut stream).await;
    assert!(response.starts_with("HTTP/1.1 201"), "{response}");
    let finished = tokio::time::timeout(Duration::from_secs(5), s.finished());
    finished.await.unwrap().unwrap();
    assert_eq!(s.entries("items"), 1);
}

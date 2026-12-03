//! 통합 테스트 공용: 루프백 포트 0에 띄운 실제 서버와 HTTP 클라이언트.
// 테스트 파일마다 별도 크레이트로 컴파일되어 일부 함수만 쓰인다
#![allow(dead_code)]

use std::{net::SocketAddr, time::Duration};

use reqwest::multipart::{Form, Part};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    sync::oneshot,
    task::JoinHandle,
};
use vectio_cli::server::{ServeError, Server, ServerConfig, store::Limits};
use vectio_core::model::{ErrorBody, Item};

/// 원시 요청에서 쓰는 멀티파트 경계.
pub const BOUNDARY: &str = "vectio-test-boundary";

/// 테스트용 서버. 드롭하면 종료한다.
pub struct TestServer {
    pub url: String,
    pub addr: SocketAddr,
    pub dir: tempfile::TempDir,
    shutdown: Option<oneshot::Sender<()>>,
    task: JoinHandle<Result<(), ServeError>>,
}

impl TestServer {
    pub async fn start() -> Self {
        Self::with(|_| {}).await
    }

    pub async fn with(f: impl FnOnce(&mut ServerConfig)) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut cfg = config(&dir);
        f(&mut cfg);
        let server = Server::bind(cfg).await.unwrap();
        let addr = server.addrs()[0];
        let (shutdown, signal) = oneshot::channel();
        // 보내는 쪽이 드롭되어도 종료 신호로 본다
        let task = tokio::spawn(server.run(async move {
            let _ = signal.await;
        }));
        Self {
            url: format!("http://{addr}"),
            addr,
            dir,
            shutdown: Some(shutdown),
            task,
        }
    }

    pub async fn upload(&self, kind: &str, name: Option<&str>, body: Vec<u8>) -> reqwest::Response {
        let mut form = Form::new().text("kind", kind.to_string());
        if let Some(name) = name {
            form = form.text("name", name.to_string());
        }
        self.post(form.part("content", Part::bytes(body))).await
    }

    pub async fn post(&self, form: Form) -> reqwest::Response {
        let request = client().post(self.items_url()).multipart(form);
        request.send().await.unwrap()
    }

    pub fn items_url(&self) -> String {
        format!("{}/api/v1/items", self.url)
    }

    /// 저장 디렉터리 아래 `sub`에 있는 항목 수.
    pub fn entries(&self, sub: &str) -> usize {
        std::fs::read_dir(self.dir.path().join("data").join(sub))
            .unwrap()
            .count()
    }

    /// `content`까지 열어 둔 업로드를 원시 TCP로 시작한다. 본문 길이는 `length`로 선언한다.
    pub async fn raw_upload(&self, length: usize, body: &[u8]) -> TcpStream {
        let mut stream = TcpStream::connect(self.addr).await.unwrap();
        let head = format!(
            "POST /api/v1/items HTTP/1.1\r\nHost: {}\r\n\
             Content-Type: multipart/form-data; boundary={BOUNDARY}\r\n\
             Content-Length: {length}\r\nConnection: close\r\n\r\n",
            self.addr
        );
        stream.write_all(head.as_bytes()).await.unwrap();
        stream.write_all(body).await.unwrap();
        stream
    }

    /// 종료 신호만 보낸다.
    pub fn signal(&mut self) {
        drop(self.shutdown.take());
    }

    /// 서버가 스스로 끝날 때까지 기다린다.
    pub async fn finished(&mut self) -> Result<(), ServeError> {
        (&mut self.task).await.unwrap()
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.signal();
        self.task.abort();
    }
}

pub fn config(dir: &tempfile::TempDir) -> ServerConfig {
    ServerConfig {
        binds: vec![SocketAddr::from(([127, 0, 0, 1], 0))],
        allow_hosts: Vec::new(),
        data_dir: dir.path().join("data"),
        ttl: Duration::from_secs(3600),
        limits: Limits {
            max_file: 64 << 20,
            max_text: 1 << 20,
            max_total: 128 << 20,
        },
        idle: Duration::from_secs(10),
    }
}

/// 시스템 프록시와 리다이렉트를 쓰지 않는 클라이언트.
pub fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap()
}

/// 201 응답의 항목.
pub async fn item(r: reqwest::Response) -> Item {
    assert_eq!(r.status(), 201);
    serde_json::from_slice(&r.bytes().await.unwrap()).unwrap()
}

/// 오류 응답의 코드. 본문이 JSON인지도 확인한다.
pub async fn error_code(r: reqwest::Response) -> String {
    assert_eq!(r.headers()["content-type"], "application/json");
    let body: ErrorBody = serde_json::from_slice(&r.bytes().await.unwrap()).unwrap();
    assert!(!body.error.message.is_empty());
    body.error.code
}

/// 조건이 참이 될 때까지 최대 2초 기다린다.
pub async fn eventually(what: &str, mut ready: impl FnMut() -> bool) {
    for _ in 0..200 {
        if ready() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("2초 안에 일어나지 않음: {what}");
}

/// 원시 멀티파트 필드 하나. 다음 경계는 붙이지 않는다.
pub fn field(name: &str, value: &str) -> String {
    format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}")
}

/// 연결이 닫힐 때까지 읽은 원시 응답. 5초를 넘기면 실패한다.
pub async fn read_all(stream: &mut TcpStream) -> String {
    let mut response = Vec::new();
    let read = stream.read_to_end(&mut response);
    tokio::time::timeout(Duration::from_secs(5), read)
        .await
        .expect("응답 시간 초과")
        .unwrap();
    String::from_utf8(response).unwrap()
}

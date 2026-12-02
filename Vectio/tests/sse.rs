//! SSE 알림: 추가·삭제·만료·종료.

mod common;

use std::{net::SocketAddr, sync::Arc, time::Duration};

use axum::body::Bytes;
use common::{TestServer, client, error_code, item};
use futures_util::stream;
use tokio::{
    net::TcpListener,
    sync::{Semaphore, watch},
    time::{sleep, timeout},
};
use vectio::{
    model::Item,
    server::{
        AppState,
        addr::HostPolicy,
        router,
        store::{Limits, Store, SystemClock, UploadKind},
    },
};

const WAIT: Duration = Duration::from_secs(5);

/// SSE 구독. 응답 헤더를 받은 시점에 서버는 이미 구독을 시작했다.
struct Events {
    response: reqwest::Response,
    buffer: String,
}

impl Events {
    async fn open(url: &str) -> Self {
        let request = client().get(format!("{url}/api/v1/events"));
        let response = request.send().await.unwrap();
        assert_eq!(response.status(), 200);
        assert_eq!(response.headers()["content-type"], "text/event-stream");
        Self {
            response,
            buffer: String::new(),
        }
    }

    /// 다음 이벤트의 이름과 데이터. 스트림이 정상적으로 끝나면 `None`이다.
    async fn next(&mut self) -> Option<(String, serde_json::Value)> {
        timeout(WAIT, self.read()).await.expect("이벤트 시간 초과")
    }

    async fn read(&mut self) -> Option<(String, serde_json::Value)> {
        loop {
            while let Some((block, rest)) = self.buffer.split_once("\n\n") {
                let block = block.to_string();
                self.buffer = rest.to_string();
                let field = |prefix| block.lines().find_map(|line| line.strip_prefix(prefix));
                // 이름이 없으면 keep-alive 주석이다
                if let Some(event) = field("event: ") {
                    let data = serde_json::from_str(field("data: ").unwrap()).unwrap();
                    return Some((event.to_string(), data));
                }
            }
            let chunk = self.response.chunk().await.unwrap()?;
            self.buffer.push_str(std::str::from_utf8(&chunk).unwrap());
        }
    }
}

#[tokio::test]
async fn 추가와_삭제() {
    let server = TestServer::start().await;
    let mut first = Events::open(&server.url).await;
    let mut second = Events::open(&server.url).await;

    let body = "첫 줄\n둘째 줄".as_bytes().to_vec();
    let added = item(server.upload("text", None, body).await).await;
    let url = format!("{}/{}", server.items_url(), added.id);
    let removed = client().delete(url).send().await.unwrap();
    assert_eq!(removed.status(), 204);

    for events in [&mut first, &mut second] {
        let (event, data) = events.next().await.unwrap();
        assert_eq!(event, "added");
        assert_eq!(serde_json::from_value::<Item>(data).unwrap(), added);
        let (event, data) = events.next().await.unwrap();
        assert_eq!(event, "removed");
        assert_eq!(data, serde_json::json!({"id": added.id}));
    }
}

/// 구독자 상한을 `subscribers`로 둔 서버를 띄운다.
async fn serve(store: Store, limits: Limits, subscribers: usize) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (closing_tx, closing) = watch::channel(false);
    let state = AppState {
        store,
        hosts: HostPolicy::new(vec![addr], Vec::new()),
        idle: WAIT,
        closing,
        subscribers: Arc::new(Semaphore::new(subscribers)),
    };
    let app = router(state, limits).into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move {
        // 송신 쪽을 잡아 두어 종료 신호가 가지 않게 한다
        let _closing = closing_tx;
        axum::serve(listener, app).await
    });
    addr
}

const LIMITS: Limits = Limits {
    max_file: 100,
    max_text: 100,
    max_total: 100,
};

#[tokio::test]
async fn 구독자_상한() {
    let dir = tempfile::tempdir().unwrap();
    let ttl = Duration::from_secs(60);
    let store = Store::open(dir.path(), LIMITS, ttl, Arc::new(SystemClock))
        .await
        .unwrap();
    let url = format!("http://{}", serve(store, LIMITS, 2).await);
    let first = Events::open(&url).await;
    let _second = Events::open(&url).await;

    let r = client()
        .get(format!("{url}/api/v1/events"))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 503);
    assert_eq!(error_code(r).await, "TOO_MANY_SUBSCRIBERS");
    // 상한은 SSE에만 걸린다
    let r = client()
        .get(format!("{url}/api/v1/items"))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);

    // 구독을 끊으면 자리가 돌아온다
    drop(first);
    let reopened = async {
        loop {
            let r = client()
                .get(format!("{url}/api/v1/events"))
                .send()
                .await
                .unwrap();
            if r.status() == 200 {
                break;
            }
            sleep(Duration::from_millis(50)).await;
        }
    };
    timeout(WAIT, reopened).await.expect("자리가 돌아오지 않음");
}

#[tokio::test]
async fn 만료_알림() {
    let dir = tempfile::tempdir().unwrap();
    let limits = LIMITS;
    let ttl = Duration::from_secs(1);
    let store = Store::open(dir.path(), limits, ttl, Arc::new(SystemClock))
        .await
        .unwrap();
    let addr = serve(store.clone(), limits, 4).await;

    let body = stream::iter([Ok(Bytes::from_static(b"a"))]);
    let received = store.receive(UploadKind::Text, None, body, WAIT);
    let added = received.await.unwrap();
    let mut events = Events::open(&format!("http://{addr}")).await;
    tokio::time::sleep(ttl + Duration::from_millis(100)).await;
    assert_eq!(store.sweep().await, 1);

    let (event, data) = events.next().await.unwrap();
    assert_eq!(event, "removed");
    assert_eq!(data, serde_json::json!({"id": added.id}));
}

#[tokio::test]
async fn 종료() {
    let mut server = TestServer::start().await;
    let mut events = Events::open(&server.url).await;

    server.signal();
    let ended = async {
        assert_eq!(events.next().await, None);
        server.finished().await.unwrap();
    };
    timeout(Duration::from_secs(2), ended)
        .await
        .expect("2초 안에 끝나지 않음");
}

//! 접속 상대·Host·Origin 검사와 보안 헤더.

mod common;

use std::{net::SocketAddr, sync::Arc, time::Duration};

use axum::extract::connect_info::MockConnectInfo;
use common::{BOUNDARY, TestServer, client, config, error_code, field, item, read_all};
use reqwest::{Method, RequestBuilder, Response, header::HeaderMap};
use tokio::{
    io::AsyncWriteExt,
    net::{TcpListener, TcpStream},
    sync::{Semaphore, watch},
};
use vectio::{
    model::ItemList,
    server::{
        AppState,
        addr::HostPolicy,
        router,
        store::{Store, SystemClock},
    },
};

const MISSING: &str = "01890a5d-ac96-774b-bcce-b302099a8057";
const EVIL: &str = "http://evil.com";

/// 요청 줄과 헤더를 그대로 보내고 응답 전체를 읽는다.
async fn raw(addr: SocketAddr, lines: &[&str]) -> String {
    let mut stream = TcpStream::connect(addr).await.unwrap();
    let request = format!("{}\r\nConnection: close\r\n\r\n", lines.join("\r\n"));
    stream.write_all(request.as_bytes()).await.unwrap();
    read_all(&mut stream).await
}

/// 원시 HTTP/1.1 GET. `hosts`마다 `Host` 줄을 하나씩 넣는다.
async fn raw_get(s: &TestServer, hosts: &[&str]) -> String {
    let hosts: Vec<_> = hosts.iter().map(|h| format!("Host: {h}")).collect();
    let mut lines = vec!["GET /api/v1/items HTTP/1.1"];
    lines.extend(hosts.iter().map(String::as_str));
    raw(s.addr, &lines).await
}

fn status(response: &str) -> &str {
    response.split(' ').nth(1).unwrap()
}

fn assert_raw_denied(response: &str, code: &str) {
    assert_eq!(status(response), "403", "{response}");
    assert!(response.contains(&format!("\"{code}\"")), "{response}");
}

async fn assert_denied(r: Response, code: &str) {
    assert_eq!(r.status(), 403);
    assert_eq!(error_code(r).await, code);
}

fn request(method: Method, url: String, origin: &str) -> RequestBuilder {
    client().request(method, url).header("origin", origin)
}

async fn send(method: Method, url: String, origin: &str) -> Response {
    request(method, url, origin).send().await.unwrap()
}

async fn upload_from(s: &TestServer, origin: &str) -> Response {
    upload_with(s, "origin", origin).await
}

/// 헤더 하나를 붙인 multipart 업로드.
async fn upload_with(s: &TestServer, name: &str, value: &str) -> Response {
    let body = format!(
        "{}\r\n{}\r\n--{BOUNDARY}--\r\n",
        field("kind", "text"),
        field("content", "a")
    );
    client()
        .post(s.items_url())
        .header(name, value)
        .header(
            "content-type",
            format!("multipart/form-data; boundary={BOUNDARY}"),
        )
        .body(body)
        .send()
        .await
        .unwrap()
}

async fn list(s: &TestServer) -> ItemList {
    let r = client().get(s.items_url()).send().await.unwrap();
    assert_eq!(r.status(), 200);
    serde_json::from_slice(&r.bytes().await.unwrap()).unwrap()
}

fn assert_common_headers(headers: &HeaderMap, csp: &str) {
    for (name, value) in [
        ("x-content-type-options", "nosniff"),
        ("referrer-policy", "no-referrer"),
        ("content-security-policy", csp),
    ] {
        let values: Vec<_> = headers.get_all(name).iter().collect();
        assert_eq!(values, [value], "{name}");
    }
}

fn assert_no_cors(headers: &HeaderMap) {
    for name in headers.keys() {
        assert!(
            !name.as_str().starts_with("access-control-allow-"),
            "{name}"
        );
    }
}

/// 접속 상대를 `peer`로 속인 라우터에 올바른 Host로 보낸 응답.
async fn get_as(peer: [u8; 4], host: Option<&str>) -> Response {
    let dir = tempfile::tempdir().unwrap();
    let cfg = config(&dir);
    let store = Store::open(&cfg.data_dir, cfg.limits, cfg.ttl, Arc::new(SystemClock))
        .await
        .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (_closing, closing) = watch::channel(false);
    let state = AppState {
        store,
        hosts: HostPolicy::new(vec![addr], Vec::new()),
        idle: Duration::from_secs(1),
        closing,
        subscribers: Arc::new(Semaphore::new(1)),
    };
    let app = router(state, cfg.limits).layer(MockConnectInfo(SocketAddr::from((peer, 1))));
    let server = tokio::spawn(async move { axum::serve(listener, app).await });
    let mut get = client().get(format!("http://{addr}/api/v1/items"));
    if let Some(host) = host {
        get = get.header("host", host);
    }
    let response = get.send().await.unwrap();
    server.abort();
    response
}

#[tokio::test]
async fn 상대_주소() {
    let r = get_as([192, 168, 0, 9], None).await;
    assert_common_headers(r.headers(), "frame-ancestors 'none'");
    assert_denied(r, "PEER_NOT_ALLOWED").await;
    // 상대 주소를 Host보다 먼저 본다
    let r = get_as([192, 168, 0, 9], Some("evil.com")).await;
    assert_denied(r, "PEER_NOT_ALLOWED").await;

    assert_eq!(get_as([100, 64, 0, 1], None).await.status(), 200);
}

#[tokio::test]
async fn 호스트() {
    let s = TestServer::with(|c| c.allow_hosts = vec!["ubuntu-server".to_string()]).await;
    let good = s.addr.to_string();
    for host in ["evil.com", "", "127.0.0.1:1", "\u{ff}"] {
        assert_raw_denied(&raw_get(&s, &[host]).await, "HOST_NOT_ALLOWED");
    }
    let none = raw(s.addr, &["GET /api/v1/items HTTP/1.0"]).await;
    assert_raw_denied(&none, "HOST_NOT_ALLOWED");
    for hosts in [[good.as_str(), "evil.com"], [&good, &good]] {
        let two = raw_get(&s, &hosts).await;
        assert!(["400", "403"].contains(&status(&two)), "{two}");
    }

    for host in [good.as_str(), "ubuntu-server", "Ubuntu-Server."] {
        assert_eq!(status(&raw_get(&s, &[host]).await), "200", "{host}");
    }
}

#[tokio::test]
async fn 사이트_출처() {
    let s = TestServer::start().await;
    let kept = item(s.upload("text", None, b"a".to_vec()).await).await;
    let url = format!("{}/{}", s.items_url(), kept.id);
    let site = |method, value| {
        client()
            .request(method, url.clone())
            .header("sec-fetch-site", value)
    };

    // Origin이 없어도 브라우저가 다른 사이트에서 보낸 요청이면 거부한다
    for value in ["cross-site", "same-site", "unknown"] {
        let r = upload_with(&s, "sec-fetch-site", value).await;
        assert_denied(r, "ORIGIN_NOT_ALLOWED").await;
        let r = site(Method::DELETE, value).send().await.unwrap();
        assert_denied(r, "ORIGIN_NOT_ALLOWED").await;
    }
    // 값이 둘 이상이면 거부한다
    let r = site(Method::DELETE, "same-origin")
        .header("sec-fetch-site", "same-origin")
        .send()
        .await
        .unwrap();
    assert_denied(r, "ORIGIN_NOT_ALLOWED").await;
    assert_eq!(
        site(Method::GET, "cross-site")
            .send()
            .await
            .unwrap()
            .status(),
        200,
        "GET은 검사하지 않는다"
    );
    assert_eq!(
        list(&s).await.items.len(),
        1,
        "거부된 업로드는 저장하지 않는다"
    );

    // 같은 출처, 사용자가 직접 연 요청(none), 헤더 없는 CLI는 통과한다
    assert_eq!(
        upload_with(&s, "sec-fetch-site", "same-origin")
            .await
            .status(),
        201
    );
    assert_eq!(
        upload_with(&s, "sec-fetch-site", "none").await.status(),
        201
    );
    let r = site(Method::DELETE, "same-origin").send().await.unwrap();
    assert_eq!(r.status(), 204);
    // 허용된 Origin이 있으면 Origin 검사를 따른다
    let other = item(s.upload("text", None, b"b".to_vec()).await).await;
    let url = format!("{}/{}", s.items_url(), other.id);
    let r = request(Method::DELETE, url, &s.url)
        .header("sec-fetch-site", "same-origin")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 204);
}

#[tokio::test]
async fn 출처() {
    let s = TestServer::start().await;
    let kept = item(s.upload("text", None, b"a".to_vec()).await).await;
    let url = format!("{}/{}", s.items_url(), kept.id);
    let other_port = "http://127.0.0.1:1";
    for origin in [EVIL, "null", "", other_port] {
        assert_denied(upload_from(&s, origin).await, "ORIGIN_NOT_ALLOWED").await;
        let r = send(Method::DELETE, url.clone(), origin).await;
        assert_denied(r, "ORIGIN_NOT_ALLOWED").await;
    }
    // 올바른 값이 섞여 있어도 둘 이상이면 거부한다
    let r = request(Method::DELETE, url.clone(), &s.url)
        .header("origin", EVIL)
        .send()
        .await
        .unwrap();
    assert_denied(r, "ORIGIN_NOT_ALLOWED").await;
    // Host를 Origin보다 먼저 본다
    let r = request(Method::DELETE, url.clone(), EVIL)
        .header("host", "evil.com")
        .send()
        .await
        .unwrap();
    assert_denied(r, "HOST_NOT_ALLOWED").await;

    assert_eq!(
        send(Method::GET, url.clone(), EVIL).await.status(),
        200,
        "GET은 검사하지 않는다"
    );
    assert_eq!(upload_from(&s, &s.url).await.status(), 201);
    let r = send(Method::DELETE, url, &s.url).await;
    assert_eq!(r.status(), 204);
    let other = item(s.upload("text", None, b"b".to_vec()).await).await;
    let url = format!("{}/{}", s.items_url(), other.id);
    assert_eq!(client().delete(url).send().await.unwrap().status(), 204);
}

#[tokio::test]
async fn 거부된_업로드는_저장_안_됨() {
    let s = TestServer::start().await;
    assert_denied(upload_from(&s, EVIL).await, "ORIGIN_NOT_ALLOWED").await;
    assert!(list(&s).await.items.is_empty());
    assert_eq!(s.entries("tmp"), 0);
}

#[tokio::test]
async fn cors_없음() {
    let s = TestServer::start().await;
    let preflight = request(Method::OPTIONS, s.items_url(), EVIL)
        .header("access-control-request-method", "POST")
        .send()
        .await
        .unwrap();
    assert_eq!(preflight.status(), 405);
    assert_no_cors(preflight.headers());
    let get = send(Method::GET, s.items_url(), EVIL).await;
    assert_eq!(get.status(), 200);
    assert_no_cors(get.headers());
}

#[tokio::test]
async fn 공통_헤더() {
    let s = TestServer::start().await;
    let added = item(s.upload("text", None, b"a".to_vec()).await).await;
    let get = async |url: String| client().get(url).send().await.unwrap();
    let csp = "frame-ancestors 'none'";

    let item_url = |id: &str| format!("{}/{id}", s.items_url());
    let unrouted = format!("{}/none", s.url);
    for (url, status) in [
        (s.items_url(), 200),
        (item_url(MISSING), 404),
        (unrouted, 404),
    ] {
        let r = get(url).await;
        assert_eq!(r.status(), status);
        assert_common_headers(r.headers(), csp);
    }
    let denied = upload_from(&s, EVIL).await;
    assert_eq!(denied.status(), 403);
    assert_common_headers(denied.headers(), csp);

    let content = get(format!("{}/content", item_url(&added.id))).await;
    assert_eq!(content.status(), 200);
    assert_common_headers(content.headers(), "sandbox; frame-ancestors 'none'");
}

#[tokio::test]
async fn 프록시_헤더_무시() {
    let s = TestServer::with(|c| c.allow_hosts = vec!["ubuntu-server".to_string()]).await;
    let response = raw(
        s.addr,
        &[
            "GET /api/v1/items HTTP/1.1",
            "Host: evil.com",
            "X-Forwarded-Host: ubuntu-server",
            "X-Forwarded-For: 127.0.0.1",
        ],
    )
    .await;
    assert_raw_denied(&response, "HOST_NOT_ALLOWED");
}

//! 조회·원본·삭제 API.

mod common;

use std::time::Duration;

use common::{TestServer, client, error_code, item};
use reqwest::{Response, Url, header::HeaderMap};
use vectio_core::model::{Item, ItemList};

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x01\xff";
const MISSING: &str = "01890a5d-ac96-774b-bcce-b302099a8057";

async fn assert_error(r: Response, status: u16, code: &str) {
    assert_eq!(r.status(), status, "{}", r.url());
    assert_eq!(error_code(r).await, code);
}

async fn add(s: &TestServer, kind: &str, name: Option<&str>, body: &[u8]) -> Item {
    item(s.upload(kind, name, body.to_vec()).await).await
}

async fn get(url: impl reqwest::IntoUrl) -> Response {
    client().get(url).send().await.unwrap()
}

async fn delete(url: String) -> Response {
    client().delete(url).send().await.unwrap()
}

async fn query(s: &TestServer, pairs: &[(&str, &str)]) -> Response {
    get(Url::parse_with_params(&s.items_url(), pairs).unwrap()).await
}

async fn list(s: &TestServer, pairs: &[(&str, &str)]) -> ItemList {
    let r = query(s, pairs).await;
    assert_eq!(r.status(), 200, "{pairs:?}");
    serde_json::from_slice(&r.bytes().await.unwrap()).unwrap()
}

fn ids(list: &ItemList) -> Vec<&str> {
    list.items.iter().map(|i| i.id.as_str()).collect()
}

fn item_url(s: &TestServer, id: &str) -> String {
    format!("{}/{id}", s.items_url())
}

fn content_url(s: &TestServer, id: &str) -> String {
    format!("{}/content", item_url(s, id))
}

fn header<'a>(headers: &'a HeaderMap, name: &str) -> &'a str {
    headers[name].to_str().unwrap()
}

/// `filename*=UTF-8''` 뒤의 이름을 퍼센트 디코딩한다.
fn extended_name(disposition: &str) -> String {
    let encoded = disposition.split_once("filename*=UTF-8''").unwrap().1;
    let mut bytes = encoded.bytes();
    let mut decoded = Vec::new();
    while let Some(byte) = bytes.next() {
        if byte == b'%' {
            let hex = [bytes.next().unwrap(), bytes.next().unwrap()];
            let hex = std::str::from_utf8(&hex).unwrap();
            decoded.push(u8::from_str_radix(hex, 16).unwrap());
        } else {
            decoded.push(byte);
        }
    }
    String::from_utf8(decoded).unwrap()
}

#[tokio::test]
async fn 목록() {
    let s = TestServer::start().await;
    let empty = list(&s, &[]).await;
    assert_eq!((empty.items.len(), empty.next_before), (0, None));

    let text = add(&s, "text", None, b"a").await;
    let file = add(&s, "file", Some("한.txt"), b"b").await;
    let image = add(&s, "file", None, PNG).await;

    let all = list(&s, &[]).await;
    assert_eq!(all.items, [image.clone(), file.clone(), text.clone()]);
    assert_eq!(all.next_before, None);

    let some = list(&s, &[("kind", "text,image")]).await;
    assert_eq!(ids(&some), [&image.id, &text.id]);
    let nfd = list(&s, &[("name", "\u{1112}\u{1161}\u{11ab}.txt")]).await;
    assert_eq!(ids(&nfd), [&file.id]);
    let both = list(&s, &[("name", "한.txt"), ("kind", "image")]).await;
    assert!(both.items.is_empty());
}

#[tokio::test]
async fn 목록_기본_개수() {
    let s = TestServer::start().await;
    for _ in 0..101 {
        add(&s, "text", None, b"a").await;
    }
    let first = list(&s, &[]).await;
    assert_eq!(first.items.len(), 100);
    assert_eq!(first.next_before.as_ref(), Some(&first.items[99].id));
    assert_eq!(list(&s, &[("limit", "500")]).await.items.len(), 101);
}

#[tokio::test]
async fn 목록_잘못된_질의() {
    let s = TestServer::start().await;
    let bad: &[&[(&str, &str)]] = &[
        &[("limit", "501")],
        &[("limit", "0")],
        &[("limit", "-1")],
        &[("limit", "")],
        &[("kind", "x")],
        &[("kind", "")],
        &[("kind", "text,")],
        &[("before", "x")],
        &[("before", "")],
        &[("limit", "1"), ("limit", "2")],
    ];
    for pairs in bad {
        let r = query(&s, pairs).await;
        assert_eq!(r.status(), 400, "{pairs:?}");
        assert_eq!(error_code(r).await, "INVALID_REQUEST");
    }
}

#[tokio::test]
async fn 페이지() {
    let s = TestServer::start().await;
    let oldest = add(&s, "text", None, b"1").await;
    let middle = add(&s, "text", None, b"2").await;
    let newest = add(&s, "text", None, b"3").await;

    let first = list(&s, &[("limit", "2")]).await;
    assert_eq!(ids(&first), [&newest.id, &middle.id]);
    let before = first.next_before.unwrap();
    let rest = list(&s, &[("limit", "2"), ("before", &before)]).await;
    assert_eq!(ids(&rest), [&oldest.id]);
    assert_eq!(rest.next_before, None);

    // 대문자 ID도 같은 위치를 가리킨다
    let upper = list(&s, &[("before", &before.to_uppercase())]).await;
    assert_eq!(ids(&upper), [&oldest.id]);
}

#[tokio::test]
async fn 단건과_없는_id() {
    let s = TestServer::start().await;
    let text = add(&s, "text", None, b"a").await;
    let r = get(item_url(&s, &text.id)).await;
    assert_eq!(r.status(), 200);
    let found: Item = serde_json::from_slice(&r.bytes().await.unwrap()).unwrap();
    assert_eq!(found, text);

    // `%FF`는 UTF-8이 아닌 경로다
    for id in [MISSING, "x", "..%2F..%2Fetc", "%FF"] {
        assert_error(get(item_url(&s, id)).await, 404, "NOT_FOUND").await;
        assert_error(get(content_url(&s, id)).await, 404, "NOT_FOUND").await;
        assert_error(delete(item_url(&s, id)).await, 404, "NOT_FOUND").await;
    }
    assert_eq!(s.entries("items"), 1);
}

#[tokio::test]
async fn 원본() {
    let s = TestServer::start().await;
    // 읽기 버퍼 여러 개에 걸치는 크기
    let body: Vec<u8> = (0..1_000_000).map(|i| (i % 251) as u8).collect();
    let file = add(&s, "file", Some("a.bin"), &body).await;
    let r = get(content_url(&s, &file.id)).await;
    assert_eq!(r.status(), 200);
    let headers = r.headers().clone();
    for (name, value) in [
        ("content-length", "1000000"),
        ("content-type", "application/octet-stream"),
        ("x-content-type-options", "nosniff"),
        ("content-security-policy", "sandbox; frame-ancestors 'none'"),
        ("cache-control", "private, no-store"),
        ("cross-origin-resource-policy", "same-origin"),
    ] {
        assert_eq!(header(&headers, name), value, "{name}");
    }
    let disposition = header(&headers, "content-disposition");
    assert!(disposition.starts_with("attachment; "), "{disposition}");
    assert!(disposition.contains("filename=\"a.bin\""), "{disposition}");
    assert!(r.bytes().await.unwrap() == body);
}

#[tokio::test]
async fn 빈_원본() {
    let s = TestServer::start().await;
    let file = add(&s, "file", Some("empty.txt"), b"").await;
    let r = get(content_url(&s, &file.id)).await;
    assert_eq!(r.status(), 200);
    assert_eq!(header(r.headers(), "content-length"), "0");
    assert!(r.bytes().await.unwrap().is_empty());
}

#[tokio::test]
async fn 인라인() {
    let s = TestServer::start().await;
    let image = add(&s, "file", Some("a.png"), PNG).await;
    let file = add(&s, "file", Some("a.svg"), b"<svg/>").await;
    let text = add(&s, "text", None, b"a").await;
    let inline = |id: &str, value: &str| {
        let url = format!("{}?inline={value}", content_url(&s, id));
        async move { get(url).await }
    };

    let r = inline(&image.id, "1").await;
    assert_eq!(r.status(), 200);
    assert_eq!(header(r.headers(), "content-type"), "image/png");
    assert_eq!(
        header(r.headers(), "content-security-policy"),
        "sandbox; frame-ancestors 'none'"
    );
    let disposition = header(r.headers(), "content-disposition");
    assert!(disposition.starts_with("inline; "), "{disposition}");
    assert_eq!(extended_name(disposition), "a.png");
    assert!(r.bytes().await.unwrap() == PNG);

    // 지정하지 않으면 이미지도 내려받는다
    let r = get(content_url(&s, &image.id)).await;
    assert!(header(r.headers(), "content-disposition").starts_with("attachment; "));

    for id in [&file.id, &text.id] {
        assert_error(inline(id, "1").await, 400, "INVALID_REQUEST").await;
    }
    // 정해진 값이 아니면 추측하지 않는다
    assert_error(inline(&image.id, "true").await, 400, "INVALID_REQUEST").await;
}

#[tokio::test]
async fn html_파일() {
    let s = TestServer::start().await;
    let html = add(&s, "file", Some("a.html"), b"<script>alert(1)</script>").await;
    let r = get(content_url(&s, &html.id)).await;
    assert_eq!(
        header(r.headers(), "content-type"),
        "application/octet-stream"
    );
    assert!(header(r.headers(), "content-disposition").starts_with("attachment; "));
}

#[tokio::test]
async fn 특수_파일명() {
    let s = TestServer::start().await;
    for name in [
        "보고서 \"최종\"🙂;.txt",
        "100%25 a+b='(x)'*.txt",
        "a\r\nX-Evil: 1\r\n\r\n.txt",
    ] {
        let file = add(&s, "file", Some(name), b"a").await;
        let r = get(content_url(&s, &file.id)).await;
        assert_eq!(r.status(), 200);
        assert!(!r.headers().contains_key("x-evil"));
        let disposition = header(r.headers(), "content-disposition");
        assert!(!disposition.contains(['\r', '\n']));
        assert_eq!(Some(extended_name(disposition)), file.name);
    }
}

#[tokio::test]
async fn 텍스트_원본_이름() {
    let s = TestServer::start().await;
    let text = add(&s, "text", None, "줄\r\n🙂".as_bytes()).await;
    let r = get(content_url(&s, &text.id)).await;
    assert_eq!(
        header(r.headers(), "content-type"),
        "text/plain; charset=utf-8"
    );
    let name = format!("text-{}.txt", &text.id[text.id.len() - 8..]);
    let disposition = header(r.headers(), "content-disposition");
    assert_eq!(extended_name(disposition), name);
    assert!(r.bytes().await.unwrap() == "줄\r\n🙂");
}

#[tokio::test]
async fn 삭제() {
    let s = TestServer::start().await;
    let file = add(&s, "file", Some("a"), b"a").await;
    let r = delete(item_url(&s, &file.id)).await;
    assert_eq!(r.status(), 204);
    assert!(r.bytes().await.unwrap().is_empty());
    assert_eq!(s.entries("items"), 0);
    assert_error(get(item_url(&s, &file.id)).await, 404, "NOT_FOUND").await;
    assert_error(get(content_url(&s, &file.id)).await, 404, "NOT_FOUND").await;
    assert_error(delete(item_url(&s, &file.id)).await, 404, "NOT_FOUND").await;
}

#[tokio::test]
async fn 만료_항목은_정리_전에도_없음() {
    let s = TestServer::with(|c| c.ttl = Duration::from_millis(300)).await;
    let file = add(&s, "file", Some("a"), b"a").await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert!(list(&s, &[]).await.items.is_empty());
    assert_error(get(item_url(&s, &file.id)).await, 404, "NOT_FOUND").await;
    assert_error(get(content_url(&s, &file.id)).await, 404, "NOT_FOUND").await;
    assert_error(delete(item_url(&s, &file.id)).await, 404, "NOT_FOUND").await;
    // 아직 정리되지 않은 상태에서 확인한 것이다
    assert_eq!(s.entries("items"), 1);
}

#[tokio::test]
async fn 허용되지_않은_메서드() {
    let s = TestServer::start().await;
    let text = add(&s, "text", None, b"a").await;
    for url in [item_url(&s, &text.id), content_url(&s, &text.id)] {
        let r = client().post(url).send().await.unwrap();
        assert_error(r, 405, "INVALID_REQUEST").await;
    }
}

//! 웹 UI: `GET /`의 응답 헤더·nonce·HTML 금지 패턴을 검증한다.
mod common;
use common::{TestServer, client};

/// CSP 헤더에서 script-src의 nonce를 뽑는다.
fn nonce_of(csp: &str) -> String {
    let start = csp.find("script-src 'nonce-").expect("script-src") + "script-src 'nonce-".len();
    let end = csp[start..].find('\'').expect("닫는 따옴표");
    csp[start..start + end].to_string()
}

async fn get_root(s: &TestServer) -> (reqwest::header::HeaderMap, String) {
    let r = client().get(format!("{}/", s.url)).send().await.unwrap();
    assert_eq!(r.status(), 200);
    let headers = r.headers().clone();
    (headers, r.text().await.unwrap())
}

#[tokio::test]
async fn 루트는_html과_캐시금지_헤더를_돌려준다() {
    let s = TestServer::start().await;
    let (h, _) = get_root(&s).await;
    assert_eq!(h["content-type"], "text/html; charset=utf-8");
    assert_eq!(h["cache-control"], "no-store");
}

#[tokio::test]
async fn csp가_정확히_일치하고_nonce는_하이픈_없는_uuid다() {
    let s = TestServer::start().await;
    let (h, _) = get_root(&s).await;
    let csp = h["content-security-policy"].to_str().unwrap();
    let n = nonce_of(csp);
    assert_eq!(n.len(), 32);
    assert!(n.chars().all(|c| c.is_ascii_hexdigit()));
    let expected = format!(
        "default-src 'none'; script-src 'nonce-{n}'; style-src 'nonce-{n}'; img-src 'self' blob:; \
         connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
    );
    assert_eq!(csp, expected);
}

#[tokio::test]
async fn 모든_script와_style_태그에_응답_nonce가_붙는다() {
    let s = TestServer::start().await;
    let (h, html) = get_root(&s).await;
    let n = nonce_of(h["content-security-policy"].to_str().unwrap());
    let attr = format!("nonce=\"{n}\"");
    for tag in ["<script", "<style"] {
        let count = html.matches(tag).count();
        assert!(count > 0, "{tag} 없음");
        for (i, _) in html.match_indices(tag) {
            let end = html[i..].find('>').unwrap();
            assert!(html[i..i + end].contains(&attr), "{tag} nonce 누락");
        }
    }
}

#[tokio::test]
async fn 요청마다_nonce가_다르다() {
    let s = TestServer::start().await;
    let (h1, _) = get_root(&s).await;
    let (h2, _) = get_root(&s).await;
    let a = nonce_of(h1["content-security-policy"].to_str().unwrap());
    let b = nonce_of(h2["content-security-policy"].to_str().unwrap());
    assert_ne!(a, b);
}

#[tokio::test]
async fn html에_금지_패턴이_없다() {
    let s = TestServer::start().await;
    let (_, html) = get_root(&s).await;
    for bad in [
        "__NONCE__",
        "innerHTML",
        "insertAdjacentHTML",
        "outerHTML",
        "http://",
        "https://",
        " style=\"",
        " onclick=",
    ] {
        assert!(!html.contains(bad), "금지 패턴 포함: {bad}");
    }
}

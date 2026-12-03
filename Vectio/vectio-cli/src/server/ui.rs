//! 웹 UI: `GET /`. 요청마다 nonce를 새로 만들어 CSP와 HTML에 함께 넣는다.

use axum::{
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use rust_embed::RustEmbed;
use uuid::Uuid;

use super::error::ApiError;

/// 컴파일 시 바이너리에 포함되는 웹 UI 에셋(디버그 빌드는 디스크에서 읽는다).
/// 워크스페이스 루트의 `web-ui/`를 가리킨다.
#[derive(RustEmbed)]
#[folder = "../web-ui/"]
struct Assets;

/// HTML 안에서 nonce가 들어갈 자리 표시.
const NONCE_PLACEHOLDER: &str = "__NONCE__";

/// 요청별 nonce를 넣은 CSP 값을 만든다.
fn csp(nonce: &str) -> String {
    format!(
        "default-src 'none'; script-src 'nonce-{nonce}'; style-src 'nonce-{nonce}'; \
         img-src 'self' blob:; connect-src 'self'; base-uri 'none'; form-action 'none'; \
         frame-ancestors 'none'"
    )
}

/// 500 `INTERNAL_ERROR`.
fn internal(message: &str) -> ApiError {
    ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "INTERNAL_ERROR", message)
}

/// `GET /`: nonce를 치환한 `index.html`을 돌려준다.
pub(super) async fn index() -> Result<Response, ApiError> {
    let file = Assets::get("index.html").ok_or_else(|| internal("웹 UI 에셋이 없습니다"))?;
    let template =
        std::str::from_utf8(&file.data).map_err(|_| internal("웹 UI 에셋이 UTF-8이 아닙니다"))?;
    let nonce = Uuid::new_v4().simple().to_string();
    let html = template.replace(NONCE_PLACEHOLDER, &nonce);
    let csp =
        HeaderValue::from_str(&csp(&nonce)).map_err(|_| internal("CSP 헤더를 만들 수 없습니다"))?;

    let mut response = ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], html).into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_SECURITY_POLICY, csp);
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(response)
}

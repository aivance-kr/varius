//! 접속 상대·Host·Origin 검사와 공통 보안 헤더.

use std::net::SocketAddr;

use axum::{
    extract::{ConnectInfo, Request, State},
    http::{
        HeaderMap, HeaderValue, StatusCode,
        header::{self, HeaderName},
    },
    middleware::Next,
    response::{IntoResponse, Response},
};

use super::{AppState, addr::is_allowed_ip, error::ApiError};

const FRAME_ANCESTORS: &str = "frame-ancestors";
const SEC_FETCH_SITE: HeaderName = HeaderName::from_static("sec-fetch-site");
/// 허용하는 `Sec-Fetch-Site` 값. `none`은 사용자가 주소창 등으로 직접 연 요청이다.
const SAME_SITE: [&str; 2] = ["same-origin", "none"];
const FRAME_ANCESTORS_NONE: HeaderValue = HeaderValue::from_static("frame-ancestors 'none'");

/// 허용된 요청만 통과시키고 모든 응답에 보안 헤더를 붙인다.
pub async fn guard(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    request: Request,
    next: Next,
) -> Response {
    let mut response = match check(&state, peer, &request) {
        Ok(()) => next.run(request).await,
        Err(e) => e.into_response(),
    };
    secure(response.headers_mut());
    response
}

/// 상대 주소, Host, Origin 순서로 검사한다. 프록시 헤더는 보지 않는다.
fn check(state: &AppState, peer: SocketAddr, request: &Request) -> Result<(), ApiError> {
    let deny = |code, message| Err(ApiError::new(StatusCode::FORBIDDEN, code, message));
    let headers = request.headers();

    if !is_allowed_ip(peer.ip()) {
        return deny("PEER_NOT_ALLOWED", "허용되지 않은 접속 주소입니다");
    }
    if !single(headers, &header::HOST).is_some_and(|host| state.hosts.host_allowed(host)) {
        return deny("HOST_NOT_ALLOWED", "허용되지 않은 Host입니다");
    }
    // 상태를 바꾸는 요청만 검사한다. Origin이 없으면 브라우저가 아닌 CLI로 본다
    if !request.method().is_safe()
        && headers.contains_key(header::ORIGIN)
        && !single(headers, &header::ORIGIN).is_some_and(|o| state.hosts.origin_allowed(o))
    {
        return deny("ORIGIN_NOT_ALLOWED", "허용되지 않은 Origin입니다");
    }
    // Origin 없는 상태 변경 요청도 브라우저가 다른 사이트에서 보냈다고 밝히면 거부한다.
    // CLI(reqwest)는 Sec-Fetch-Site를 보내지 않는다
    if !request.method().is_safe()
        && !headers.contains_key(header::ORIGIN)
        && headers.contains_key(SEC_FETCH_SITE)
        && !single(headers, &SEC_FETCH_SITE).is_some_and(|site| SAME_SITE.contains(&site))
    {
        return deny("ORIGIN_NOT_ALLOWED", "다른 사이트에서 보낸 요청입니다");
    }
    Ok(())
}

/// 값이 정확히 하나이고 문자열로 읽을 수 있을 때만 돌려준다.
fn single<'a>(headers: &'a HeaderMap, name: &HeaderName) -> Option<&'a str> {
    let mut values = headers.get_all(name).iter();
    let value = values.next()?;
    match values.next() {
        None => value.to_str().ok(),
        Some(_) => None,
    }
}

fn secure(headers: &mut HeaderMap) {
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    let Some(csp) = headers.get_mut(header::CONTENT_SECURITY_POLICY) else {
        headers.insert(header::CONTENT_SECURITY_POLICY, FRAME_ANCESTORS_NONE);
        return;
    };
    if has_frame_ancestors(csp) {
        return;
    }
    let joined = [csp.as_bytes(), b"; ", FRAME_ANCESTORS_NONE.as_bytes()].concat();
    // 유효한 값 둘을 이은 것이라 실패하지 않지만, 실패해도 보호는 남긴다
    *csp = HeaderValue::from_bytes(&joined).unwrap_or(FRAME_ANCESTORS_NONE);
}

fn has_frame_ancestors(csp: &HeaderValue) -> bool {
    csp.as_bytes().split(|b| *b == b';').any(|directive| {
        directive
            .split(u8::is_ascii_whitespace)
            .find(|word| !word.is_empty())
            .is_some_and(|name| name.eq_ignore_ascii_case(FRAME_ANCESTORS.as_bytes()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 기존_csp에_frame_ancestors를_한_번만_둔다() {
        for (before, after) in [
            ("sandbox", "sandbox; frame-ancestors 'none'"),
            (
                "default-src 'none';\tFrame-Ancestors 'none'",
                "default-src 'none';\tFrame-Ancestors 'none'",
            ),
            (
                "report-uri /frame-ancestors",
                "report-uri /frame-ancestors; frame-ancestors 'none'",
            ),
        ] {
            let mut headers = HeaderMap::new();
            headers.insert(
                header::CONTENT_SECURITY_POLICY,
                HeaderValue::from_static(before),
            );
            secure(&mut headers);
            let values: Vec<_> = headers
                .get_all(header::CONTENT_SECURITY_POLICY)
                .iter()
                .collect();
            assert_eq!(values, [after]);
        }
    }
}

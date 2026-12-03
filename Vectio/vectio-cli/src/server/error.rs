//! API 오류 응답.

use std::io;

use axum::{
    Json,
    extract::multipart::MultipartError,
    http::StatusCode,
    response::{IntoResponse, Response},
};

use super::store::{StoreError, warn};
use vectio_core::model::{ErrorBody, ErrorDetail};

const INVALID_REQUEST: &str = "INVALID_REQUEST";
const ITEM_TOO_LARGE: &str = "ITEM_TOO_LARGE";
const UPLOAD_TIMEOUT: &str = "UPLOAD_TIMEOUT";

/// `{"error": {"code", "message"}}`로 응답하는 오류.
#[derive(Debug)]
pub struct ApiError {
    status: StatusCode,
    code: &'static str,
    message: String,
}

impl ApiError {
    pub fn new(status: StatusCode, code: &'static str, message: &str) -> Self {
        Self {
            status,
            code,
            message: message.to_string(),
        }
    }

    /// 400 `INVALID_REQUEST`.
    pub(super) fn invalid(message: &str) -> Self {
        Self::new(StatusCode::BAD_REQUEST, INVALID_REQUEST, message)
    }

    /// 404 `NOT_FOUND`.
    pub(super) fn not_found(message: &str) -> Self {
        Self::new(StatusCode::NOT_FOUND, "NOT_FOUND", message)
    }

    /// 405. 코드 목록에 따로 없으므로 `INVALID_REQUEST`를 쓴다.
    pub(super) fn method_not_allowed() -> Self {
        Self::new(
            StatusCode::METHOD_NOT_ALLOWED,
            INVALID_REQUEST,
            "허용되지 않은 메서드입니다",
        )
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let body = ErrorBody {
            error: ErrorDetail {
                code: self.code.to_string(),
                message: self.message,
            },
        };
        (self.status, Json(body)).into_response()
    }
}

impl From<StoreError> for ApiError {
    fn from(e: StoreError) -> Self {
        let (status, code) = match &e {
            StoreError::TooLarge => (StatusCode::PAYLOAD_TOO_LARGE, ITEM_TOO_LARGE),
            StoreError::Full => (StatusCode::INSUFFICIENT_STORAGE, "STORAGE_FULL"),
            StoreError::InvalidText => (StatusCode::UNPROCESSABLE_ENTITY, "INVALID_TEXT"),
            StoreError::Idle => (StatusCode::REQUEST_TIMEOUT, UPLOAD_TIMEOUT),
            StoreError::NotFound => (StatusCode::NOT_FOUND, "NOT_FOUND"),
            StoreError::Body(source) => return body_error(source),
            StoreError::Locked | StoreError::Io(_) => {
                // 상세는 응답에 넣지 않고 로그에만 남긴다
                warn(format_args!("요청 처리 실패: {e}"));
                return Self::new(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "INTERNAL_ERROR",
                    "서버 내부 오류가 발생했습니다",
                );
            }
        };
        Self::new(status, code, &e.to_string())
    }
}

impl From<MultipartError> for ApiError {
    fn from(e: MultipartError) -> Self {
        multipart_error(&e)
    }
}

/// 본문 스트림 오류. 멀티파트 오류를 감싼 것이면 그 상태를 따른다.
fn body_error(e: &io::Error) -> ApiError {
    match e
        .get_ref()
        .and_then(|inner| inner.downcast_ref::<MultipartError>())
    {
        Some(inner) => multipart_error(inner),
        None => ApiError::invalid("요청 본문을 읽지 못했습니다"),
    }
}

/// 본문 한도 초과는 항목 상한 초과와 같은 코드로, 나머지는 잘못된 요청으로 본다.
fn multipart_error(e: &MultipartError) -> ApiError {
    if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
        return StoreError::TooLarge.into();
    }
    ApiError::invalid("멀티파트 본문을 해석하지 못했습니다")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn 내부_오류의_상세는_응답에_없다() {
        for e in [
            StoreError::Locked,
            StoreError::Io(io::Error::other("/secret/path")),
        ] {
            let response = ApiError::from(e).into_response();
            assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
            let body = axum::body::to_bytes(response.into_body(), 1024)
                .await
                .unwrap();
            let body: ErrorBody = serde_json::from_slice(&body).unwrap();
            assert_eq!(body.error.code, "INTERNAL_ERROR");
            assert_eq!(body.error.message, "서버 내부 오류가 발생했습니다");
        }
    }

    #[test]
    fn 저장소_오류_대응() {
        let body = || StoreError::Body(io::Error::other("끊김"));
        let cases = [
            (StoreError::NotFound, 404, "NOT_FOUND"),
            (body(), 400, INVALID_REQUEST),
        ];
        for (e, status, code) in cases {
            let e = ApiError::from(e);
            assert_eq!((e.status.as_u16(), e.code), (status, code));
        }
    }
}

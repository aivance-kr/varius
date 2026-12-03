//! 멀티파트 업로드 핸들러.

use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use axum::{
    Extension, Json,
    body::Body,
    extract::{
        FromRequest, Multipart, Request, State,
        multipart::{Field, MultipartError},
    },
    http::StatusCode,
    response::{IntoResponse, Response},
};
use futures_util::{StreamExt, TryStreamExt};

use super::{
    AppState, LogItem,
    error::ApiError,
    store::{StoreError, UploadKind},
};
use vectio_core::names::sanitize_upload;

const MAX_KIND: usize = 16;
const MAX_NAME: usize = 4 * 1024;
/// `content`가 시작되기 전까지 받는 최대 바이트.
///
/// 파서는 경계와 필드 헤더를 찾을 때까지 본문을 메모리에 쌓으므로 따로 제한한다.
/// 파서가 `content` 내용까지 앞당겨 받을 수 있어 수신 버퍼(약 400KB)보다 넉넉해야 한다.
const MAX_HEAD: usize = 2 * 1024 * 1024;

/// `POST /api/v1/items`. 필드는 `kind`, `name`(선택), `content` 순서다.
pub(super) async fn upload(
    State(state): State<AppState>,
    request: Request,
) -> Result<Response, ApiError> {
    let in_content = Arc::new(AtomicBool::new(false));
    let request = limit_head(request, in_content.clone());
    let mut form = Multipart::from_request(request, &state)
        .await
        .map_err(|_| ApiError::invalid("multipart/form-data 요청이 아닙니다"))?;
    let idle = state.idle;

    let kind = next_field(&mut form, idle).await?;
    if kind.name() != Some("kind") {
        return Err(unexpected_field());
    }
    let kind = match read_small(kind, MAX_KIND, idle).await?.as_str() {
        "text" => UploadKind::Text,
        "file" => UploadKind::File,
        _ => return Err(ApiError::invalid("kind는 text 또는 file이어야 합니다")),
    };

    let mut field = next_field(&mut form, idle).await?;
    let mut name = None;
    if field.name() == Some("name") {
        name = sanitize_upload(&read_small(field, MAX_NAME, idle).await?);
        field = next_field(&mut form, idle).await?;
    }
    if field.name() != Some("content") {
        return Err(unexpected_field());
    }
    in_content.store(true, Ordering::Relaxed);

    let body = field.map_err(io::Error::other);
    let item = state.store.receive(kind, name, body, idle).await?;
    let log = Extension(LogItem::from(&item));
    Ok((StatusCode::CREATED, log, Json(item)).into_response())
}

/// `in_content`가 켜지기 전에 받는 양을 제한한다.
fn limit_head(request: Request, in_content: Arc<AtomicBool>) -> Request {
    request.map(|body| {
        let mut seen: usize = 0;
        Body::from_stream(body.into_data_stream().map(move |chunk| {
            let chunk = chunk.map_err(io::Error::other)?;
            if !in_content.load(Ordering::Relaxed) {
                seen = seen.saturating_add(chunk.len());
                if seen > MAX_HEAD {
                    return Err(io::Error::other("content 앞부분이 너무 깁니다"));
                }
            }
            Ok(chunk)
        }))
    })
}

async fn next_field(form: &mut Multipart, idle: Duration) -> Result<Field<'_>, ApiError> {
    timed(idle, form.next_field())
        .await?
        .ok_or_else(unexpected_field)
}

/// 짧은 필드를 읽는다. `max`바이트를 넘거나 UTF-8이 아니면 거부한다.
async fn read_small(mut field: Field<'_>, max: usize, idle: Duration) -> Result<String, ApiError> {
    let mut value = Vec::new();
    while let Some(chunk) = timed(idle, field.chunk()).await? {
        if value.len() + chunk.len() > max {
            return Err(ApiError::invalid("필드 값이 너무 깁니다"));
        }
        value.extend_from_slice(&chunk);
    }
    String::from_utf8(value).map_err(|_| ApiError::invalid("필드 값이 UTF-8이 아닙니다"))
}

/// 유휴 제한 시간 안에 끝나지 않으면 `UPLOAD_TIMEOUT`이다.
async fn timed<T>(
    idle: Duration,
    read: impl Future<Output = Result<T, MultipartError>>,
) -> Result<T, ApiError> {
    match tokio::time::timeout(idle, read).await {
        Ok(result) => Ok(result?),
        Err(_) => Err(StoreError::Idle.into()),
    }
}

fn unexpected_field() -> ApiError {
    ApiError::invalid("필드는 kind, name(선택), content 순서여야 합니다")
}

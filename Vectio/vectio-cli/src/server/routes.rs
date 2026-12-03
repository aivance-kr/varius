//! 항목 조회·원본·삭제 핸들러.

use axum::{
    Extension, Json,
    body::Body,
    extract::{
        Path, Query, State,
        rejection::{PathRejection, QueryRejection},
    },
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use tokio::io::AsyncReadExt;
use tokio_util::io::ReaderStream;
use unicode_normalization::UnicodeNormalization;
use uuid::Uuid;

use super::{
    AppState, LogItem,
    error::ApiError,
    store::{ListQuery, StoreError},
};
use vectio_core::{
    model::{Item, ItemList, Kind},
    names::text_name,
};

const DEFAULT_LIMIT: usize = 100;
const MAX_LIMIT: usize = 500;
/// 원본을 읽는 단위. `ReaderStream` 기본값(4KB)은 큰 파일에서 읽기 횟수가 너무 많다.
const READ_BUFFER: usize = 64 * 1024;

/// 목록 질의 문자열.
#[derive(Debug, Deserialize)]
pub(super) struct ListParams {
    kind: Option<String>,
    name: Option<String>,
    limit: Option<String>,
    before: Option<String>,
}

/// 원본 질의 문자열.
#[derive(Debug, Deserialize)]
pub(super) struct ContentParams {
    inline: Option<String>,
}

/// `GET /api/v1/items`.
pub(super) async fn list(
    State(state): State<AppState>,
    params: Result<Query<ListParams>, QueryRejection>,
) -> Result<Json<ItemList>, ApiError> {
    let query = list_query(query(params)?)?;
    Ok(Json(state.store.list(&query)))
}

/// `GET /api/v1/items/{id}`.
pub(super) async fn show(
    State(state): State<AppState>,
    id: Result<Path<String>, PathRejection>,
) -> Result<Response, ApiError> {
    let item = find(&state, &item_id(id)?)?;
    let log = Extension(LogItem::from(&item));
    Ok((log, Json(item)).into_response())
}

/// `GET /api/v1/items/{id}/content`. 업로드된 내용을 UI와 같은 출처에서 렌더링하지 않게 한다.
pub(super) async fn content(
    State(state): State<AppState>,
    id: Result<Path<String>, PathRejection>,
    params: Result<Query<ContentParams>, QueryRejection>,
) -> Result<Response, ApiError> {
    let inline = match query(params)?.inline.as_deref() {
        None => false,
        Some("1") => true,
        Some(_) => return Err(ApiError::invalid("inline은 1이어야 합니다")),
    };
    let (item, file) = state.store.open_data(&item_id(id)?).await?;
    if inline && item.kind != Kind::Image {
        return Err(ApiError::invalid("이미지만 인라인으로 볼 수 있습니다"));
    }
    let name = match &item.name {
        Some(name) => name.clone(),
        None => text_name(&item.id),
    };
    let disposition = if inline {
        disposition("inline", &name)
    } else {
        content_disposition(&name)
    };
    let mime = HeaderValue::from_str(&item.mime)
        .unwrap_or(HeaderValue::from_static("application/octet-stream"));
    let headers = [
        (header::CONTENT_TYPE, mime),
        (header::CONTENT_LENGTH, HeaderValue::from(item.size)),
        (header::CONTENT_DISPOSITION, disposition),
        (
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ),
        (
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static("sandbox"),
        ),
        (
            header::CACHE_CONTROL,
            HeaderValue::from_static("private, no-store"),
        ),
        (
            header::HeaderName::from_static("cross-origin-resource-policy"),
            HeaderValue::from_static("same-origin"),
        ),
    ];
    let log = Extension(LogItem::from(&item));
    // 선언한 길이보다 많이 보내지 않는다
    let stream = ReaderStream::with_capacity(file.take(item.size), READ_BUFFER);
    Ok((headers, log, Body::from_stream(stream)).into_response())
}

/// `DELETE /api/v1/items/{id}`.
pub(super) async fn remove(
    State(state): State<AppState>,
    id: Result<Path<String>, PathRejection>,
) -> Result<Response, ApiError> {
    // 저장소의 삭제는 만료 항목도 지우므로 먼저 조회해 없는 항목으로 답한다
    let item = find(&state, &item_id(id)?)?;
    state.store.remove(&item.id).await?;
    let log = Extension(LogItem::from(&item));
    Ok((StatusCode::NO_CONTENT, log).into_response())
}

/// 내려받기용 `Content-Disposition` 값. 어떤 이름이어도 유효한 ASCII 헤더가 된다.
pub fn content_disposition(name: &str) -> HeaderValue {
    disposition("attachment", name)
}

fn disposition(kind: &'static str, name: &str) -> HeaderValue {
    let fallback = name.replace(
        |c: char| !matches!(c, ' '..='~') || matches!(c, '"' | '\\'),
        "_",
    );
    let encoded = percent_encode(name);
    let value = format!("{kind}; filename=\"{fallback}\"; filename*=UTF-8''{encoded}");
    // 위에서 ASCII 표시 문자만 남겼으므로 실패하지 않는다
    HeaderValue::from_str(&value).unwrap_or(HeaderValue::from_static(kind))
}

/// RFC 8187 `attr-char`가 아닌 바이트를 퍼센트 인코딩한다.
fn percent_encode(s: &str) -> String {
    const HEX: [char; 16] = [
        '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', 'A', 'B', 'C', 'D', 'E', 'F',
    ];
    let mut encoded = String::with_capacity(s.len());
    for byte in s.bytes() {
        if byte.is_ascii_alphanumeric() || b"!#$&+-.^_`|~".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            encoded.push('%');
            encoded.push(HEX[usize::from(byte >> 4)]);
            encoded.push(HEX[usize::from(byte & 0xf)]);
        }
    }
    encoded
}

fn find(state: &AppState, id: &str) -> Result<Item, ApiError> {
    Ok(state.store.get(id).ok_or(StoreError::NotFound)?)
}

/// 경로의 ID. 형식은 검사하지 않고, 저장된 ID와 일치하지 않으면 없는 항목으로 본다.
fn item_id(id: Result<Path<String>, PathRejection>) -> Result<String, ApiError> {
    match id {
        Ok(Path(id)) => Ok(id),
        // UTF-8이 아닌 경로
        Err(_) => Err(StoreError::NotFound.into()),
    }
}

fn query<T>(params: Result<Query<T>, QueryRejection>) -> Result<T, ApiError> {
    match params {
        Ok(Query(params)) => Ok(params),
        Err(_) => Err(ApiError::invalid("질의 문자열이 올바르지 않습니다")),
    }
}

fn list_query(params: ListParams) -> Result<ListQuery, ApiError> {
    let kinds = match &params.kind {
        Some(kinds) => kinds.split(',').map(parse_kind).collect::<Result<_, _>>()?,
        None => Vec::new(),
    };
    let limit = match &params.limit {
        Some(limit) => limit
            .parse()
            .ok()
            .filter(|limit| (1..=MAX_LIMIT).contains(limit))
            .ok_or_else(|| ApiError::invalid("limit은 1 이상 500 이하여야 합니다"))?,
        None => DEFAULT_LIMIT,
    };
    let before = match &params.before {
        Some(before) => {
            let id = Uuid::try_parse(before)
                .map_err(|_| ApiError::invalid("before가 올바른 ID가 아닙니다"))?;
            // 문자열로 비교하므로 저장된 ID와 같은 표기로 맞춘다
            Some(id.to_string())
        }
        None => None,
    };
    Ok(ListQuery {
        kinds,
        name: params.name.map(|name| name.nfc().collect()),
        limit,
        before,
    })
}

fn parse_kind(kind: &str) -> Result<Kind, ApiError> {
    match kind {
        "text" => Ok(Kind::Text),
        "image" => Ok(Kind::Image),
        "file" => Ok(Kind::File),
        _ => Err(ApiError::invalid(
            "kind는 text, image, file 중에서 쉼표로 구분해야 합니다",
        )),
    }
}

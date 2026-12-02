//! 허브 HTTP 클라이언트.

use std::{env, error::Error, time::Duration};

use reqwest::{
    Body, RequestBuilder, Response, Url,
    multipart::{Form, Part},
    redirect::Policy,
};
use serde::de::DeserializeOwned;

use super::CliError;
use crate::{
    model::{ErrorBody, Item, ItemList, Kind},
    names::display_safe,
};

const URL_ENV: &str = "VECTIO_URL";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// 메모리에 읽는 JSON 응답의 최대 크기. 항목 500개의 메타데이터가 들어가야 한다.
const MAX_JSON: usize = 4 * 1024 * 1024;

/// 허브 하나에 접속하는 클라이언트.
#[derive(Debug, Clone)]
pub struct Client {
    http: reqwest::Client,
    base: Url,
}

impl Client {
    /// 환경변수 `VECTIO_URL`의 허브에 접속한다.
    pub fn from_env() -> Result<Self, CliError> {
        match env::var(URL_ENV) {
            Ok(base) if !base.is_empty() => Self::new(&base),
            Err(env::VarError::NotUnicode(_)) => Err(invalid_url()),
            Ok(_) | Err(env::VarError::NotPresent) => Err(CliError::Runtime(format!(
                "허브 주소가 없습니다. {URL_ENV}을 설정하세요 (예: {URL_ENV}=http://ubuntu-server:18080)"
            ))),
        }
    }

    /// `http`/`https` 주소의 허브에 접속한다. 끝의 `/`는 있어도 된다.
    pub fn new(base: &str) -> Result<Self, CliError> {
        let base = Url::parse(base).map_err(|_| invalid_url())?;
        let valid = matches!(base.scheme(), "http" | "https")
            && base.query().is_none()
            && base.fragment().is_none();
        if !valid {
            return Err(invalid_url());
        }
        // 대용량 전송이 끊기지 않도록 전체 제한 시간은 두지 않는다
        let http = reqwest::Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .no_proxy()
            .redirect(Policy::none())
            .build()
            .map_err(|e| {
                CliError::Runtime(format!(
                    "HTTP 클라이언트를 만들지 못했습니다: {}",
                    cause(&e)
                ))
            })?;
        Ok(Self { http, base })
    }

    /// 최신순 목록. `kinds`가 비어 있으면 모든 종류다.
    pub async fn list(
        &self,
        kinds: &[Kind],
        name: Option<&str>,
        limit: usize,
    ) -> Result<Vec<Item>, CliError> {
        let mut url = self.url(&["items"])?;
        {
            let mut query = url.query_pairs_mut();
            query.append_pair("limit", &limit.to_string());
            if !kinds.is_empty() {
                let kinds: Vec<_> = kinds.iter().copied().map(kind_name).collect();
                query.append_pair("kind", &kinds.join(","));
            }
            if let Some(name) = name {
                query.append_pair("name", name);
            }
        }
        let list: ItemList = self.json(self.http.get(url)).await?;
        Ok(list.items)
    }

    /// 항목을 올린다. 길이를 모르는 본문이면 `len`은 `None`이다.
    pub async fn upload(
        &self,
        kind: &str,
        name: Option<String>,
        body: Body,
        len: Option<u64>,
    ) -> Result<Item, CliError> {
        let part = match len {
            Some(len) => Part::stream_with_length(body, len),
            None => Part::stream(body),
        };
        // 서버는 이 순서로만 받는다
        let mut form = Form::new().text("kind", kind.to_string());
        if let Some(name) = name {
            form = form.text("name", name);
        }
        let form = form.part("content", part);
        let url = self.url(&["items"])?;
        self.json(self.http.post(url).multipart(form)).await
    }

    /// 항목의 원본. 본문은 호출자가 스트림으로 읽는다.
    pub async fn content(&self, id: &str) -> Result<Response, CliError> {
        let url = self.url(&["items", id, "content"])?;
        self.send(self.http.get(url)).await
    }

    fn url(&self, path: &[&str]) -> Result<Url, CliError> {
        let mut url = self.base.clone();
        url.path_segments_mut()
            .map_err(|()| invalid_url())?
            .pop_if_empty()
            .extend(["api", "v1"])
            .extend(path);
        Ok(url)
    }

    async fn json<T: DeserializeOwned>(&self, request: RequestBuilder) -> Result<T, CliError> {
        let response = self.send(request).await?;
        let body = self.read_json(response).await?;
        serde_json::from_slice(&body)
            .map_err(|_| CliError::Runtime("허브의 응답을 해석하지 못했습니다".to_string()))
    }

    /// 요청을 보내고 성공 응답만 돌려준다.
    async fn send(&self, request: RequestBuilder) -> Result<Response, CliError> {
        let response = request.send().await.map_err(|e| self.failed(&e))?;
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }
        let body = self.read_json(response).await.unwrap_or_default();
        Err(CliError::Runtime(
            match serde_json::from_slice::<ErrorBody>(&body) {
                Ok(body) => display_safe(&body.error.message),
                Err(_) => format!("허브가 예상하지 못한 응답을 보냈습니다 ({status})"),
            },
        ))
    }

    async fn read_json(&self, mut response: Response) -> Result<Vec<u8>, CliError> {
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|e| self.failed(&e))? {
            if body.len() + chunk.len() > MAX_JSON {
                return Err(CliError::Runtime("허브의 응답이 너무 깁니다".to_string()));
            }
            body.extend_from_slice(&chunk);
        }
        Ok(body)
    }

    /// 통신 오류. 주소의 계정 정보와 경로는 출력하지 않는다.
    fn failed(&self, e: &reqwest::Error) -> CliError {
        let origin = self.base.origin().ascii_serialization();
        CliError::Runtime(format!(
            "허브({origin})와 통신하지 못했습니다: {}",
            cause(e)
        ))
    }
}

/// API와 출력에 쓰는 종류 이름.
pub(super) fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Text => "text",
        Kind::Image => "image",
        Kind::File => "file",
    }
}

/// 값에 계정 정보가 있을 수 있어 메시지에 넣지 않는다.
fn invalid_url() -> CliError {
    CliError::Runtime(format!(
        "{URL_ENV}이 올바른 http 또는 https 주소가 아닙니다 (예: {URL_ENV}=http://ubuntu-server:18080)"
    ))
}

/// 가장 안쪽 원인. 바깥쪽 메시지에는 주소만 있고 이유가 없다.
pub(super) fn cause(e: &reqwest::Error) -> String {
    let mut inner: &dyn Error = e;
    while let Some(source) = inner.source() {
        inner = source;
    }
    display_safe(&inner.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 주소() {
        for base in ["http://hub:8080", "http://hub:8080/", "HTTP://hub:8080"] {
            let client = Client::new(base).unwrap();
            let url = client.url(&["items"]).unwrap();
            assert_eq!(url.as_str(), "http://hub:8080/api/v1/items");
        }
        let client = Client::new("https://hub/vectio/").unwrap();
        let url = client.url(&["items", "a/b", "content"]).unwrap();
        assert_eq!(
            url.as_str(),
            "https://hub/vectio/api/v1/items/a%2Fb/content"
        );
        for base in ["", "hub:8080", "ftp://hub", "http://hub?a", "http://hub#a"] {
            assert!(Client::new(base).is_err(), "{base}");
        }
    }
}

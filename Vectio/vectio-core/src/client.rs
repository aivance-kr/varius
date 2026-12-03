//! 허브 HTTP 클라이언트: 목록 조회, 업로드, 원본 내려받기, 삭제, SSE 구독.

use std::{env, path::Path, time::Duration};

use futures_util::{Stream, StreamExt, stream};
use reqwest::{
    Body, RequestBuilder, Response, Url,
    multipart::{Form, Part},
    redirect::Policy,
};
use serde::{Deserialize, de::DeserializeOwned};

use crate::{
    Error,
    model::{ErrorBody, Item, ItemList, Kind},
    names::display_safe,
    settings,
};

/// 허브 주소를 담는 환경변수.
pub const URL_ENV: &str = "VECTIO_URL";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// 메모리에 읽는 JSON 응답의 최대 크기. 항목 500개의 메타데이터가 들어가야 한다.
const MAX_JSON: usize = 4 * 1024 * 1024;
/// SSE 이벤트 하나의 최대 크기. 항목 메타데이터 하나만 실리므로 넉넉하다.
const MAX_EVENT: usize = 1024 * 1024;

/// 허브 하나에 접속하는 클라이언트.
#[derive(Debug, Clone)]
pub struct Client {
    http: reqwest::Client,
    base: Url,
}

/// SSE로 받는 목록 변경 알림.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// 항목이 추가되었다.
    Added(Item),
    /// 항목이 삭제되었다.
    Removed { id: String },
    /// 알림을 놓쳤다. 목록을 다시 조회해야 한다.
    Resync,
}

impl Client {
    /// 환경변수 `VECTIO_URL`의 허브에 접속한다. 없으면 데스크톱 앱 설정 파일의 주소를 쓴다.
    ///
    /// 터미널에서 지정한 `VECTIO_URL`이 우선이다. 앱을 설치하고 주소를 입력했다면 환경변수 없이도 동작한다.
    pub fn from_env() -> Result<Self, Error> {
        Self::from_env_or(settings::settings_path().as_deref())
    }

    /// 앱 설정 파일 경로를 받는 [`Client::from_env`](`None`이면 설정 파일을 보지 않는다).
    fn from_env_or(settings_path: Option<&Path>) -> Result<Self, Error> {
        match env::var(URL_ENV) {
            Ok(base) if !base.is_empty() => Self::new(&base),
            Err(env::VarError::NotUnicode(_)) => Err(invalid_url()),
            Ok(_) | Err(env::VarError::NotPresent) => {
                let saved = match settings_path {
                    Some(path) => settings::saved_server(path)?,
                    None => None,
                };
                match saved {
                    Some(url) => Self::new(url.as_str()),
                    None => Err(Error::new(format!(
                        "허브 주소가 없습니다. 데스크톱 앱에서 주소를 입력하거나 {URL_ENV}을 설정하세요 (예: {URL_ENV}=http://martin-server:18080)"
                    ))),
                }
            }
        }
    }

    /// `http`/`https` 주소의 허브에 접속한다. 끝의 `/`는 있어도 된다.
    pub fn new(base: &str) -> Result<Self, Error> {
        let base = Url::parse(base).map_err(|_| invalid_url())?;
        let valid = matches!(base.scheme(), "http" | "https")
            && base.query().is_none()
            && base.fragment().is_none();
        if !valid {
            return Err(invalid_url());
        }
        // 대용량 전송과 SSE가 끊기지 않도록 전체 제한 시간은 두지 않는다
        let http = reqwest::Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .no_proxy()
            .redirect(Policy::none())
            .build()
            .map_err(|e| {
                Error::new(format!(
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
    ) -> Result<Vec<Item>, Error> {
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
    ) -> Result<Item, Error> {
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
    pub async fn content(&self, id: &str) -> Result<Response, Error> {
        let url = self.url(&["items", id, "content"])?;
        self.send(self.http.get(url)).await
    }

    /// 항목의 원본을 메모리로 받는다. `max` 바이트를 넘으면 받기를 멈추고 오류를 낸다.
    /// 클립보드처럼 작은 본문에만 쓰고, 파일 저장은 [`Client::content`]로 스트림을 읽는다.
    pub async fn content_bytes(&self, id: &str, max: u64) -> Result<Vec<u8>, Error> {
        let too_large = || Error::new(format!("{max}바이트보다 큰 항목은 받지 않습니다"));
        let mut response = self.content(id).await?;
        let mut body = Vec::new();
        // 서버가 알린 크기를 믿지 않고 받은 양으로 상한을 지킨다
        while let Some(chunk) = response.chunk().await.map_err(|e| self.failed(&e))? {
            if (body.len() + chunk.len()) as u64 > max {
                return Err(too_large());
            }
            body.extend_from_slice(&chunk);
        }
        Ok(body)
    }

    /// 항목을 삭제한다.
    pub async fn delete(&self, id: &str) -> Result<(), Error> {
        let url = self.url(&["items", id])?;
        self.send(self.http.delete(url)).await?;
        Ok(())
    }

    /// 목록 변경 알림을 구독한다. 연결이 끊기면 스트림이 끝나며, 다시 구독한 뒤 목록을 조회해야 한다.
    pub async fn subscribe(
        &self,
    ) -> Result<impl Stream<Item = Result<Event, Error>> + use<>, Error> {
        let url = self.url(&["events"])?;
        let response = self.send(self.http.get(url)).await?;
        let origin = self.base.origin().ascii_serialization();
        let chunks = response
            .bytes_stream()
            .map(move |chunk| chunk.map_err(|e| failed_at(&origin, &e)));
        Ok(events(chunks))
    }

    fn url(&self, path: &[&str]) -> Result<Url, Error> {
        let mut url = self.base.clone();
        url.path_segments_mut()
            .map_err(|()| invalid_url())?
            .pop_if_empty()
            .extend(["api", "v1"])
            .extend(path);
        Ok(url)
    }

    async fn json<T: DeserializeOwned>(&self, request: RequestBuilder) -> Result<T, Error> {
        let response = self.send(request).await?;
        let body = self.read_json(response).await?;
        serde_json::from_slice(&body).map_err(|_| Error::new("허브의 응답을 해석하지 못했습니다"))
    }

    /// 요청을 보내고 성공 응답만 돌려준다.
    async fn send(&self, request: RequestBuilder) -> Result<Response, Error> {
        let response = request.send().await.map_err(|e| self.failed(&e))?;
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }
        let body = self.read_json(response).await.unwrap_or_default();
        Err(Error::new(
            match serde_json::from_slice::<ErrorBody>(&body) {
                Ok(body) => display_safe(&body.error.message),
                Err(_) => format!("허브가 예상하지 못한 응답을 보냈습니다 ({status})"),
            },
        ))
    }

    async fn read_json(&self, mut response: Response) -> Result<Vec<u8>, Error> {
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|e| self.failed(&e))? {
            if body.len() + chunk.len() > MAX_JSON {
                return Err(Error::new("허브의 응답이 너무 깁니다"));
            }
            body.extend_from_slice(&chunk);
        }
        Ok(body)
    }

    /// 통신 오류. 주소의 계정 정보와 경로는 출력하지 않는다.
    fn failed(&self, e: &reqwest::Error) -> Error {
        failed_at(&self.base.origin().ascii_serialization(), e)
    }
}

fn failed_at(origin: &str, e: &reqwest::Error) -> Error {
    Error::new(format!(
        "허브({origin})와 통신하지 못했습니다: {}",
        cause(e)
    ))
}

/// API와 출력에 쓰는 종류 이름.
pub fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Text => "text",
        Kind::Image => "image",
        Kind::File => "file",
    }
}

/// 값에 계정 정보가 있을 수 있어 메시지에 넣지 않는다.
fn invalid_url() -> Error {
    Error::new(format!(
        "{URL_ENV}이 올바른 http 또는 https 주소가 아닙니다 (예: {URL_ENV}=http://martin-server:18080)"
    ))
}

/// 가장 안쪽 원인. 바깥쪽 메시지에는 주소만 있고 이유가 없다.
pub fn cause(e: &reqwest::Error) -> String {
    let mut inner: &dyn std::error::Error = e;
    while let Some(source) = inner.source() {
        inner = source;
    }
    display_safe(&inner.to_string())
}

/// 바이트 청크 스트림을 SSE 이벤트 스트림으로 바꾼다. 모르는 이벤트와 주석(keep-alive)은 건너뛴다.
fn events<S, B>(chunks: S) -> impl Stream<Item = Result<Event, Error>>
where
    S: Stream<Item = Result<B, Error>> + Unpin,
    B: AsRef<[u8]>,
{
    stream::unfold(
        (chunks, Parser::default(), false),
        |(mut chunks, mut parser, done)| async move {
            if done {
                return None;
            }
            loop {
                match parser.next_event() {
                    Ok(Some(event)) => return Some((Ok(event), (chunks, parser, false))),
                    Ok(None) => {}
                    Err(e) => return Some((Err(e), (chunks, parser, true))),
                }
                match chunks.next().await {
                    Some(Ok(chunk)) => {
                        if let Err(e) = parser.push(chunk.as_ref()) {
                            return Some((Err(e), (chunks, parser, true)));
                        }
                    }
                    Some(Err(e)) => return Some((Err(e), (chunks, parser, true))),
                    None => return None,
                }
            }
        },
    )
}

/// 줄 단위 SSE 해석기. 받은 바이트를 모아 두었다가 빈 줄에서 이벤트를 만든다.
#[derive(Debug, Default)]
struct Parser {
    buffer: Vec<u8>,
    name: String,
    data: String,
}

/// `removed` 이벤트 본문.
#[derive(Deserialize)]
struct Removed {
    id: String,
}

impl Parser {
    fn push(&mut self, chunk: &[u8]) -> Result<(), Error> {
        if self.buffer.len() + chunk.len() > MAX_EVENT {
            return Err(Error::new("허브의 알림이 너무 깁니다"));
        }
        self.buffer.extend_from_slice(chunk);
        Ok(())
    }

    /// 완성된 이벤트가 있으면 하나 꺼낸다.
    fn next_event(&mut self) -> Result<Option<Event>, Error> {
        while let Some(end) = self.buffer.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = self.buffer.drain(..=end).collect();
            let line = line.strip_suffix(b"\n").unwrap_or(&line);
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            let line = std::str::from_utf8(line)
                .map_err(|_| Error::new("허브의 알림이 UTF-8이 아닙니다"))?;
            if line.is_empty() {
                if let Some(event) = self.dispatch()? {
                    return Ok(Some(event));
                }
                continue;
            }
            let (field, value) = line.split_once(':').unwrap_or((line, ""));
            let value = value.strip_prefix(' ').unwrap_or(value);
            match field {
                "event" => value.clone_into(&mut self.name),
                "data" => {
                    if !self.data.is_empty() {
                        self.data.push('\n');
                    }
                    self.data.push_str(value);
                }
                // 주석(keep-alive), id, retry는 쓰지 않는다
                _ => {}
            }
        }
        Ok(None)
    }

    fn dispatch(&mut self) -> Result<Option<Event>, Error> {
        let name = std::mem::take(&mut self.name);
        let data = std::mem::take(&mut self.data);
        let invalid = || Error::new("허브의 알림을 해석하지 못했습니다");
        Ok(match name.as_str() {
            "added" => Some(Event::Added(
                serde_json::from_str(&data).map_err(|_| invalid())?,
            )),
            "removed" => {
                let removed: Removed = serde_json::from_str(&data).map_err(|_| invalid())?;
                Some(Event::Removed { id: removed.id })
            }
            "resync" => Some(Event::Resync),
            _ => None,
        })
    }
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

    fn item_json() -> &'static str {
        r#"{"id":"a","kind":"text","name":null,"size":1,"mime":"text/plain","preview":"x","created_at":1,"expires_at":2}"#
    }

    async fn parse(chunks: Vec<&str>) -> Vec<Result<Event, Error>> {
        let chunks = stream::iter(chunks.into_iter().map(|c| Ok::<_, Error>(c.as_bytes())));
        events(chunks).collect().await
    }

    #[tokio::test]
    async fn sse_이벤트_해석() {
        let added = format!("event: added\ndata: {}\n\n", item_json());
        // 청크가 줄 중간에서 끊겨도, CRLF여도, 주석이 섞여도 해석한다
        let (a, b) = added.split_at(20);
        let events = parse(vec![
            ": keep-alive\n\n",
            a,
            b,
            "event: removed\r\ndata: {\"id\":\"a\"}\r\n\r\n",
            "event: unknown\ndata: {}\n\n",
            "event: resync\ndata: {}\n\n",
        ])
        .await;
        let events: Vec<Event> = events.into_iter().map(Result::unwrap).collect();
        let Event::Added(item) = &events[0] else {
            panic!("added여야 한다: {events:?}");
        };
        assert_eq!(item.id, "a");
        assert_eq!(item.kind, Kind::Text);
        assert_eq!(
            events[1..],
            [
                Event::Removed {
                    id: "a".to_string()
                },
                Event::Resync
            ]
        );
    }

    #[tokio::test]
    async fn sse_잘못된_본문은_오류로_끝낸다() {
        let events = parse(vec!["event: added\ndata: {}\n\n", "event: resync\n\n"]).await;
        assert_eq!(events.len(), 1);
        assert!(events[0].is_err());
    }

    #[test]
    fn sse_너무_긴_알림은_거부() {
        let mut parser = Parser::default();
        assert!(parser.push(&vec![b'a'; MAX_EVENT + 1]).is_err());
    }
}

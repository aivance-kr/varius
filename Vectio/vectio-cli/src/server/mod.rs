//! 허브 서버: 기동, 라우터, 종료.

pub mod addr;
pub mod error;
mod events;
mod guard;
mod receive;
mod routes;
pub mod store;
mod ui;
mod upload;

use std::{
    fmt,
    io::{self, Write},
    net::SocketAddr,
    path::PathBuf,
    sync::Arc,
    time::Duration,
};

use axum::{
    Router,
    extract::{DefaultBodyLimit, Request},
    middleware::{self, Next},
    response::Response,
    routing::get,
};
use tokio::{
    net::TcpListener,
    sync::{Semaphore, watch},
    task::JoinSet,
    time::{MissedTickBehavior, interval, timeout},
};

use self::{
    addr::{HostPolicy, validate_bind},
    error::ApiError,
    store::{Limits, Store, StoreError, SystemClock},
};
use vectio_core::model::{Item, Kind};

/// 요청 본문에서 `content` 외의 부분에 허용하는 크기.
const BODY_OVERHEAD: u64 = 64 * 1024;
const SWEEP_INTERVAL: Duration = Duration::from_secs(60);
/// 동시에 열 수 있는 SSE 구독 수. 넘으면 503으로 거부해 연결이 쌓여 자원이 고갈되지 않게 한다.
pub const MAX_SUBSCRIBERS: usize = 64;
/// 종료 신호 뒤 진행 중인 요청을 기다리는 최대 시간.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(10);

/// 서버 설정.
#[derive(Debug, Clone)]
pub struct ServerConfig {
    pub binds: Vec<SocketAddr>,
    pub allow_hosts: Vec<String>,
    pub data_dir: PathBuf,
    pub ttl: Duration,
    pub limits: Limits,
    /// 업로드 데이터가 오지 않을 때 기다리는 시간.
    pub idle: Duration,
}

/// 서버 기동·실행 오류.
#[derive(Debug)]
pub enum ServeError {
    /// 허용되지 않는 바인딩 주소이거나 주소가 없다.
    Address(String),
    Bind(SocketAddr, io::Error),
    Store(StoreError),
    /// 연결을 받는 태스크가 종료 신호 없이 끝났다.
    Stopped,
}

impl fmt::Display for ServeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Address(message) => f.write_str(message),
            Self::Bind(addr, e) => write!(f, "{addr}에 바인딩하지 못했습니다: {e}"),
            Self::Store(e) => write!(f, "저장소를 열지 못했습니다: {e}"),
            Self::Stopped => f.write_str("서버가 예기치 않게 멈췄습니다"),
        }
    }
}

impl std::error::Error for ServeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Bind(_, e) => Some(e),
            Self::Store(e) => Some(e),
            Self::Address(_) | Self::Stopped => None,
        }
    }
}

/// 핸들러가 공유하는 상태.
#[derive(Clone)]
pub struct AppState {
    pub store: Store,
    pub hosts: HostPolicy,
    pub idle: Duration,
    /// 종료가 시작되면 `true`가 된다.
    pub closing: watch::Receiver<bool>,
    /// 남은 SSE 구독 자리. 구독이 끝나면 돌려받는다.
    pub subscribers: Arc<Semaphore>,
}

/// 주소를 열어 둔 서버.
pub struct Server {
    /// 실제 주소와 리스너.
    listeners: Vec<(SocketAddr, TcpListener)>,
    state: AppState,
    limits: Limits,
    closing: watch::Sender<bool>,
}

impl Server {
    /// 주소를 모두 검사하고 바인딩한 뒤 저장소를 연다. 하나라도 실패하면 전체가 실패한다.
    pub async fn bind(cfg: ServerConfig) -> Result<Server, ServeError> {
        if cfg.binds.is_empty() {
            return Err(ServeError::Address("바인딩할 주소가 없습니다".to_string()));
        }
        for addr in &cfg.binds {
            validate_bind(*addr).map_err(ServeError::Address)?;
        }
        let mut listeners = Vec::with_capacity(cfg.binds.len());
        for addr in cfg.binds {
            let bind = async {
                let listener = TcpListener::bind(addr).await?;
                Ok((listener.local_addr()?, listener))
            };
            listeners.push(bind.await.map_err(|e| ServeError::Bind(addr, e))?);
        }
        let store = Store::open(&cfg.data_dir, cfg.limits, cfg.ttl, Arc::new(SystemClock))
            .await
            .map_err(ServeError::Store)?;

        let addrs = listeners.iter().map(|(addr, _)| *addr).collect();
        let (closing, receiver) = watch::channel(false);
        Ok(Server {
            listeners,
            state: AppState {
                store,
                hosts: HostPolicy::new(addrs, cfg.allow_hosts),
                idle: cfg.idle,
                closing: receiver,
                subscribers: Arc::new(Semaphore::new(MAX_SUBSCRIBERS)),
            },
            limits: cfg.limits,
            closing,
        })
    }

    /// 포트 0이 풀린 실제 주소.
    pub fn addrs(&self) -> Vec<SocketAddr> {
        self.listeners.iter().map(|(addr, _)| *addr).collect()
    }

    /// `shutdown`이 끝날 때까지 요청을 처리하고, 진행 중인 요청을 최대 10초 기다린다.
    pub async fn run(
        self,
        shutdown: impl Future<Output = ()> + Send + 'static,
    ) -> Result<(), ServeError> {
        self.run_with(shutdown, SHUTDOWN_GRACE).await
    }

    async fn run_with(
        self,
        shutdown: impl Future<Output = ()> + Send + 'static,
        grace: Duration,
    ) -> Result<(), ServeError> {
        let app = router(self.state.clone(), self.limits);
        // 이 퓨처를 버리면 태스크도 함께 중단된다
        let mut tasks = JoinSet::new();
        for (_, listener) in self.listeners {
            let service = app
                .clone()
                .into_make_service_with_connect_info::<SocketAddr>();
            let server = axum::serve(listener, service)
                .with_graceful_shutdown(closed(self.state.closing.clone()));
            tasks.spawn(async move {
                // `axum::serve`는 오류를 반환하지 않고 수락 실패를 스스로 재시도한다
                let _ = server.await;
            });
        }
        tasks.spawn(sweep(
            self.state.store,
            SWEEP_INTERVAL,
            self.state.closing.clone(),
        ));

        let stopped = tokio::select! {
            () = shutdown => Ok(()),
            _ = tasks.join_next() => Err(ServeError::Stopped),
        };
        self.closing.send_replace(true);
        // 시간을 넘긴 요청은 기다리지 않고 끝낸다
        let _ = timeout(grace, async { while tasks.join_next().await.is_some() {} }).await;
        stopped
    }
}

/// 종료가 시작될 때까지 기다린다. 서버가 사라진 경우도 종료로 본다.
async fn closed(mut closing: watch::Receiver<bool>) {
    let _ = closing.wait_for(|closing| *closing).await;
}

/// 만료 항목을 주기적으로 지운다.
async fn sweep(store: Store, every: Duration, closing: watch::Receiver<bool>) {
    let mut ticks = interval(every);
    ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut closed = std::pin::pin!(closed(closing));
    loop {
        tokio::select! {
            () = &mut closed => return,
            _ = ticks.tick() => { store.sweep().await; }
        }
    }
}

/// 전체 라우터.
pub fn router(state: AppState, limits: Limits) -> Router {
    let max_item = limits.max_file.max(limits.max_text);
    let max_body = usize::try_from(max_item.saturating_add(BODY_OVERHEAD)).unwrap_or(usize::MAX);
    Router::new()
        .route("/", get(ui::index))
        .route(
            "/api/v1/items",
            get(routes::list)
                .post(upload::upload)
                .layer(DefaultBodyLimit::max(max_body)),
        )
        .route(
            "/api/v1/items/{id}",
            get(routes::show).delete(routes::remove),
        )
        .route("/api/v1/items/{id}/content", get(routes::content))
        .route("/api/v1/events", get(events::events))
        .fallback(async || ApiError::not_found("경로가 없습니다"))
        .method_not_allowed_fallback(async || ApiError::method_not_allowed())
        .layer(middleware::from_fn(log_request))
        .layer(middleware::from_fn_with_state(state.clone(), guard::guard))
        .with_state(state)
}

/// 로그에 남길 항목 정보. 핸들러가 응답 확장에 넣는다.
#[derive(Debug, Clone)]
struct LogItem {
    id: String,
    kind: Kind,
    size: u64,
}

impl From<&Item> for LogItem {
    fn from(item: &Item) -> Self {
        Self {
            id: item.id.clone(),
            kind: item.kind,
            size: item.size,
        }
    }
}

/// 요청마다 한 줄을 남긴다. 경로·내용·파일명은 남기지 않는다.
async fn log_request(request: Request, next: Next) -> Response {
    let method = request.method().clone();
    let response = next.run(request).await;
    let status = response.status().as_u16();
    // 표준 출력이 닫혀도 요청 처리는 계속한다
    let _ = match response.extensions().get::<LogItem>() {
        Some(LogItem { id, kind, size }) => {
            let kind = match kind {
                Kind::Text => "text",
                Kind::Image => "image",
                Kind::File => "file",
            };
            writeln!(io::stdout(), "{method} {status} {id} {kind} {size}")
        }
        None => writeln!(io::stdout(), "{method} {status} - - -"),
    };
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::store::UploadKind;
    use axum::body::Bytes;
    use futures_util::stream;
    use tokio::{io::AsyncWriteExt, net::TcpStream, time::sleep};

    fn config(dir: &tempfile::TempDir) -> ServerConfig {
        ServerConfig {
            binds: vec![SocketAddr::from(([127, 0, 0, 1], 0))],
            allow_hosts: Vec::new(),
            data_dir: dir.path().join("data"),
            ttl: Duration::from_millis(50),
            limits: Limits {
                max_file: 100,
                max_text: 100,
                max_total: 100,
            },
            idle: Duration::from_secs(60),
        }
    }

    #[tokio::test]
    async fn 끝나지_않는_요청은_제한_시간까지만_기다린다() {
        let dir = tempfile::tempdir().unwrap();
        let server = Server::bind(config(&dir)).await.unwrap();
        let addr = server.addrs()[0];
        let mut stuck = TcpStream::connect(addr).await.unwrap();
        let head = format!(
            "POST /api/v1/items HTTP/1.1\r\nHost: {addr}\r\nContent-Length: 9\r\n\
             Content-Type: multipart/form-data; boundary=b\r\n\r\n"
        );
        stuck.write_all(head.as_bytes()).await.unwrap();

        let shutdown = sleep(Duration::from_millis(100));
        let run = server.run_with(shutdown, Duration::from_millis(300));
        let started = std::time::Instant::now();
        let result = timeout(Duration::from_secs(5), run).await.unwrap();
        assert!(result.is_ok());
        assert!(started.elapsed() >= Duration::from_millis(400));
    }

    #[tokio::test]
    async fn 만료_항목을_지우고_종료_신호에_끝난다() {
        let dir = tempfile::tempdir().unwrap();
        let Server { state, closing, .. } = Server::bind(config(&dir)).await.unwrap();
        let body = stream::iter([Ok(Bytes::from_static(b"a"))]);
        let idle = Duration::from_secs(1);
        let received = state.store.receive(UploadKind::Text, None, body, idle);
        received.await.unwrap();

        let every = Duration::from_millis(20);
        let task = tokio::spawn(sweep(state.store.clone(), every, state.closing.clone()));
        for _ in 0..100 {
            if state.store.used_bytes() == 0 {
                break;
            }
            sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(state.store.used_bytes(), 0);

        closing.send_replace(true);
        timeout(Duration::from_secs(1), task)
            .await
            .unwrap()
            .unwrap();
    }
}

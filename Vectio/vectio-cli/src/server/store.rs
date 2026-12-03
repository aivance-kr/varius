//! 항목 저장소: 색인, 만료, 용량 예약, 디스크 확정과 복구.
//!
//! ```text
//! <data>/items/<id>/{meta.json, data}   확정된 항목
//! <data>/tmp/<임시 ID>/                 업로드 중, 삭제 중
//! <data>/.lock                          중복 실행 방지
//! ```

use std::{
    collections::BTreeMap,
    ffi::OsStr,
    fmt,
    fs::{File, TryLockError},
    io::{self, Write},
    ops::Bound,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use axum::body::Bytes;
use futures_util::Stream;
use tokio::{sync::broadcast, task::spawn_blocking};
use uuid::Uuid;

use super::receive::{self, Received, Rules};
use vectio_core::{
    model::{Item, ItemList, Kind},
    names::default_name,
    sniff::sniff,
};

const EVENT_CAPACITY: usize = 256;
const PREVIEW_CHARS: usize = 200;
const TEXT_MIME: &str = "text/plain; charset=utf-8";
const FILE_MIME: &str = "application/octet-stream";
const DATA_FILE: &str = "data";
const META_FILE: &str = "meta.json";

/// 바이트 단위 상한.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub max_file: u64,
    pub max_text: u64,
    pub max_total: u64,
}

/// 현재 시각. 테스트에서 만료를 제어할 수 있게 분리한다.
pub trait Clock: Send + Sync + 'static {
    /// 유닉스 밀리초.
    fn now_ms(&self) -> u64;
}

/// 시스템 시계.
#[derive(Debug, Clone, Copy)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_ms(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, to_ms)
    }
}

/// 클라이언트가 지정하는 업로드 종류. 이미지는 서버가 내용으로 판별한다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UploadKind {
    Text,
    File,
}

/// 목록 변경 알림.
#[derive(Debug, Clone)]
pub enum Event {
    Added(Item),
    Removed(String),
}

/// 저장소 오류.
#[derive(Debug)]
pub enum StoreError {
    /// 다른 프로세스가 같은 디렉터리를 쓰고 있다.
    Locked,
    /// 항목 하나의 상한을 넘었다.
    TooLarge,
    /// 전체 상한을 넘었거나 디스크가 부족하다.
    Full,
    /// 텍스트가 UTF-8이 아니다.
    InvalidText,
    /// 유휴 제한 시간 동안 데이터가 오지 않았다.
    Idle,
    /// 본문 스트림이 낸 오류.
    Body(io::Error),
    NotFound,
    Io(io::Error),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Locked => f.write_str("다른 프로세스가 저장 디렉터리를 사용 중입니다"),
            Self::TooLarge => f.write_str("항목이 최대 크기를 넘었습니다"),
            Self::Full => f.write_str("저장 공간이 부족합니다"),
            Self::InvalidText => f.write_str("텍스트가 UTF-8이 아닙니다"),
            Self::Idle => f.write_str("업로드가 제한 시간 동안 진행되지 않았습니다"),
            Self::Body(e) => write!(f, "본문을 읽지 못했습니다: {e}"),
            Self::NotFound => f.write_str("항목이 없습니다"),
            Self::Io(e) => write!(f, "저장소 입출력 오류: {e}"),
        }
    }
}

impl std::error::Error for StoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Body(e) | Self::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for StoreError {
    /// 수신 스트림이 감싼 `StoreError`는 그대로 꺼내고 디스크 부족은 `Full`로 바꾼다.
    fn from(e: io::Error) -> Self {
        match e.downcast::<StoreError>() {
            Ok(inner) => inner,
            Err(e) => match e.kind() {
                io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => Self::Full,
                _ => Self::Io(e),
            },
        }
    }
}

/// 목록 조건. 빈 `kinds`와 `None`은 제한하지 않는다는 뜻이며 `limit`은 그대로 적용한다.
#[derive(Debug, Clone, Default)]
pub struct ListQuery {
    pub kinds: Vec<Kind>,
    /// 정확히 일치하는 이름.
    pub name: Option<String>,
    pub limit: usize,
    /// 이 ID보다 오래된 항목만 찾는다.
    pub before: Option<String>,
}

impl ListQuery {
    fn matches(&self, item: &Item) -> bool {
        (self.kinds.is_empty() || self.kinds.contains(&item.kind))
            && (self.name.is_none() || self.name == item.name)
    }
}

/// 파일 저장소. 복제해도 같은 저장소를 가리킨다.
#[derive(Clone)]
pub struct Store {
    inner: Arc<Inner>,
}

struct Inner {
    items_dir: PathBuf,
    tmp_dir: PathBuf,
    limits: Limits,
    ttl: Duration,
    clock: Arc<dyn Clock>,
    state: Mutex<State>,
    events: broadcast::Sender<Event>,
    /// 저장소가 살아 있는 동안 잠금을 유지한다.
    _lock: File,
}

struct State {
    index: BTreeMap<String, Item>,
    /// 저장된 항목과 진행 중인 업로드 예약의 합.
    used: u64,
}

impl Store {
    /// 디렉터리를 잠그고 `tmp/`를 비운 뒤 저장된 항목을 읽는다.
    pub async fn open(
        dir: &Path,
        limits: Limits,
        ttl: Duration,
        clock: Arc<dyn Clock>,
    ) -> Result<Store, StoreError> {
        let dir = dir.to_path_buf();
        let inner = blocking(move || Inner::open(&dir, limits, ttl, clock)).await?;
        Ok(Store {
            inner: Arc::new(inner),
        })
    }

    /// 본문을 받아 새 항목으로 저장한다. `name`은 정리된 이름이어야 하며 텍스트에서는 무시한다.
    ///
    /// 반환된 퓨처를 버리면 수신을 중단하고 예약과 임시 파일을 되돌린다. 확정이 시작된 뒤에는 끝까지 수행한다.
    pub async fn receive<S>(
        &self,
        kind: UploadKind,
        name: Option<String>,
        body: S,
        idle: Duration,
    ) -> Result<Item, StoreError>
    where
        S: Stream<Item = io::Result<Bytes>> + Unpin + Send,
    {
        let reservation = Reservation::new(self.inner.clone());
        // 예약 값을 블로킹 작업으로 넘겨, 취소되더라도 디렉터리를 다 만든 뒤에 지우게 한다
        let (mut reservation, file) = blocking(move || {
            let file = reservation.create()?;
            Ok((reservation, file))
        })
        .await?;

        let limits = self.inner.limits;
        let rules = Rules {
            max: match kind {
                UploadKind::Text => limits.max_text,
                UploadKind::File => limits.max_file,
            },
            idle,
            text: kind == UploadKind::Text,
        };
        let file = tokio::fs::File::from_std(file);
        let Received { file, head, size } =
            receive::receive(body, file, &mut reservation, rules).await?;
        let file = file.into_std().await;

        // 시작된 블로킹 작업은 요청이 끊겨도 끝까지 수행된다
        blocking(move || reservation.commit(file, kind, name, &head, size)).await
    }

    /// 만료되지 않은 항목을 찾는다.
    pub fn get(&self, id: &str) -> Option<Item> {
        let now = self.inner.clock.now_ms();
        let state = self.inner.state();
        state.index.get(id).filter(|i| !is_expired(i, now)).cloned()
    }

    /// 만료되지 않은 항목을 최신순으로 나열한다.
    pub fn list(&self, q: &ListQuery) -> ItemList {
        let now = self.inner.clock.now_ms();
        let end = match &q.before {
            Some(before) => Bound::Excluded(before.as_str()),
            None => Bound::Unbounded,
        };
        let state = self.inner.state();
        let mut found = state
            .index
            .range::<str, _>((Bound::Unbounded, end))
            .rev()
            .map(|(_, item)| item)
            .filter(|item| !is_expired(item, now) && q.matches(item));
        let items: Vec<Item> = found.by_ref().take(q.limit).cloned().collect();
        let next_before = match found.next() {
            Some(_) => items.last().map(|item| item.id.clone()),
            None => None,
        };
        ItemList { items, next_before }
    }

    /// 내용을 읽을 파일을 연다. 열린 뒤 삭제되어도 끝까지 읽을 수 있다.
    pub async fn open_data(&self, id: &str) -> Result<(Item, tokio::fs::File), StoreError> {
        let item = self.get(id).ok_or(StoreError::NotFound)?;
        let path = self.inner.items_dir.join(&item.id).join(DATA_FILE);
        match tokio::fs::File::open(path).await {
            Ok(file) => Ok((item, file)),
            // 조회와 열기 사이에 삭제된 경우
            Err(e) if e.kind() == io::ErrorKind::NotFound => Err(StoreError::NotFound),
            Err(e) => Err(e.into()),
        }
    }

    /// 항목을 삭제한다. 시작된 삭제는 요청이 끊겨도 끝까지 수행한다.
    pub async fn remove(&self, id: &str) -> Result<(), StoreError> {
        let inner = self.inner.clone();
        let id = id.to_string();
        blocking(move || inner.remove(&id)).await
    }

    /// 만료된 항목을 지우고 지운 수를 반환한다.
    pub async fn sweep(&self) -> usize {
        let now = self.inner.clock.now_ms();
        let expired: Vec<String> = {
            let state = self.inner.state();
            let expired = state.index.values().filter(|item| is_expired(item, now));
            expired.map(|item| item.id.clone()).collect()
        };
        let mut removed = 0;
        for id in expired {
            match self.remove(&id).await {
                Ok(()) => removed += 1,
                // 그사이 다른 요청이 지운 경우
                Err(StoreError::NotFound) => {}
                Err(e) => warn(format_args!("만료 항목을 지우지 못함: {id} ({e})")),
            }
        }
        removed
    }

    /// 목록 변경 알림을 구독한다.
    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.inner.events.subscribe()
    }

    /// 저장된 항목과 진행 중인 예약의 합.
    pub fn used_bytes(&self) -> u64 {
        self.inner.state().used
    }
}

impl Inner {
    fn open(
        dir: &Path,
        limits: Limits,
        ttl: Duration,
        clock: Arc<dyn Clock>,
    ) -> Result<Self, StoreError> {
        disk::create_dir_all(dir)?;
        let lock = disk::open_lock(&dir.join(".lock"))?;
        match lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Err(StoreError::Locked),
            Err(TryLockError::Error(e)) => return Err(e.into()),
        }

        let items_dir = dir.join("items");
        let tmp_dir = dir.join("tmp");
        for sub in [&items_dir, &tmp_dir] {
            disk::create_dir_all(sub)?;
            // 링크를 따라가 저장소 밖의 파일을 지우거나 권한을 바꾸지 않는다
            if !std::fs::symlink_metadata(sub)?.is_dir() {
                return Err(io::Error::from(io::ErrorKind::NotADirectory).into());
            }
            disk::restrict_dir(sub)?;
        }
        clear_dir(&tmp_dir)?;
        let index = load_items(&items_dir)?;
        let used = index
            .values()
            .fold(0, |sum: u64, item| sum.saturating_add(item.size));
        Ok(Self {
            items_dir,
            tmp_dir,
            limits,
            ttl,
            clock,
            state: Mutex::new(State { index, used }),
            events: broadcast::Sender::new(EVENT_CAPACITY),
            _lock: lock,
        })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        // 잠근 채 패닉할 코드가 없으므로 오염된 잠금도 그대로 쓴다
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// 구독자가 없으면 실패하지만 알릴 곳이 없을 뿐이므로 무시한다.
    fn notify(&self, event: Event) {
        let _ = self.events.send(event);
    }

    /// 색인에서 빼고 `tmp/`로 옮긴 뒤 지운다.
    fn remove(&self, id: &str) -> Result<(), StoreError> {
        let Some(item) = self.state().index.remove(id) else {
            return Err(StoreError::NotFound);
        };
        let from = self.items_dir.join(&item.id);
        let to = self.tmp_dir.join(&item.id);
        if let Err(e) = std::fs::rename(&from, &to)
            && std::fs::exists(&from).unwrap_or(true)
        {
            // 디스크에 남은 항목은 색인에도 남긴다
            self.state().index.insert(item.id.clone(), item);
            return Err(e.into());
        }
        self.notify(Event::Removed(item.id.clone()));
        match remove_path(&to) {
            Ok(()) => self.release(item.size),
            // 실제로 차지하는 공간이므로 용량에서 빼지 않는다. 다음 기동 때 정리된다
            Err(e) => warn(format_args!("삭제한 항목의 파일이 남음: {} ({e})", item.id)),
        }
        Ok(())
    }

    fn release(&self, bytes: u64) {
        let mut state = self.state();
        state.used = state.used.saturating_sub(bytes);
    }
}

/// 업로드 하나의 용량 예약과 임시 디렉터리. 확정하지 않고 버리면 둘 다 되돌린다.
pub(super) struct Reservation {
    inner: Arc<Inner>,
    dir: PathBuf,
    bytes: u64,
    committed: bool,
}

impl Reservation {
    fn new(inner: Arc<Inner>) -> Self {
        let dir = inner.tmp_dir.join(Uuid::new_v4().to_string());
        Self {
            inner,
            dir,
            bytes: 0,
            committed: false,
        }
    }

    /// 임시 디렉터리와 내용 파일을 만든다(블로킹).
    fn create(&self) -> Result<File, StoreError> {
        disk::create_dir(&self.dir)?;
        Ok(disk::create_file(&self.dir.join(DATA_FILE))?)
    }

    /// 예약을 늘린다. 전체 상한을 넘으면 늘리지 않고 `Full`을 반환한다.
    pub(super) fn grow(&mut self, bytes: u64) -> Result<(), StoreError> {
        let mut state = self.inner.state();
        let used = state.used.saturating_add(bytes);
        if used > self.inner.limits.max_total {
            return Err(StoreError::Full);
        }
        state.used = used;
        self.bytes += bytes;
        Ok(())
    }

    /// 받은 내용을 항목으로 확정한다(블로킹).
    fn commit(
        mut self,
        data: File,
        kind: UploadKind,
        name: Option<String>,
        head: &[u8],
        size: u64,
    ) -> Result<Item, StoreError> {
        let item = self.describe(kind, name, head, size);
        data.sync_all()?;
        // Windows는 열린 파일이 든 디렉터리를 옮기지 못하므로 먼저 닫는다
        drop(data);
        let mut meta = disk::create_file(&self.dir.join(META_FILE))?;
        meta.write_all(&serde_json::to_vec(&item).map_err(io::Error::from)?)?;
        meta.sync_all()?;
        drop(meta);
        disk::sync_dir(&self.dir)?;

        let target = self.inner.items_dir.join(&item.id);
        std::fs::rename(&self.dir, &target)?;
        if let Err(e) = disk::sync_dir(&self.inner.items_dir) {
            // 색인에 없는 항목이 디스크에 남지 않도록 임시 디렉터리로 되돌려 지운다
            if let Err(undo) = std::fs::rename(&target, &self.dir) {
                warn(format_args!(
                    "확정하지 못한 항목이 남음: {} ({undo})",
                    item.id
                ));
            }
            return Err(e.into());
        }

        self.committed = true;
        // 같은 항목의 추가 알림이 삭제 알림보다 늦지 않도록 잠근 채 알린다
        let mut state = self.inner.state();
        state.index.insert(item.id.clone(), item.clone());
        self.inner.notify(Event::Added(item.clone()));
        drop(state);
        Ok(item)
    }

    fn describe(&self, kind: UploadKind, name: Option<String>, head: &[u8], size: u64) -> Item {
        let id = Uuid::now_v7().to_string();
        let created_at = self.inner.clock.now_ms();
        let (kind, name, mime, preview) = match kind {
            UploadKind::Text => (Kind::Text, None, TEXT_MIME, Some(preview(head))),
            UploadKind::File => {
                let image = sniff(head);
                let name = name.unwrap_or_else(|| default_name(&id, image));
                let (kind, mime) = match image {
                    Some(image) => (Kind::Image, image.mime()),
                    None => (Kind::File, FILE_MIME),
                };
                (kind, Some(name), mime, None)
            }
        };
        Item {
            id,
            kind,
            name,
            size,
            mime: mime.to_string(),
            preview,
            created_at,
            expires_at: created_at.saturating_add(to_ms(self.inner.ttl)),
        }
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        if self.committed {
            return;
        }
        self.inner.release(self.bytes);
        let dir = std::mem::take(&mut self.dir);
        let clean = move || {
            if let Err(e) = remove_path(&dir) {
                let name = dir.file_name().unwrap_or_default();
                warn(format_args!("임시 파일을 지우지 못함: {name:?} ({e})"));
            }
        };
        match tokio::runtime::Handle::try_current() {
            Ok(runtime) => drop(runtime.spawn_blocking(clean)),
            // 런타임 밖에서는 막을 비동기 태스크가 없다
            Err(_) => clean(),
        }
    }
}

/// 블로킹 작업을 실행한다. 반환된 퓨처를 버려도 시작된 작업은 끝까지 수행된다.
async fn blocking<T, F>(work: F) -> Result<T, StoreError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, StoreError> + Send + 'static,
{
    match spawn_blocking(work).await {
        Ok(result) => result,
        Err(e) => Err(StoreError::Io(io::Error::other(e))),
    }
}

fn is_expired(item: &Item, now: u64) -> bool {
    item.expires_at <= now
}

fn to_ms(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

/// 앞부분에서 미리보기를 만든다. 끝에서 잘린 문자는 버린다.
fn preview(head: &[u8]) -> String {
    let valid = match std::str::from_utf8(head) {
        Ok(text) => text,
        Err(e) => head
            .get(..e.valid_up_to())
            .and_then(|valid| std::str::from_utf8(valid).ok())
            .unwrap_or_default(),
    };
    valid.chars().take(PREVIEW_CHARS).collect()
}

/// 저장된 항목을 읽는다. 손상된 항목은 이름만 알리고 건너뛰며 지우지 않는다.
fn load_items(dir: &Path) -> io::Result<BTreeMap<String, Item>> {
    let mut index = BTreeMap::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        match load_item(&entry.path(), &entry.file_name()) {
            Some(item) => {
                index.insert(item.id.clone(), item);
            }
            None => warn(format_args!(
                "손상된 항목을 건너뜀: {:?}",
                entry.file_name()
            )),
        }
    }
    Ok(index)
}

fn load_item(dir: &Path, dir_name: &OsStr) -> Option<Item> {
    let meta = std::fs::read(dir.join(META_FILE)).ok()?;
    let item: Item = serde_json::from_slice(&meta).ok()?;
    let data = std::fs::symlink_metadata(dir.join(DATA_FILE)).ok()?;
    (dir_name == item.id.as_str() && data.is_file() && data.len() == item.size).then_some(item)
}

/// 디렉터리 안을 비운다. 지우지 못한 것이 있어도 기동을 막지 않는다.
fn clear_dir(dir: &Path) -> io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        if let Err(e) = remove_path(&entry.path()) {
            let name = entry.file_name();
            warn(format_args!("임시 파일을 지우지 못함: {name:?} ({e})"));
        }
    }
    Ok(())
}

/// 파일이나 디렉터리를 지운다. 이미 없으면 성공이다.
fn remove_path(path: &Path) -> io::Result<()> {
    let result = match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => std::fs::remove_dir_all(path),
        Ok(_) => std::fs::remove_file(path),
        Err(e) => Err(e),
    };
    match result {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

/// 경고를 표준 출력에 남긴다. 내용과 파일명은 넘기지 않는다.
pub(super) fn warn(message: fmt::Arguments<'_>) {
    let _ = writeln!(io::stdout(), "경고: {message}");
}

/// 소유자만 접근할 수 있는 파일·디렉터리 생성과 동기화.
mod disk {
    use std::{
        fs::{DirBuilder, File, OpenOptions},
        io,
        path::Path,
    };

    pub fn create_dir(path: &Path) -> io::Result<()> {
        dir_builder().create(path)
    }

    pub fn create_dir_all(path: &Path) -> io::Result<()> {
        dir_builder().recursive(true).create(path)
    }

    pub fn create_file(path: &Path) -> io::Result<File> {
        file_options().create_new(true).open(path)
    }

    pub fn open_lock(path: &Path) -> io::Result<File> {
        file_options().create(true).truncate(false).open(path)
    }

    fn dir_builder() -> DirBuilder {
        #[cfg_attr(not(unix), expect(unused_mut))]
        let mut builder = DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder
    }

    fn file_options() -> OpenOptions {
        let mut options = OpenOptions::new();
        options.write(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        options
    }

    /// 이미 있던 디렉터리의 권한도 소유자 전용으로 맞춘다.
    #[cfg(unix)]
    pub fn restrict_dir(path: &Path) -> io::Result<()> {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))
    }

    #[cfg(not(unix))]
    pub fn restrict_dir(_path: &Path) -> io::Result<()> {
        Ok(())
    }

    /// 디렉터리 항목의 변경을 디스크에 반영한다.
    #[cfg(unix)]
    pub fn sync_dir(path: &Path) -> io::Result<()> {
        File::open(path)?.sync_all()
    }

    /// Windows는 디렉터리를 파일로 열어 동기화할 수 없다.
    #[cfg(not(unix))]
    pub fn sync_dir(_path: &Path) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };

    use futures_util::{StreamExt, stream};
    use tempfile::TempDir;
    use tokio::{io::AsyncReadExt, sync::oneshot};

    use super::*;

    const LIMITS: Limits = Limits {
        max_file: 100,
        max_text: 50,
        max_total: 150,
    };
    const TTL: Duration = Duration::from_secs(10);
    const IDLE: Duration = Duration::from_secs(5);
    const START: u64 = 1_000_000;

    struct TestClock(AtomicU64);

    impl Clock for TestClock {
        fn now_ms(&self) -> u64 {
            self.0.load(Ordering::SeqCst)
        }
    }

    /// 임시 디렉터리에 연 저장소와 가짜 시계.
    struct Fixture {
        store: Store,
        clock: Arc<TestClock>,
        dir: TempDir,
    }

    impl Fixture {
        async fn new() -> Self {
            Self::with(LIMITS).await
        }

        async fn with(limits: Limits) -> Self {
            let dir = tempfile::tempdir().unwrap();
            let clock = Arc::new(TestClock(AtomicU64::new(START)));
            let store = Store::open(&dir.path().join("data"), limits, TTL, clock.clone())
                .await
                .unwrap();
            Self { store, clock, dir }
        }

        /// 저장소를 닫고 같은 디렉터리를 다시 연다.
        async fn reopen(self) -> Self {
            let Self { store, clock, dir } = self;
            drop(store);
            let store = Store::open(&dir.path().join("data"), LIMITS, TTL, clock.clone())
                .await
                .unwrap();
            Self { store, clock, dir }
        }

        fn path(&self, sub: &str) -> PathBuf {
            self.dir.path().join("data").join(sub)
        }

        fn item_dir(&self, id: &str) -> PathBuf {
            self.path("items").join(id)
        }

        fn entries(&self, sub: &str) -> usize {
            fs::read_dir(self.path(sub)).unwrap().count()
        }

        async fn text(&self, body: &[u8]) -> Result<Item, StoreError> {
            self.store
                .receive(UploadKind::Text, None, chunks(body, 1), IDLE)
                .await
        }

        async fn file(&self, name: Option<&str>, body: &[u8]) -> Result<Item, StoreError> {
            self.store
                .receive(
                    UploadKind::File,
                    name.map(str::to_string),
                    chunks(body, body.len().max(1)),
                    IDLE,
                )
                .await
        }

        async fn read(&self, id: &str) -> Vec<u8> {
            let (_, mut file) = self.store.open_data(id).await.unwrap();
            let mut buf = Vec::new();
            file.read_to_end(&mut buf).await.unwrap();
            buf
        }

        /// 취소·실패 뒤의 비동기 회수를 최대 1초 기다린다.
        async fn assert_reclaimed(&self) {
            for _ in 0..100 {
                if self.store.used_bytes() == 0 && self.entries("tmp") == 0 {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            panic!(
                "회수되지 않음: used={}, tmp={}",
                self.store.used_bytes(),
                self.entries("tmp")
            );
        }

        fn ids(&self) -> Vec<String> {
            ids(&self.store.list(&all()))
        }
    }

    fn chunks(body: &[u8], size: usize) -> impl Stream<Item = io::Result<Bytes>> + Unpin + Send {
        let parts: Vec<_> = body
            .chunks(size)
            .map(|c| Ok(Bytes::copy_from_slice(c)))
            .collect();
        stream::iter(parts)
    }

    /// 앞부분만 보내고 멈추는 스트림.
    fn stalled(head: &[u8]) -> impl Stream<Item = io::Result<Bytes>> + Unpin + Send + use<> {
        stream::iter([Ok(Bytes::copy_from_slice(head))]).chain(stream::pending())
    }

    fn all() -> ListQuery {
        ListQuery {
            limit: 100,
            ..ListQuery::default()
        }
    }

    fn ids(list: &ItemList) -> Vec<String> {
        list.items.iter().map(|i| i.id.clone()).collect()
    }

    #[tokio::test]
    async fn 텍스트_저장() {
        let f = Fixture::new().await;
        let item = f.text("한글🙂".as_bytes()).await.unwrap();
        assert_eq!(item.kind, Kind::Text);
        assert_eq!(item.mime, "text/plain; charset=utf-8");
        assert_eq!(item.preview.as_deref(), Some("한글🙂"));
        assert_eq!(item.name, None);
        assert_eq!(item.size, 10);
        assert_eq!((item.created_at, item.expires_at), (START, START + 10_000));
        assert_eq!(f.store.get(&item.id), Some(item.clone()));
        assert_eq!(f.read(&item.id).await, "한글🙂".as_bytes());
    }

    #[tokio::test]
    async fn 텍스트의_이름은_버린다() {
        let f = Fixture::new().await;
        let item = f
            .store
            .receive(
                UploadKind::Text,
                Some("a.txt".into()),
                chunks(b"a", 1),
                IDLE,
            )
            .await
            .unwrap();
        assert_eq!(item.name, None);
    }

    #[tokio::test]
    async fn 이미지_내용의_텍스트는_텍스트다() {
        let f = Fixture::new().await;
        let item = f.text(b"GIF89a text").await.unwrap();
        assert_eq!(item.kind, Kind::Text);
    }

    #[tokio::test]
    async fn 미리보기는_200자() {
        let limits = Limits {
            max_file: 2000,
            max_text: 2000,
            max_total: 10_000,
        };
        let f = Fixture::with(limits).await;
        for unit in ["가", "🙂", "a", "a🙂"] {
            let text = unit.repeat(250);
            let item = f.text(text.as_bytes()).await.unwrap();
            let expected: String = text.chars().take(200).collect();
            assert_eq!(item.preview, Some(expected), "{unit}");
        }
    }

    #[tokio::test]
    async fn 잘못된_utf8() {
        let f = Fixture::new().await;
        for bad in [&[0xff][..], &[b'a', 0xed, 0x95]] {
            assert!(matches!(f.text(bad).await, Err(StoreError::InvalidText)));
            assert_eq!(f.store.used_bytes(), 0);
        }
        f.assert_reclaimed().await;
    }

    #[tokio::test]
    async fn 파일을_이미지로_분류() {
        let f = Fixture::new().await;
        // 시그니처가 청크 경계에서 잘려도 판별해야 한다
        let png = chunks(b"\x89PNG\r\n\x1a\n-body", 3);
        let item = f
            .store
            .receive(UploadKind::File, None, png, IDLE)
            .await
            .unwrap();
        assert_eq!(item.kind, Kind::Image);
        assert_eq!(item.mime, "image/png");
        let suffix = &item.id[item.id.len() - 8..];
        assert_eq!(item.name, Some(format!("image-{suffix}.png")));
        assert_eq!(item.preview, None);
    }

    #[tokio::test]
    async fn 일반_파일() {
        let f = Fixture::new().await;
        let item = f.file(Some("a.html"), b"<script>").await.unwrap();
        assert_eq!(item.kind, Kind::File);
        assert_eq!(item.mime, "application/octet-stream");
        assert_eq!(item.name.as_deref(), Some("a.html"));
        assert_eq!(item.preview, None);
    }

    #[tokio::test]
    async fn 상한_경계() {
        let f = Fixture::new().await;
        assert!(matches!(
            f.file(None, &[0; 101]).await,
            Err(StoreError::TooLarge)
        ));
        f.assert_reclaimed().await;
        assert!(matches!(
            f.text(&[b'a'; 51]).await,
            Err(StoreError::TooLarge)
        ));
        f.assert_reclaimed().await;
        assert_eq!(f.text(&[b'a'; 50]).await.unwrap().size, 50);
        assert_eq!(f.file(None, &[0; 100]).await.unwrap().size, 100);
        assert_eq!(f.store.used_bytes(), 150);
        // 전체 상한에 닿으면 거부하고 기존 항목은 지우지 않는다
        assert!(matches!(f.file(None, &[0]).await, Err(StoreError::Full)));
        assert_eq!(f.ids().len(), 2);
    }

    #[tokio::test]
    async fn 빈_파일() {
        let f = Fixture::new().await;
        let item = f.file(Some("empty"), b"").await.unwrap();
        assert_eq!((item.size, item.kind), (0, Kind::File));
        assert!(f.read(&item.id).await.is_empty());
        let f = f.reopen().await;
        assert_eq!(f.store.get(&item.id), Some(item));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn 동시_전체_상한() {
        let f = Fixture::new().await;
        let tasks: Vec<_> = (0..4)
            .map(|_| {
                let store = f.store.clone();
                tokio::spawn(async move {
                    store
                        .receive(UploadKind::File, None, chunks(&[1; 60], 60), IDLE)
                        .await
                })
            })
            .collect();
        let mut ok = 0;
        for task in tasks {
            match task.await.unwrap() {
                Ok(_) => ok += 1,
                Err(StoreError::Full) => {}
                Err(e) => panic!("{e:?}"),
            }
        }
        assert_eq!(ok, 2);
        assert_eq!(f.store.used_bytes(), 120);
    }

    #[tokio::test]
    async fn 취소하면_회수() {
        let f = Fixture::new().await;
        let store = f.store.clone();
        let task = tokio::spawn(async move {
            store
                .receive(UploadKind::File, None, stalled(&[1; 60]), IDLE)
                .await
        });
        while f.store.used_bytes() == 0 {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        assert_eq!(f.entries("tmp"), 1);
        task.abort();
        f.assert_reclaimed().await;
        assert!(f.ids().is_empty());
    }

    /// 디렉터리를 만드는 블로킹 작업이 취소보다 늦게 끝나도 남지 않아야 한다.
    #[tokio::test]
    async fn 시작_직후_취소하면_회수() {
        let f = Fixture::new().await;
        for _ in 0..50 {
            let store = f.store.clone();
            let task = tokio::spawn(async move {
                store
                    .receive(UploadKind::File, None, stalled(&[1]), IDLE)
                    .await
            });
            tokio::task::yield_now().await;
            task.abort();
            let _ = task.await;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
        f.assert_reclaimed().await;
    }

    #[tokio::test]
    async fn 유휴_중단() {
        let f = Fixture::new().await;
        let result = f
            .store
            .receive(
                UploadKind::File,
                None,
                stalled(&[1]),
                Duration::from_millis(50),
            )
            .await;
        assert!(matches!(result, Err(StoreError::Idle)));
        f.assert_reclaimed().await;
    }

    #[tokio::test]
    async fn 본문_오류() {
        let f = Fixture::new().await;
        // 본문 오류의 종류가 디스크 부족이어도 서버 저장소 부족으로 보지 않는다
        for kind in [io::ErrorKind::ConnectionReset, io::ErrorKind::StorageFull] {
            let body = stream::iter([Ok(Bytes::from_static(b"a")), Err(io::Error::from(kind))]);
            let result = f.store.receive(UploadKind::File, None, body, IDLE).await;
            assert!(matches!(result, Err(StoreError::Body(e)) if e.kind() == kind));
        }
        f.assert_reclaimed().await;
        assert!(f.ids().is_empty());
    }

    #[test]
    fn 디스크_부족은_전체_초과다() {
        for kind in [io::ErrorKind::StorageFull, io::ErrorKind::QuotaExceeded] {
            assert!(matches!(
                StoreError::from(io::Error::from(kind)),
                StoreError::Full
            ));
        }
        let other = io::Error::from(io::ErrorKind::PermissionDenied);
        assert!(matches!(StoreError::from(other), StoreError::Io(_)));
    }

    #[tokio::test]
    async fn 완료_순서가_최신() {
        let f = Fixture::new().await;
        let (tx, rx) = oneshot::channel::<()>();
        let store = f.store.clone();
        let a = tokio::spawn(async move {
            let body = stream::once(Box::pin(async move {
                rx.await.unwrap();
                Ok(Bytes::from_static(b"a"))
            }));
            store
                .receive(UploadKind::File, Some("a".into()), body, IDLE)
                .await
        });
        tokio::task::yield_now().await;
        let b = f.file(Some("b"), b"b").await.unwrap();
        tx.send(()).unwrap();
        let a = a.await.unwrap().unwrap();
        assert_eq!(f.ids(), [a.id, b.id]);
    }

    #[tokio::test]
    async fn 추가와_삭제_이벤트() {
        let f = Fixture::new().await;
        let mut events = f.store.subscribe();
        let item = f.text(b"a").await.unwrap();
        assert!(matches!(events.try_recv(), Ok(Event::Added(i)) if i == item));
        f.store.remove(&item.id).await.unwrap();
        assert!(matches!(events.try_recv(), Ok(Event::Removed(id)) if id == item.id));
        assert!(events.try_recv().is_err());
    }

    #[tokio::test]
    async fn 재시작_복구() {
        let f = Fixture::new().await;
        let text = f.text("한글".as_bytes()).await.unwrap();
        let file = f.file(Some("a.bin"), &[7; 60]).await.unwrap();
        fs::create_dir(f.path("tmp/leftover")).unwrap();
        fs::write(f.path("tmp/leftover/data"), b"x").unwrap();
        fs::write(f.path("tmp/stray"), b"x").unwrap();

        let f = f.reopen().await;
        assert_eq!(f.store.get(&text.id), Some(text.clone()));
        assert_eq!(f.store.get(&file.id), Some(file.clone()));
        assert_eq!(f.read(&file.id).await, [7; 60]);
        assert_eq!(f.entries("tmp"), 0);
        assert_eq!(f.store.used_bytes(), 66);
        // 다시 연 뒤에도 새 항목이 최신이다
        let newer = f.text(b"n").await.unwrap();
        assert_eq!(f.ids(), [newer.id, file.id, text.id]);
    }

    #[tokio::test]
    async fn 손상_항목() {
        let f = Fixture::new().await;
        let good = f.file(None, b"good").await.unwrap();
        let mut bad = Vec::new();
        for _ in 0..4 {
            bad.push(f.file(None, b"bad").await.unwrap().id);
        }
        fs::write(f.item_dir(&bad[0]).join("meta.json"), b"{").unwrap();
        fs::write(f.item_dir(&bad[1]).join("data"), b"truncated?").unwrap();
        fs::remove_file(f.item_dir(&bad[2]).join("data")).unwrap();
        fs::copy(
            f.item_dir(&good.id).join("meta.json"),
            f.item_dir(&bad[3]).join("meta.json"),
        )
        .unwrap();

        let f = f.reopen().await;
        assert_eq!(f.ids(), [good.id]);
        assert_eq!(f.store.used_bytes(), 4);
        for id in &bad {
            assert!(f.item_dir(id).is_dir(), "{id}");
        }
    }

    #[tokio::test]
    async fn 만료() {
        let f = Fixture::new().await;
        let item = f.text(b"a").await.unwrap();
        let mut events = f.store.subscribe();
        f.clock.0.store(START + 9_999, Ordering::SeqCst);
        assert!(f.store.get(&item.id).is_some());
        assert_eq!(f.store.sweep().await, 0);

        f.clock.0.store(START + 10_000, Ordering::SeqCst);
        assert_eq!(f.store.get(&item.id), None);
        assert!(f.ids().is_empty());
        assert!(matches!(
            f.store.open_data(&item.id).await,
            Err(StoreError::NotFound)
        ));
        assert_eq!(f.store.used_bytes(), 1);
        assert_eq!(f.store.sweep().await, 1);
        assert!(!f.item_dir(&item.id).exists());
        assert_eq!(f.store.used_bytes(), 0);
        assert!(matches!(events.try_recv(), Ok(Event::Removed(id)) if id == item.id));
    }

    #[tokio::test]
    async fn 전송_중_삭제() {
        let f = Fixture::new().await;
        let item = f.file(None, &[9; 100]).await.unwrap();
        let (opened, mut file) = f.store.open_data(&item.id).await.unwrap();
        assert_eq!(opened, item);
        f.store.remove(&item.id).await.unwrap();
        let mut buf = Vec::new();
        file.read_to_end(&mut buf).await.unwrap();
        assert_eq!(buf, [9; 100]);
        assert!(!f.item_dir(&item.id).exists());
        assert_eq!((f.entries("tmp"), f.store.used_bytes()), (0, 0));
        assert!(matches!(
            f.store.remove(&item.id).await,
            Err(StoreError::NotFound)
        ));
    }

    #[tokio::test]
    async fn 동시_삭제는_하나만_성공() {
        let f = Fixture::new().await;
        let item = f.text(b"a").await.unwrap();
        let (a, b) = tokio::join!(f.store.remove(&item.id), f.store.remove(&item.id));
        assert!(a.is_ok() != b.is_ok());
        assert_eq!(f.store.used_bytes(), 0);
    }

    /// 확정이나 삭제가 시작된 뒤 요청이 끊겨도 끝까지 수행해야 한다.
    #[tokio::test]
    async fn 삭제_요청이_끊겨도_완료한다() {
        let f = Fixture::new().await;
        let item = f.text(b"a").await.unwrap();
        let mut events = f.store.subscribe();
        {
            let mut remove = Box::pin(f.store.remove(&item.id));
            assert!(futures_util::poll!(&mut remove).is_pending());
        }
        tokio::time::timeout(IDLE, events.recv())
            .await
            .unwrap()
            .unwrap();
        f.assert_reclaimed().await;
        assert!(!f.item_dir(&item.id).exists());
    }

    /// 어느 시점에 취소해도 디스크, 색인, 용량이 서로 맞아야 한다.
    #[tokio::test]
    async fn 업로드를_아무_때나_취소해도_일치한다() {
        let f = Fixture::with(Limits {
            max_total: u64::MAX,
            ..LIMITS
        })
        .await;
        for i in 0..60 {
            let store = f.store.clone();
            let task = tokio::spawn(async move {
                store
                    .receive(UploadKind::File, None, chunks(&[1; 60], 7), IDLE)
                    .await
            });
            tokio::time::sleep(Duration::from_micros(i * 150)).await;
            task.abort();
            let _ = task.await;
        }
        for _ in 0..100 {
            if f.entries("tmp") == 0 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        // 확정은 이름 변경 뒤에 색인하므로 남은 블로킹 작업을 조금 더 기다린다
        tokio::time::sleep(Duration::from_millis(100)).await;
        let listed = f.ids();
        assert_eq!(f.entries("tmp"), 0);
        assert_eq!(f.entries("items"), listed.len());
        assert!(listed.iter().all(|id| f.item_dir(id).is_dir()));
        assert_eq!(f.store.used_bytes(), listed.len() as u64 * 60);
    }

    /// 디스크에서 옮기지 못한 항목은 색인에 남아 다시 삭제할 수 있어야 한다.
    #[tokio::test]
    async fn 삭제_실패는_항목을_남긴다() {
        let f = Fixture::new().await;
        let item = f.text(b"a").await.unwrap();
        fs::remove_dir(f.path("tmp")).unwrap();
        fs::write(f.path("tmp"), b"").unwrap();
        assert!(matches!(
            f.store.remove(&item.id).await,
            Err(StoreError::Io(_))
        ));
        assert_eq!(f.store.get(&item.id), Some(item.clone()));
        assert_eq!(f.store.used_bytes(), 1);
    }

    #[tokio::test]
    async fn 목록_필터() {
        let f = Fixture::new().await;
        let text = f.text(b"a").await.unwrap();
        let old = f.file(Some("x"), b"1").await.unwrap();
        let png = f.file(Some("x.png"), b"\x89PNG\r\n\x1a\n").await.unwrap();
        let new = f.file(Some("x"), b"2").await.unwrap();

        let by_kind = f.store.list(&ListQuery {
            kinds: vec![Kind::Text, Kind::Image],
            ..all()
        });
        assert_eq!(ids(&by_kind), [png.id.as_str(), &text.id]);
        let by_name = f.store.list(&ListQuery {
            name: Some("x".into()),
            ..all()
        });
        assert_eq!(ids(&by_name), [new.id.as_str(), &old.id]);

        let first = f.store.list(&ListQuery { limit: 2, ..all() });
        assert_eq!(ids(&first), [new.id.as_str(), &png.id]);
        assert_eq!(first.next_before, Some(png.id));
        let second = f.store.list(&ListQuery {
            limit: 2,
            before: first.next_before,
            ..all()
        });
        assert_eq!(ids(&second), [old.id, text.id]);
        assert_eq!(second.next_before, None);
    }

    #[tokio::test]
    async fn 중복_잠금() {
        let f = Fixture::new().await;
        let again = Store::open(&f.path(""), LIMITS, TTL, f.clock.clone()).await;
        assert!(matches!(again, Err(StoreError::Locked)));
        f.reopen().await;
    }

    /// 링크를 따라가면 기동 시 정리가 저장소 밖의 파일을 지운다.
    #[cfg(unix)]
    #[tokio::test]
    async fn 하위_디렉터리가_링크면_열지_않는다() {
        for sub in ["items", "tmp"] {
            let dir = tempfile::tempdir().unwrap();
            let outside = tempfile::tempdir().unwrap();
            fs::write(outside.path().join("keep"), b"x").unwrap();
            std::os::unix::fs::symlink(outside.path(), dir.path().join(sub)).unwrap();
            let clock = Arc::new(TestClock(AtomicU64::new(START)));
            let opened = Store::open(dir.path(), LIMITS, TTL, clock).await;
            assert!(matches!(opened, Err(StoreError::Io(_))), "{sub}");
            assert!(outside.path().join("keep").exists(), "{sub}");
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn 권한() {
        use std::os::unix::fs::PermissionsExt;

        let f = Fixture::new().await;
        let item = f.text(b"a").await.unwrap();
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        let dir = f.item_dir(&item.id);
        for path in [&f.path(""), &f.path("items"), &f.path("tmp"), &dir] {
            assert_eq!(mode(path), 0o700, "{path:?}");
        }
        for path in [f.path(".lock"), dir.join("data"), dir.join("meta.json")] {
            assert_eq!(mode(&path), 0o600, "{path:?}");
        }
    }
}

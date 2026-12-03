//! 앱 공유 상태: 설정 파일 경로, 현재 허브 주소, 이 앱이 올린 항목.

use std::{collections::VecDeque, path::PathBuf, sync::Mutex, time::Duration};

use tauri::Url;
use tokio::{sync::watch, time::timeout};
use vectio_core::client::Client;

use crate::settings::Settings;

/// 기억해 둘 자기 업로드 ID 수.
const OWN_LIMIT: usize = 64;
/// 진행 중인 자기 업로드가 끝나기를 기다리는 최대 시간.
const PUSH_WAIT: Duration = Duration::from_secs(10);

/// `tauri::Manager::manage`로 등록하는 상태.
pub struct Hub {
    settings_path: PathBuf,
    url: watch::Sender<Option<Url>>,
    /// 진행 중인 자기 업로드 수. SSE 알림이 업로드 응답보다 먼저 올 수 있어 끝날 때까지 기다린다.
    pushing: watch::Sender<usize>,
    own: Mutex<VecDeque<String>>,
    /// IPC를 열어 준 허브 origin.
    granted: Mutex<Vec<String>>,
}

impl Hub {
    pub fn new(settings_path: PathBuf, url: Option<Url>) -> Self {
        Self {
            settings_path,
            url: watch::Sender::new(url),
            pushing: watch::Sender::new(0),
            own: Mutex::new(VecDeque::new()),
            granted: Mutex::new(Vec::new()),
        }
    }

    pub fn url(&self) -> Option<Url> {
        self.url.borrow().clone()
    }

    /// 주소 변경을 지켜보는 수신기.
    pub fn watch_url(&self) -> watch::Receiver<Option<Url>> {
        self.url.subscribe()
    }

    /// 현재 허브의 클라이언트.
    pub fn client(&self) -> Result<Client, String> {
        let url = self
            .url()
            .ok_or_else(|| "허브 주소가 설정되지 않았습니다".to_string())?;
        Client::new(url.as_str()).map_err(|e| e.to_string())
    }

    /// 설정 파일에 저장하고 주소를 바꾼다. 파일 I/O는 블로킹 스레드에서 한다.
    pub async fn save_url(&self, url: &Url) -> Result<(), String> {
        let path = self.settings_path.clone();
        let settings = Settings {
            server_url: Some(url.to_string()),
        };
        tauri::async_runtime::spawn_blocking(move || settings.save(&path))
            .await
            .map_err(|e| format!("설정을 저장하지 못했습니다: {e}"))?
            .map_err(|e| format!("설정을 저장하지 못했습니다: {e}"))?;
        self.url.send_replace(Some(url.clone()));
        Ok(())
    }

    /// origin을 처음 여는 것이면 `true`를 돌려주고 기록한다.
    pub fn mark_granted(&self, origin: &str) -> bool {
        let mut granted = self.granted.lock().unwrap_or_else(|e| e.into_inner());
        if granted.iter().any(|o| o == origin) {
            return false;
        }
        granted.push(origin.to_string());
        true
    }

    /// 자기 업로드를 시작한다. 반환값을 버리면 끝난 것으로 센다.
    pub fn begin_push(&self) -> PushGuard<'_> {
        self.pushing.send_modify(|n| *n += 1);
        PushGuard(self)
    }

    /// 이 앱이 올린 항목으로 기록한다.
    pub fn record_own(&self, id: String) {
        let mut own = self.own.lock().unwrap_or_else(|e| e.into_inner());
        if own.len() == OWN_LIMIT {
            own.pop_front();
        }
        own.push_back(id);
    }

    /// 다른 기기(또는 이 앱의 웹 UI)가 올린 항목인지. 진행 중인 자기 업로드가 끝나기를 잠시 기다린다.
    pub async fn is_foreign(&self, id: &str) -> bool {
        let mut pushing = self.pushing.subscribe();
        // 기다리다 시간이 넘으면 그때까지 기록된 것으로 판단한다
        let _ = timeout(PUSH_WAIT, pushing.wait_for(|n| *n == 0)).await;
        let own = self.own.lock().unwrap_or_else(|e| e.into_inner());
        !own.iter().any(|o| o == id)
    }
}

/// 진행 중인 자기 업로드 표시. 드롭하면 끝난다.
pub struct PushGuard<'a>(&'a Hub);

impl Drop for PushGuard<'_> {
    fn drop(&mut self) {
        self.0.pushing.send_modify(|n| *n = n.saturating_sub(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hub() -> Hub {
        Hub::new(PathBuf::from("unused.json"), None)
    }

    #[tokio::test]
    async fn 자기_업로드는_알리지_않는다() {
        let hub = hub();
        hub.record_own("a".to_string());
        assert!(!hub.is_foreign("a").await);
        assert!(hub.is_foreign("b").await);
    }

    #[tokio::test]
    async fn 업로드가_끝날_때까지_기다린다() {
        let hub = std::sync::Arc::new(hub());
        let guard = hub.begin_push();
        let check = {
            let hub = hub.clone();
            tokio::spawn(async move { hub.is_foreign("late").await })
        };
        tokio::time::sleep(Duration::from_millis(50)).await;
        // 응답이 늦게 와서 SSE 알림 뒤에 기록되는 경우
        hub.record_own("late".to_string());
        drop(guard);
        assert!(!check.await.unwrap());
    }

    #[test]
    fn 기록은_상한까지만() {
        let hub = hub();
        for i in 0..OWN_LIMIT + 1 {
            hub.record_own(i.to_string());
        }
        let own = hub.own.lock().unwrap();
        assert_eq!(own.len(), OWN_LIMIT);
        assert_eq!(own.front().map(String::as_str), Some("1"));
    }

    #[test]
    fn origin은_한_번만_연다() {
        let hub = hub();
        assert!(hub.mark_granted("http://hub:18080"));
        assert!(!hub.mark_granted("http://hub:18080"));
        assert!(hub.mark_granted("https://hub.ts.net"));
    }
}

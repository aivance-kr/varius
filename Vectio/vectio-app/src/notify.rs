//! 백그라운드 SSE 구독과 OS 토스트 알림.
//!
//! 다른 기기에서 항목이 올라오면 알린다. 창을 보고 있을 때와 이 앱이 올린 항목은 알리지 않는다.
//! 알림에는 이름·크기만 넣고 텍스트 미리보기는 넣지 않는다(클립보드에 비밀번호·토큰이 있을 수 있다).

use std::{
    pin::pin,
    time::{Duration, Instant},
};

use futures_util::StreamExt;
use tauri::{AppHandle, Manager, Runtime, Url};
use tauri_plugin_notification::{NotificationExt, PermissionState};
use tokio::{sync::watch, time::sleep};
use vectio_core::{
    client::{Client, Event},
    model::{Item, Kind},
    names::display_safe,
    units::format_size,
};

use crate::{hub::Hub, window};

const MIN_RETRY: Duration = Duration::from_secs(2);
const MAX_RETRY: Duration = Duration::from_secs(60);
/// 이만큼 연결이 유지됐으면 재시도 간격을 처음부터 센다.
const STABLE: Duration = Duration::from_secs(60);

/// 알림 권한이 없으면 요청한다. 거부돼도 앱은 계속 동작한다.
pub fn request_permission<R: Runtime>(app: &AppHandle<R>) {
    let notification = app.notification();
    match notification.permission_state() {
        Ok(PermissionState::Granted | PermissionState::Denied) => {}
        Ok(_) => {
            if let Err(e) = notification.request_permission() {
                eprintln!("알림 권한을 요청하지 못했습니다: {e}");
            }
        }
        Err(e) => eprintln!("알림 권한을 확인하지 못했습니다: {e}"),
    }
}

/// 허브 주소가 정해지면 구독하고, 끊기면 간격을 늘려 다시 붙는다. 주소가 바뀌면 새 주소로 옮긴다.
pub async fn watch_hub<R: Runtime>(app: AppHandle<R>, mut url: watch::Receiver<Option<Url>>) {
    let mut delay = MIN_RETRY;
    loop {
        let current = url.borrow_and_update().clone();
        let Some(current) = current else {
            if url.changed().await.is_err() {
                return;
            }
            continue;
        };
        let started = Instant::now();
        tokio::select! {
            changed = url.changed() => {
                if changed.is_err() {
                    return;
                }
                delay = MIN_RETRY;
                continue;
            }
            result = listen(&app, &current) => {
                if let Err(e) = result {
                    eprintln!("허브 알림 구독이 끊겼습니다: {e}");
                }
            }
        }
        if started.elapsed() >= STABLE {
            delay = MIN_RETRY;
        }
        tokio::select! {
            changed = url.changed() => {
                if changed.is_err() {
                    return;
                }
                delay = MIN_RETRY;
            }
            () = sleep(delay) => delay = (delay * 2).min(MAX_RETRY),
        }
    }
}

async fn listen<R: Runtime>(app: &AppHandle<R>, url: &Url) -> Result<(), vectio_core::Error> {
    let client = Client::new(url.as_str())?;
    let mut events = pin!(client.subscribe().await?);
    while let Some(event) = events.next().await {
        if let Event::Added(item) = event? {
            let app = app.clone();
            // 자기 업로드 확인이 기다릴 수 있으므로 다음 알림을 막지 않게 따로 돈다
            tauri::async_runtime::spawn(async move { notify_added(&app, item).await });
        }
    }
    Ok(())
}

async fn notify_added<R: Runtime>(app: &AppHandle<R>, item: Item) {
    let hub = app.state::<Hub>();
    if !hub.is_foreign(&item.id).await || window::is_active(app) {
        return;
    }
    let (title, body) = message(&item);
    show(app, &title, &body);
}

/// OS 토스트 알림을 띄운다.
pub fn show<R: Runtime>(app: &AppHandle<R>, title: &str, body: &str) {
    if let Err(e) = app.notification().builder().title(title).body(body).show() {
        eprintln!("알림을 띄우지 못했습니다: {e}");
    }
}

/// 새 항목 알림의 제목과 본문. 텍스트 내용은 넣지 않는다.
pub fn message(item: &Item) -> (String, String) {
    let size = format_size(item.size);
    match item.kind {
        Kind::Text => ("Vectio: 새 텍스트".to_string(), size),
        Kind::Image | Kind::File => {
            let title = if item.kind == Kind::Image {
                "Vectio: 새 이미지"
            } else {
                "Vectio: 새 파일"
            };
            let body = match &item.name {
                Some(name) => format!("{} ({size})", display_safe(name)),
                None => size,
            };
            (title.to_string(), body)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(kind: Kind, name: Option<&str>, preview: Option<&str>) -> Item {
        Item {
            id: "01890a5d-ac96-774b-bcce-b302099a8057".to_string(),
            kind,
            name: name.map(str::to_string),
            size: 2048,
            mime: "application/octet-stream".to_string(),
            preview: preview.map(str::to_string),
            created_at: 1,
            expires_at: 2,
        }
    }

    #[test]
    fn 텍스트_내용은_알림에_넣지_않는다() {
        let (title, body) = message(&item(Kind::Text, None, Some("비밀번호 hunter2")));
        assert_eq!(title, "Vectio: 새 텍스트");
        assert!(!body.contains("hunter2"), "{body}");
        assert_eq!(body, format_size(2048));
    }

    #[test]
    fn 파일과_이미지는_이름과_크기() {
        let (title, body) = message(&item(Kind::File, Some("build.tar.gz"), None));
        assert_eq!(title, "Vectio: 새 파일");
        assert_eq!(body, format!("build.tar.gz ({})", format_size(2048)));
        let (title, _) = message(&item(Kind::Image, None, None));
        assert_eq!(title, "Vectio: 새 이미지");
    }

    #[test]
    fn 이름의_제어_문자는_정리() {
        let (_, body) = message(&item(Kind::File, Some("a\u{202e}b\n.txt"), None));
        assert!(
            !body.contains('\u{202e}') && !body.contains('\n'),
            "{body:?}"
        );
    }
}

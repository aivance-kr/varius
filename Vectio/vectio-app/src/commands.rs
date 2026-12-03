//! 웹 UI에서 부르는 앱 명령. 권한은 `build.rs`의 앱 매니페스트와 capability로 제한한다.
//!
//! - 설정 화면(앱 포함 페이지): `get_server_url`, `set_server_url`
//! - 허브 페이지(원격): `copy_image`

use tauri::{AppHandle, State};
use vectio_core::client::Client;

use crate::{hub::Hub, settings::parse_server_url, window};

/// 저장된 허브 주소.
#[tauri::command]
pub fn get_server_url(hub: State<'_, Hub>) -> Option<String> {
    hub.url().map(|url| url.to_string())
}

/// 허브 주소를 검사·접속 확인한 뒤 저장하고 허브 페이지로 이동한다.
#[tauri::command]
pub async fn set_server_url(
    app: AppHandle,
    hub: State<'_, Hub>,
    url: String,
) -> Result<(), String> {
    let url = parse_server_url(&url)?;
    // 잘못된 주소를 저장해 빈 화면이 뜨지 않게 목록 하나를 먼저 받아 본다
    let client = Client::new(url.as_str()).map_err(|e| e.to_string())?;
    client
        .list(&[], None, 1)
        .await
        .map_err(|e| format!("허브에 접속하지 못했습니다: {e}"))?;
    hub.save_url(&url).await?;
    window::open_hub(&app, &url)
}

/// 이미지 항목을 OS 클립보드에 복사한다. HTTP 접속이어도 동작한다.
#[tauri::command]
pub async fn copy_image(hub: State<'_, Hub>, id: String) -> Result<(), String> {
    #[cfg(desktop)]
    {
        crate::desktop::copy_image(&hub, &id).await
    }
    #[cfg(mobile)]
    {
        let _ = (hub, id);
        Err("이 기기에서는 OS 클립보드 복사를 지원하지 않습니다".to_string())
    }
}

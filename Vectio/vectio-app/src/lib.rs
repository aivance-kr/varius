//! Vectio 데스크톱 앱(Tauri v2).
//!
//! 허브 웹 UI를 창에 띄우고, 트레이 상주·글로벌 단축키(Alt+V)·새 항목 알림·HTTP 이미지 복사를 더한다.
//! 데스크톱 전용 기능(트레이, 단축키, arboard)은 `#[cfg(desktop)]`의 [`desktop`] 모듈에 모아
//! Android·iOS 빌드에서 빠지게 한다.

mod commands;
#[cfg(desktop)]
mod desktop;
mod hub;
#[cfg(target_os = "macos")]
mod integration;
mod notify;
mod settings;
pub mod share;
mod window;

use std::error::Error;

use tauri::{App, Manager, RunEvent};

use crate::{
    hub::Hub,
    settings::{FILE_NAME, Settings},
};

/// 앱을 실행한다. 모바일에서는 이 함수가 진입점이다.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default().plugin(tauri_plugin_notification::init());
    #[cfg(desktop)]
    let builder = builder.plugin(desktop::shortcut_plugin());
    let app = builder
        .invoke_handler(tauri::generate_handler![
            commands::get_server_url,
            commands::set_server_url,
            commands::copy_image,
        ])
        .setup(|app| setup(app))
        .build(tauri::generate_context!());
    match app {
        Ok(app) => app.run(on_event),
        Err(e) => {
            eprintln!("Vectio 앱을 시작하지 못했습니다: {e}");
            std::process::exit(1);
        }
    }
}

fn setup(app: &mut App) -> Result<(), Box<dyn Error>> {
    let path = app.path().app_config_dir()?.join(FILE_NAME);
    let settings = Settings::load(&path).unwrap_or_else(|e| {
        eprintln!("설정 파일을 읽지 못해 주소를 다시 입력받습니다: {e}");
        Settings::default()
    });
    let url = settings.server();
    let hub = Hub::new(path, url.clone());
    let watched = hub.watch_url();
    app.manage(hub);

    let handle = app.handle();
    if let Some(url) = &url {
        // 실패해도 창과 알림은 동작하므로 이미지 복사만 빠진다
        if let Err(e) = window::grant(handle, url) {
            eprintln!("{e}");
        }
    }
    window::create_main(handle, url.as_ref())?;
    #[cfg(desktop)]
    {
        desktop::create_tray(handle)?;
        desktop::register_shortcut(handle);
    }
    // CLI 경로와 Finder 빠른 동작을 등록한다(Windows는 설치 파일이 한다)
    #[cfg(target_os = "macos")]
    integration::spawn();
    notify::request_permission(handle);
    tauri::async_runtime::spawn(notify::watch_hub(handle.clone(), watched));
    Ok(())
}

fn on_event(app: &tauri::AppHandle, event: RunEvent) {
    match event {
        // 트레이에 상주하므로 창이 모두 닫혀도 끝내지 않는다. 종료는 트레이 메뉴의 `exit`로만 한다
        RunEvent::ExitRequested {
            code: None, api, ..
        } => api.prevent_exit(),
        // macOS Dock 아이콘을 누르면 숨긴 창을 다시 보인다
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => window::show(app),
        _ => {}
    }
    // macOS가 아니면 `app`을 쓰는 분기가 없다
    let _ = app;
}

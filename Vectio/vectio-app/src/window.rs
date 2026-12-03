//! 메인 창: 허브 페이지 또는 앱에 포함된 설정 화면.
//!
//! 허브 주소가 있으면 허브가 서빙하는 웹 UI를 그대로 연다. 같은 출처로 동작하므로 서버의
//! `Host`·`Origin`·CSP 검사를 그대로 통과하고 CORS를 열 필요가 없다. 주소가 없으면 앱에 포함된
//! `web-ui/index.html`이 Tauri 환경을 감지해 설정 화면을 보여 준다.

use tauri::{
    AppHandle, Manager, Runtime, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    ipc::CapabilityBuilder,
};

use crate::{hub::Hub, settings::remote_pattern};

/// 메인 창 라벨. `capabilities/default.json`과 맞춘다.
pub const MAIN: &str = "main";

/// 허브 페이지에 허용하는 앱 명령 권한.
const HUB_PERMISSIONS: [&str; 1] = ["allow-copy-image"];

/// 메인 창을 만든다.
pub fn create_main<R: Runtime>(
    app: &AppHandle<R>,
    url: Option<&Url>,
) -> tauri::Result<WebviewWindow<R>> {
    let target = match url {
        Some(url) => WebviewUrl::External(url.clone()),
        None => WebviewUrl::App("index.html".into()),
    };
    let builder = WebviewWindowBuilder::new(app, MAIN, target).title("Vectio");
    #[cfg(desktop)]
    let builder = builder
        .inner_size(900.0, 760.0)
        .min_inner_size(420.0, 480.0)
        // web-ui의 HTML5 끌어다 놓기 업로드가 동작하도록 Tauri의 파일 드롭 처리를 끈다
        .disable_drag_drop_handler();
    let window = builder.build()?;
    #[cfg(desktop)]
    {
        // 닫기(X)는 종료가 아니라 트레이로 숨기기다. 종료는 트레이 메뉴에서 한다
        let hidden = window.clone();
        window.on_window_event(move |event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                if let Err(e) = hidden.hide() {
                    eprintln!("창을 숨기지 못했습니다: {e}");
                }
            }
        });
    }
    Ok(window)
}

/// 허브 페이지가 앱 명령(이미지 복사)을 부를 수 있게 그 origin에만 권한을 연다.
pub fn grant<R: Runtime>(app: &AppHandle<R>, url: &Url) -> Result<(), String> {
    let origin = url.origin().ascii_serialization();
    if !app.state::<Hub>().mark_granted(&origin) {
        return Ok(());
    }
    let id: String = origin
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let mut capability = CapabilityBuilder::new(format!("hub-{id}"))
        .local(false)
        .remote(remote_pattern(url))
        .window(MAIN);
    for permission in HUB_PERMISSIONS {
        capability = capability.permission(permission);
    }
    app.add_capability(capability)
        .map_err(|e| format!("허브 페이지 권한을 설정하지 못했습니다: {e}"))
}

/// 허브 페이지로 이동한다.
pub fn open_hub<R: Runtime>(app: &AppHandle<R>, url: &Url) -> Result<(), String> {
    grant(app, url)?;
    let window = main(app).ok_or_else(|| "메인 창이 없습니다".to_string())?;
    window
        .navigate(url.clone())
        .map_err(|e| format!("허브 페이지를 열지 못했습니다: {e}"))
}

/// 앱에 포함된 설정 화면으로 이동해 보여 준다.
#[cfg(desktop)]
pub fn show_setup<R: Runtime>(app: &AppHandle<R>) {
    let Some(window) = main(app) else { return };
    match local_url("index.html") {
        Ok(url) => {
            if let Err(e) = window.navigate(url) {
                eprintln!("설정 화면을 열지 못했습니다: {e}");
            }
        }
        Err(e) => eprintln!("설정 화면 주소를 만들지 못했습니다: {e}"),
    }
    show(app);
}

/// 앱에 포함된 파일의 주소. Windows·Android는 `http://tauri.localhost`, 나머지는 `tauri://localhost`다.
#[cfg(desktop)]
fn local_url(path: &str) -> Result<Url, String> {
    let base = if cfg!(any(windows, target_os = "android")) {
        "http://tauri.localhost/"
    } else {
        "tauri://localhost/"
    };
    Url::parse(base)
        .and_then(|base| base.join(path))
        .map_err(|e| e.to_string())
}

pub fn main<R: Runtime>(app: &AppHandle<R>) -> Option<WebviewWindow<R>> {
    app.get_webview_window(MAIN)
}

/// 사용자가 창을 보고 있는지. 보고 있으면 새 항목 알림을 띄우지 않는다.
pub fn is_active<R: Runtime>(app: &AppHandle<R>) -> bool {
    main(app).is_some_and(|w| {
        w.is_visible().unwrap_or(false)
            && w.is_focused().unwrap_or(false)
            && !w.is_minimized().unwrap_or(false)
    })
}

/// 창을 앞으로 가져온다.
#[cfg(desktop)]
pub fn show<R: Runtime>(app: &AppHandle<R>) {
    let Some(window) = main(app) else { return };
    let shown = window
        .unminimize()
        .and_then(|()| window.show())
        .and_then(|()| window.set_focus());
    if let Err(e) = shown {
        eprintln!("창을 보이지 못했습니다: {e}");
    }
}

/// 보고 있으면 숨기고, 아니면 보여 준다(글로벌 단축키).
#[cfg(desktop)]
pub fn toggle<R: Runtime>(app: &AppHandle<R>) {
    if is_active(app) {
        if let Some(Err(e)) = main(app).map(|w| w.hide()) {
            eprintln!("창을 숨기지 못했습니다: {e}");
        }
    } else {
        show(app);
    }
}

#[cfg(all(test, desktop))]
mod tests {
    use super::*;

    #[test]
    fn 설정_화면_주소() {
        let url = local_url("index.html").unwrap();
        assert_eq!(url.path(), "/index.html");
        assert!(matches!(url.scheme(), "tauri" | "http"));
    }
}

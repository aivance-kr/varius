//! 데스크톱(macOS·Windows·Linux) 전용: 시스템 트레이, 글로벌 단축키, OS 클립보드(arboard).

use tauri::{
    AppHandle, Manager, Runtime,
    menu::{Menu, MenuItem, PredefinedMenuItem},
    plugin::TauriPlugin,
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
use vectio_core::clipboard::{self, Clip};

use crate::{hub::Hub, notify, window};

/// 클립보드로 복사할 이미지의 최대 크기(CLI `pull --clipboard`와 같다).
const MAX_IMAGE: u64 = 100 << 20;

const MENU_OPEN: &str = "open";
const MENU_PUSH: &str = "push";
const MENU_SERVER: &str = "server";
const MENU_QUIT: &str = "quit";

/// 창 토글 단축키. macOS에서는 Alt가 Option 키다.
fn toggle_shortcut() -> Shortcut {
    Shortcut::new(Some(Modifiers::ALT), Code::KeyV)
}

/// 글로벌 단축키 플러그인. 눌렀을 때만 창을 토글한다(뗄 때는 무시).
pub fn shortcut_plugin<R: Runtime>() -> TauriPlugin<R> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, shortcut, event| {
            if *shortcut == toggle_shortcut() && event.state() == ShortcutState::Pressed {
                window::toggle(app);
            }
        })
        .build()
}

/// 단축키를 등록한다. 다른 앱이 이미 쓰고 있으면 알리고 계속한다.
pub fn register_shortcut<R: Runtime>(app: &AppHandle<R>) {
    if let Err(e) = app.global_shortcut().register(toggle_shortcut()) {
        eprintln!("단축키(Alt+V)를 등록하지 못했습니다: {e}");
        notify::show(
            app,
            "Vectio",
            "Alt+V(Option+V) 단축키를 다른 앱이 쓰고 있어 등록하지 못했습니다",
        );
    }
}

/// 트레이 아이콘과 메뉴를 만든다.
pub fn create_tray<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, MENU_OPEN, "열기", true, None::<&str>)?;
    let push = MenuItem::with_id(app, MENU_PUSH, "클립보드 즉시 전송", true, None::<&str>)?;
    let server = MenuItem::with_id(app, MENU_SERVER, "허브 주소 변경", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, MENU_QUIT, "종료", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &push, &server, &separator, &quit])?;

    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("Vectio")
        .menu(&menu)
        // macOS 메뉴 막대는 클릭하면 메뉴가 뜨는 것이 관례이고, Windows는 왼쪽 클릭으로 창을 연다
        .show_menu_on_left_click(cfg!(target_os = "macos"))
        .on_menu_event(|app, event| match event.id().as_ref() {
            MENU_OPEN => window::show(app),
            MENU_PUSH => push_clipboard(app),
            MENU_SERVER => window::show_setup(app),
            MENU_QUIT => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
                && !cfg!(target_os = "macos")
            {
                window::show(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

/// 트레이 메뉴 "클립보드 즉시 전송": OS 클립보드의 이미지를 우선, 없으면 텍스트를 올리고 결과를 알린다.
pub fn push_clipboard<R: Runtime>(app: &AppHandle<R>) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        match push(&app).await {
            Ok(what) => notify::show(&app, "Vectio", &format!("클립보드의 {what}를 보냈습니다")),
            Err(e) => notify::show(&app, "Vectio: 전송 실패", &e),
        }
    });
}

async fn push<R: Runtime>(app: &AppHandle<R>) -> Result<&'static str, String> {
    let hub = app.state::<Hub>();
    let client = hub.client()?;
    let clip = blocking(|| clipboard::system()()?.read()).await?;
    let (kind, body, what) = match clip {
        Clip::Text(text) if text.is_empty() => {
            return Err("클립보드가 비어 있습니다".to_string());
        }
        Clip::Text(text) => ("text", text.into_bytes(), "텍스트"),
        // 서버가 시그니처로 이미지임을 확인하고 이름을 붙인다(CLI `push --clipboard`와 같다)
        Clip::Png(png) => ("file", png, "이미지"),
    };
    let len = body.len() as u64;
    // SSE 알림이 업로드 응답보다 먼저 와도 자기 업로드로 알아보게 한다
    let _pushing = hub.begin_push();
    let item = client
        .upload(kind, None, body.into(), Some(len))
        .await
        .map_err(|e| e.to_string())?;
    hub.record_own(item.id);
    Ok(what)
}

/// 이미지 항목을 받아 PNG로 바꾼 뒤 OS 클립보드에 넣는다.
pub async fn copy_image(hub: &Hub, id: &str) -> Result<(), String> {
    let client = hub.client()?;
    let bytes = client
        .content_bytes(id, MAX_IMAGE)
        .await
        .map_err(|e| e.to_string())?;
    blocking(move || {
        let png = clipboard::to_png(&bytes)?;
        clipboard::system()()?.write(Clip::Png(png))
    })
    .await
}

/// `arboard`는 동기 API이고 이미지 변환은 CPU를 쓰므로 블로킹 스레드에서 돈다.
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, vectio_core::Error> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| format!("클립보드 작업이 중단되었습니다: {e}"))?
        .map_err(|e| e.to_string())
}

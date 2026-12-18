//! 로컬 설정 파일(`<앱 설정 디렉터리>/settings.json`).
//!
//! 파일 형식과 경로는 CLI도 읽으므로 `vectio_core::settings`에 있다. 여기서는 앱 전용 도움 함수만 둔다.

use tauri::Url;
pub use vectio_core::settings::{FILE_NAME, Settings, parse_server_url, settings_path};

/// 허브 페이지에 IPC를 열어 줄 URL 패턴(origin 아래 전체).
pub fn remote_pattern(url: &Url) -> String {
    format!("{}/*", url.origin().ascii_serialization())
}

#[cfg(test)]
mod tests {
    use super::*;
    use vectio_core::settings::APP_IDENTIFIER;

    #[test]
    fn 설정_디렉터리_이름은_tauri_식별자와_같다() {
        let conf = include_str!("../tauri.conf.json");
        assert!(conf.contains(&format!("\"identifier\": \"{APP_IDENTIFIER}\"")));
    }

    #[test]
    fn 원격_패턴은_origin_기준() {
        let url = parse_server_url("http://martin-server:18080").unwrap();
        assert_eq!(remote_pattern(&url), "http://martin-server:18080/*");
        let url = parse_server_url("https://hub.example.ts.net").unwrap();
        assert_eq!(remote_pattern(&url), "https://hub.example.ts.net/*");
    }
}

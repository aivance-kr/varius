//! 로컬 설정 파일(`<앱 설정 디렉터리>/settings.json`).

use std::{
    fs,
    io::{self, ErrorKind},
    path::Path,
};

use serde::{Deserialize, Serialize};
use tauri::Url;

/// 설정 파일 이름.
pub const FILE_NAME: &str = "settings.json";

/// `tauri.conf.json`의 `identifier`. 설정 디렉터리 이름이며 Tauri 없이 경로를 구할 때 쓴다.
pub const APP_IDENTIFIER: &str = "kr.aivance.vectio";

/// Tauri 앱 핸들 없이 구한 설정 디렉터리. Tauri의 `app_config_dir`와 같은 위치다.
///
/// 창을 띄우지 않는 `share` 모드가 같은 설정 파일을 읽을 때 쓴다.
pub fn config_dir() -> Option<std::path::PathBuf> {
    use std::{env, path::PathBuf};
    let base = if cfg!(windows) {
        env::var_os("APPDATA").map(PathBuf::from)?
    } else if cfg!(target_os = "macos") {
        PathBuf::from(env::var_os("HOME")?).join("Library/Application Support")
    } else {
        env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?
    };
    Some(base.join(APP_IDENTIFIER))
}

/// 앱 설정. 클립보드 내용 같은 민감한 값은 넣지 않는다.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    /// 허브 주소(`VECTIO_URL`과 같은 값).
    #[serde(default)]
    pub server_url: Option<String>,
}

impl Settings {
    /// 파일이 없으면 기본값이다.
    pub fn load(path: &Path) -> io::Result<Self> {
        match fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(io::Error::other),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }

    /// 같은 디렉터리의 임시 파일에 쓴 뒤 옮겨, 중간에 끊겨도 기존 파일이 깨지지 않게 한다.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let dir = path
            .parent()
            .ok_or_else(|| io::Error::other("설정 파일 경로에 디렉터리가 없습니다"))?;
        fs::create_dir_all(dir)?;
        let json = serde_json::to_vec_pretty(self).map_err(io::Error::other)?;
        let temp = path.with_extension("json.tmp");
        fs::write(&temp, json)?;
        fs::rename(&temp, path)
    }

    /// 저장된 허브 주소. 손으로 고쳐 잘못된 값이면 없는 것으로 본다.
    pub fn server(&self) -> Option<Url> {
        self.server_url
            .as_deref()
            .and_then(|url| parse_server_url(url).ok())
    }
}

/// 입력한 허브 주소를 검사해 정규화한다.
///
/// `http`/`https`만 받고 계정 정보·경로·질의·조각은 거부한다. 웹 UI가 `/api/v1`을 절대 경로로 부르므로
/// 허브는 루트에 있어야 한다. 스킴을 빼고 `ubuntu-server:18080`처럼 적으면 `http://`를 붙인다.
pub fn parse_server_url(input: &str) -> Result<Url, String> {
    let input = input.trim();
    if input.is_empty() {
        return Err("허브 주소를 입력하세요".to_string());
    }
    let invalid = || "올바른 허브 주소가 아닙니다 (예: http://ubuntu-server:18080)".to_string();
    let text = if input.contains("://") {
        input.to_string()
    } else {
        format!("http://{input}")
    };
    let url = Url::parse(&text).map_err(|_| invalid())?;
    let valid = matches!(url.scheme(), "http" | "https")
        && url.host_str().is_some_and(|host| !host.is_empty())
        && url.username().is_empty()
        && url.password().is_none()
        && url.path() == "/"
        && url.query().is_none()
        && url.fragment().is_none();
    if !valid {
        return Err(invalid());
    }
    Ok(url)
}

/// 허브 페이지에 IPC를 열어 줄 URL 패턴(origin 아래 전체).
pub fn remote_pattern(url: &Url) -> String {
    format!("{}/*", url.origin().ascii_serialization())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 설정_디렉터리_이름은_tauri_식별자와_같다() {
        let conf = include_str!("../tauri.conf.json");
        assert!(conf.contains(&format!("\"identifier\": \"{APP_IDENTIFIER}\"")));
    }

    #[test]
    fn 주소_정규화() {
        for (input, expected) in [
            ("http://ubuntu-server:18080", "http://ubuntu-server:18080/"),
            (
                " http://ubuntu-server:18080/ ",
                "http://ubuntu-server:18080/",
            ),
            ("ubuntu-server:18080", "http://ubuntu-server:18080/"),
            ("100.64.0.1:18080", "http://100.64.0.1:18080/"),
            (
                "https://ubuntu-server.tail1234.ts.net",
                "https://ubuntu-server.tail1234.ts.net/",
            ),
        ] {
            assert_eq!(
                parse_server_url(input).unwrap().as_str(),
                expected,
                "{input}"
            );
        }
    }

    #[test]
    fn 잘못된_주소_거부() {
        for input in [
            "",
            "   ",
            "ftp://hub",
            "file:///etc/passwd",
            "http://user:pw@hub:18080",
            "http://hub:18080/sub",
            "http://hub:18080/?a=1",
            "http://hub:18080/#x",
            "javascript:alert(1)",
        ] {
            assert!(parse_server_url(input).is_err(), "{input}");
        }
    }

    #[test]
    fn 원격_패턴은_origin_기준() {
        let url = parse_server_url("http://ubuntu-server:18080").unwrap();
        assert_eq!(remote_pattern(&url), "http://ubuntu-server:18080/*");
        let url = parse_server_url("https://hub.example.ts.net").unwrap();
        assert_eq!(remote_pattern(&url), "https://hub.example.ts.net/*");
    }

    #[test]
    fn 저장과_읽기() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join(FILE_NAME);
        assert_eq!(Settings::load(&path).unwrap(), Settings::default());
        let settings = Settings {
            server_url: Some("http://ubuntu-server:18080/".to_string()),
        };
        settings.save(&path).unwrap();
        let loaded = Settings::load(&path).unwrap();
        assert_eq!(loaded, settings);
        assert_eq!(
            loaded.server().unwrap().as_str(),
            "http://ubuntu-server:18080/"
        );
        assert!(!path.with_extension("json.tmp").exists());
    }

    #[test]
    fn 손상된_값은_주소_없음() {
        let settings = Settings {
            server_url: Some("ftp://hub".to_string()),
        };
        assert_eq!(settings.server(), None);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE_NAME);
        fs::write(&path, b"{not json").unwrap();
        assert!(Settings::load(&path).is_err());
    }
}

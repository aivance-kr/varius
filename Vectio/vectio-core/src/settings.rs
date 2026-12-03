//! 데스크톱 앱 설정 파일(`<앱 설정 디렉터리>/settings.json`).
//!
//! 데스크톱 앱이 허브 주소를 저장하고, CLI는 `VECTIO_URL`이 없을 때 같은 파일을 읽는다.
//! 앱을 설치하고 주소를 한 번 입력하면 CLI·우클릭 공유에도 그 주소가 쓰이게 하려는 것이다.

use std::{
    env, fs,
    io::{self, ErrorKind},
    path::{Path, PathBuf},
};

use reqwest::Url;
use serde::{Deserialize, Serialize};

use crate::Error;

/// 설정 파일 이름.
pub const FILE_NAME: &str = "settings.json";

/// 데스크톱 앱 `tauri.conf.json`의 `identifier`. 설정 디렉터리 이름이다.
pub const APP_IDENTIFIER: &str = "kr.aivance.vectio";

/// Tauri 앱 핸들 없이 구한 앱 설정 디렉터리. Tauri의 `app_config_dir`와 같은 위치다.
pub fn config_dir() -> Option<PathBuf> {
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

/// 앱 설정 파일 경로.
pub fn settings_path() -> Option<PathBuf> {
    config_dir().map(|dir| dir.join(FILE_NAME))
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

/// 설정 파일에 저장된 허브 주소. 파일이 없거나 주소가 비어 있으면 `None`이다.
///
/// 파일을 읽지 못하거나 주소가 잘못됐으면 오류다. 사용자가 정한 허브가 아닌 곳으로
/// 파일이 올라가지 않게 호출자가 다른 주소로 넘어가지 않도록 한다.
pub fn saved_server(path: &Path) -> Result<Option<Url>, Error> {
    let settings = Settings::load(path).map_err(|e| {
        Error::new(format!(
            "앱 설정 파일을 읽지 못했습니다 ({}): {e}",
            path.display()
        ))
    })?;
    match (&settings.server_url, settings.server()) {
        (_, Some(url)) => Ok(Some(url)),
        (Some(_), None) => Err(Error::new(
            "앱 설정의 허브 주소가 올바르지 않습니다. 앱에서 다시 입력하세요",
        )),
        (None, None) => Ok(None),
    }
}

/// 입력한 허브 주소를 검사해 정규화한다.
///
/// `http`/`https`만 받고 계정 정보·경로·질의·조각은 거부한다. 웹 UI가 `/api/v1`을 절대 경로로 부르므로
/// 허브는 루트에 있어야 한다. 스킴을 빼고 `martin-server:18080`처럼 적으면 `http://`를 붙인다.
pub fn parse_server_url(input: &str) -> Result<Url, String> {
    let input = input.trim();
    if input.is_empty() {
        return Err("허브 주소를 입력하세요".to_string());
    }
    let invalid = || "올바른 허브 주소가 아닙니다 (예: http://martin-server:18080)".to_string();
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 주소_정규화() {
        for (input, expected) in [
            ("http://martin-server:18080", "http://martin-server:18080/"),
            (
                " http://martin-server:18080/ ",
                "http://martin-server:18080/",
            ),
            ("martin-server:18080", "http://martin-server:18080/"),
            ("100.64.0.1:18080", "http://100.64.0.1:18080/"),
            (
                "https://martin-server.tail1234.ts.net",
                "https://martin-server.tail1234.ts.net/",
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
    fn 저장과_읽기() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join(FILE_NAME);
        assert_eq!(Settings::load(&path).unwrap(), Settings::default());
        assert_eq!(saved_server(&path).unwrap(), None);
        let settings = Settings {
            server_url: Some("http://martin-server:18080/".to_string()),
        };
        settings.save(&path).unwrap();
        let loaded = Settings::load(&path).unwrap();
        assert_eq!(loaded, settings);
        assert_eq!(
            saved_server(&path).unwrap().unwrap().as_str(),
            "http://martin-server:18080/"
        );
        assert!(!path.with_extension("json.tmp").exists());
    }

    #[test]
    fn 손상된_값은_오류() {
        let settings = Settings {
            server_url: Some("ftp://hub".to_string()),
        };
        assert_eq!(settings.server(), None);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE_NAME);
        settings.save(&path).unwrap();
        assert!(saved_server(&path).is_err());
        fs::write(&path, b"{not json").unwrap();
        assert!(Settings::load(&path).is_err());
        assert!(saved_server(&path).is_err());
    }
}

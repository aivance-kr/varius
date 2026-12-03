//! `--share <파일>...`로 실행했을 때의 백그라운드 업로드 모드.
//!
//! 창과 트레이를 만들지 않고 허브에 파일을 올린 뒤 OS 알림만 띄우고 끝난다.
//! 허브 주소는 앱 설정 파일에서 읽고, 설정 파일이 없을 때만 `VECTIO_URL`을 쓴다.
//! 경로만 넘기는 실행으로는 켜지지 않는다. 다른 프로그램이 인자를 넘겨 파일이 조용히 올라가는 일을
//! 막으려고 명시적인 `--share`를 요구한다.

use std::{env, ffi::OsString};

use vectio_cli::cli::share;
use vectio_core::client::{Client, URL_ENV};

use crate::settings::{FILE_NAME, Settings, config_dir, parse_server_url};

/// 공유 모드를 켜는 인자.
pub const SHARE_FLAG: &str = "--share";

/// 명령행 인자의 해석 결과.
#[derive(Debug, PartialEq, Eq)]
enum Request {
    /// `--share`가 없다. GUI를 띄운다.
    Gui,
    /// `--share` 뒤에 올릴 파일이 없거나 존재하지 않는 경로가 있다.
    Invalid(String),
    Share(Vec<std::path::PathBuf>),
}

fn parse_args(args: &[OsString]) -> Request {
    match args.split_first() {
        Some((flag, rest)) if flag == SHARE_FLAG => {
            let paths: Vec<_> = rest.iter().map(std::path::PathBuf::from).collect();
            if paths.is_empty() {
                Request::Invalid("올릴 파일이 없습니다".to_string())
            } else if let Some(missing) = paths.iter().find(|p| !p.exists()) {
                let name = vectio_core::names::display_safe(&missing.to_string_lossy());
                Request::Invalid(format!("파일이 없습니다: {name}"))
            } else {
                Request::Share(paths)
            }
        }
        _ => Request::Gui,
    }
}

/// `--share`로 실행됐으면 업로드하고 종료 코드를 돌려준다. 아니면 `None`(GUI를 띄운다).
pub fn run_if_requested() -> Option<i32> {
    let args: Vec<OsString> = env::args_os().skip(1).collect();
    let paths = match parse_args(&args) {
        Request::Gui => return None,
        Request::Invalid(message) => {
            share::notify("Vectio 업로드 실패", &message);
            return Some(1);
        }
        Request::Share(paths) => paths,
    };
    let runtime = match tokio::runtime::Runtime::new() {
        Ok(runtime) => runtime,
        Err(e) => {
            share::notify(
                "Vectio 업로드 실패",
                &format!("런타임을 만들지 못했습니다: {e}"),
            );
            return Some(1);
        }
    };
    let client = match hub_client() {
        Ok(client) => client,
        Err(message) => {
            share::notify("Vectio 업로드 실패", &message);
            return Some(1);
        }
    };
    // 업로드 중 실패는 `upload`가 알림까지 띄운다
    let result = runtime.block_on(share::upload(&paths, &client));
    Some(i32::from(result.is_err()))
}

/// 설정 파일의 허브 주소로, 설정 파일이 없을 때만 `VECTIO_URL`로 접속한다.
///
/// 설정 파일이 있는데 읽지 못하거나 주소가 잘못됐으면 환경변수로 넘어가지 않고 실패한다.
/// 사용자가 정한 허브가 아닌 곳으로 파일이 올라가는 것을 막기 위해서다.
fn hub_client() -> Result<Client, String> {
    let settings = match config_dir() {
        Some(dir) => Settings::load(&dir.join(FILE_NAME))
            .map_err(|e| format!("앱 설정 파일을 읽지 못했습니다: {e}"))?,
        None => Settings::default(),
    };
    match (&settings.server_url, settings.server()) {
        (_, Some(url)) => Client::new(url.as_str()).map_err(|e| e.to_string()),
        (Some(_), None) => {
            Err("앱 설정의 허브 주소가 올바르지 않습니다. 앱에서 다시 입력하세요".to_string())
        }
        (None, None) => env_client(),
    }
}

/// `VECTIO_URL`을 앱 설정과 같은 규칙(`parse_server_url`)으로 검사해 접속한다.
fn env_client() -> Result<Client, String> {
    let value = env::var(URL_ENV).map_err(|_| {
        format!("허브 주소가 없습니다. 앱에서 주소를 입력하거나 {URL_ENV}을 설정하세요")
    })?;
    let url = parse_server_url(&value).map_err(|e| format!("{URL_ENV}: {e}"))?;
    Client::new(url.as_str()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(args: &[&str]) -> Vec<OsString> {
        args.iter().map(OsString::from).collect()
    }

    #[test]
    fn 경로만_넘기면_gui다() {
        assert_eq!(parse_args(&os(&["Cargo.toml"])), Request::Gui);
        assert_eq!(parse_args(&os(&[])), Request::Gui);
    }

    #[test]
    fn share_플래그가_있어야_공유한다() {
        assert!(matches!(
            parse_args(&os(&["--share", "Cargo.toml"])),
            Request::Share(p) if p.len() == 1
        ));
    }

    #[test]
    fn share인데_파일이_없거나_존재하지_않으면_거부한다() {
        assert!(matches!(parse_args(&os(&["--share"])), Request::Invalid(_)));
        assert!(matches!(
            parse_args(&os(&["--share", "Cargo.toml", "없는-파일"])),
            Request::Invalid(_)
        ));
    }
}

//! 파일 경로 인자로 실행했을 때의 백그라운드 업로드(`share`) 모드.
//!
//! 창과 트레이를 만들지 않고 허브에 파일을 올린 뒤 OS 알림만 띄우고 끝난다.
//! 허브 주소는 앱 설정 파일에서 읽고, 없으면 `VECTIO_URL`을 쓴다.

use std::{env, ffi::OsString};

use vectio_cli::cli::share;
use vectio_core::client::Client;

use crate::settings::{FILE_NAME, Settings, config_dir};

/// 인자가 모두 존재하는 경로이면 업로드하고 종료 코드를 돌려준다. 아니면 `None`(GUI를 띄운다).
pub fn run_if_requested() -> Option<i32> {
    let args: Vec<OsString> = env::args_os().skip(1).collect();
    let paths = share::bare_paths(&args)?;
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
        (None, None) => Client::from_env().map_err(|e| e.to_string()),
    }
}

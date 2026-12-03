//! `share` 명령: 화면 없이 파일을 올리고 OS 알림으로만 결과를 알린다.
//!
//! 탐색기 보내기·Finder 빠른 동작처럼 셸이 파일 경로를 인자로 넘겨 실행하는 용도다.
//! 결과는 알림으로 보여 주므로 터미널을 볼 수 없어도 성공·실패를 알 수 있다.

use std::{
    ffi::OsString,
    io::{self, Write},
    path::PathBuf,
    process::{Command, Stdio},
};

use clap::Args;

use vectio_core::{client::Client, names::display_safe};

use super::{CliError, push};

const TITLE: &str = "Vectio";

#[derive(Debug, Args)]
pub struct ShareArgs {
    /// 올릴 파일. 여러 개를 줄 수 있다
    #[arg(value_name = "파일", required = true, num_args = 1..)]
    paths: Vec<PathBuf>,
}

/// `VECTIO_URL`의 허브에 파일을 올리고 결과를 알림으로 띄운다.
pub async fn run(args: ShareArgs) -> Result<(), CliError> {
    match Client::from_env() {
        Ok(client) => upload(&args.paths, &client).await,
        Err(e) => {
            notify(&format!("{TITLE} 업로드 실패"), &e.to_string());
            Err(e.into())
        }
    }
}

/// 파일을 차례로 올리고 요약을 알림으로 띄운다. 하나라도 실패하면 오류다.
///
/// 데스크톱 앱처럼 허브 주소를 다른 곳에서 읽는 호출자가 쓰도록 공개한다.
pub async fn upload(paths: &[PathBuf], client: &Client) -> Result<(), CliError> {
    let total = paths.len();
    let mut sent = Vec::new();
    let mut failures = Vec::new();
    for path in paths {
        match push::push_file(path, client).await {
            Ok(item) => sent.push(push::report(&item)),
            Err(e) => failures.push(e.to_string()),
        }
    }
    if failures.is_empty() {
        let body = if total == 1 {
            sent.remove(0)
        } else {
            format!("파일 {total}개를 보냈습니다")
        };
        notify(&format!("{TITLE}로 공유했습니다"), &body);
        return Ok(());
    }
    let message = failures.join("\n");
    notify(
        &format!("{TITLE} 업로드 실패 ({}/{total})", failures.len()),
        &message,
    );
    Err(CliError::Runtime(message))
}

/// 첫 인자가 서브커맨드가 아니고 모든 인자가 존재하는 경로이면 `share`로 본다.
pub fn from_bare_paths(args: &[OsString]) -> Option<ShareArgs> {
    bare_paths(args).map(|paths| ShareArgs { paths })
}

/// [`from_bare_paths`]와 같은 판정으로 경로 목록만 돌려준다.
pub fn bare_paths(args: &[OsString]) -> Option<Vec<PathBuf>> {
    const RESERVED: [&str; 5] = ["serve", "push", "pull", "list", "share"];
    let first = args.first()?;
    let text = first.to_string_lossy();
    if text.starts_with('-') || RESERVED.contains(&text.as_ref()) || text == "help" {
        return None;
    }
    let paths: Vec<PathBuf> = args.iter().map(PathBuf::from).collect();
    paths.iter().all(|p| p.exists()).then_some(paths)
}

/// 알림을 띄운다. 알림이 안 떠도 업로드 결과는 바뀌지 않으므로 실패는 `stderr`에만 남긴다.
pub fn notify(title: &str, body: &str) {
    // 자동 검증처럼 알림이 필요 없는 실행을 위한 끔 스위치
    if std::env::var_os("VECTIO_NO_NOTIFY").is_some() {
        return;
    }
    let title = display_safe(title);
    let body = display_safe(body);
    if let Err(e) = send(&title, &body) {
        let _ = writeln!(io::stderr(), "알림을 띄우지 못했습니다: {e}");
    }
}

#[cfg(target_os = "macos")]
fn send(title: &str, body: &str) -> io::Result<()> {
    // 값은 스크립트에 끼워 넣지 않고 인자로 넘겨 따옴표 주입을 막는다
    run_quiet(Command::new("osascript").args([
        "-e",
        "on run argv",
        "-e",
        "display notification (item 1 of argv) with title (item 2 of argv)",
        "-e",
        "end run",
        "--",
        body,
        title,
    ]))
}

#[cfg(windows)]
fn send(title: &str, body: &str) -> io::Result<()> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    // 값은 환경변수로 넘겨 스크립트에 끼워 넣지 않는다
    const SCRIPT: &str = "\
[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType=WindowsRuntime] | Out-Null;\
$x=[Windows.UI.Notifications.ToastNotificationManager]::GetTemplateContent('ToastText02');\
$t=$x.GetElementsByTagName('text');\
$t.Item(0).AppendChild($x.CreateTextNode($env:VECTIO_TITLE)) | Out-Null;\
$t.Item(1).AppendChild($x.CreateTextNode($env:VECTIO_BODY)) | Out-Null;\
[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('Vectio').Show([Windows.UI.Notifications.ToastNotification]::new($x))";
    run_quiet(
        Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-Command",
                SCRIPT,
            ])
            .env("VECTIO_TITLE", title)
            .env("VECTIO_BODY", body)
            .creation_flags(CREATE_NO_WINDOW),
    )
}

#[cfg(not(any(target_os = "macos", windows)))]
fn send(title: &str, body: &str) -> io::Result<()> {
    run_quiet(Command::new("notify-send").args(["--", title, body]))
}

fn run_quiet(command: &mut Command) -> io::Result<()> {
    let status = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    status
        .success()
        .then_some(())
        .ok_or_else(|| io::Error::other(format!("알림 명령이 {status}로 끝났습니다")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(args: &[&str]) -> Vec<OsString> {
        args.iter().map(OsString::from).collect()
    }

    #[test]
    fn 서브커맨드와_옵션은_공유로_보지_않는다() {
        assert!(from_bare_paths(&os(&["push", "Cargo.toml"])).is_none());
        assert!(from_bare_paths(&os(&["--help"])).is_none());
        assert!(from_bare_paths(&os(&[])).is_none());
    }

    #[test]
    fn 존재하는_경로만_공유로_본다() {
        assert!(from_bare_paths(&os(&["Cargo.toml"])).is_some());
        assert!(from_bare_paths(&os(&["Cargo.toml", "없는-파일"])).is_none());
    }
}

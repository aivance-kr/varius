//! 원본을 파일로 원자적으로 저장한다.

use std::{
    io::{self, ErrorKind},
    path::{Path, PathBuf},
};

use reqwest::Response;
use tempfile::{NamedTempFile, TempPath};
use tokio::{fs::File, io::AsyncWriteExt, task::spawn_blocking};

use vectio_core::{client::cause, names::display_safe};

use super::{CliError, shutdown};

/// 같은 디렉터리의 임시 파일에 받은 뒤 `dest`로 옮긴다. 실패하거나 종료 신호를 받으면 `dest`를 바꾸지 않는다.
///
/// `force`가 아니면 이미 있는 이름에 저장하지 않는다.
pub async fn save(resp: Response, dest: &Path, force: bool) -> Result<(), CliError> {
    // 임시 파일이 생긴 뒤에 온 신호를 놓치지 않도록 먼저 등록한다
    let interrupted = shutdown::signal()
        .map_err(|e| CliError::Runtime(format!("종료 신호를 등록하지 못했습니다: {e}")))?;
    let path = dest.to_path_buf();
    let (file, temp) = blocking(move || {
        create(&path, force)
            .map(NamedTempFile::into_parts)
            .map_err(|e| save_failed(&path, &e))
    })
    .await?;
    let received = tokio::select! {
        received = receive(resp, File::from_std(file), dest) => received,
        () = interrupted => Err(CliError::Runtime("내려받기를 중단했습니다".to_string())),
    };
    let path = dest.to_path_buf();
    // 실패했으면 여기서 temp가 드롭되어 임시 파일이 지워진다
    blocking(move || {
        received?;
        persist(temp, &path, force).map_err(|e| save_failed(&path, &e))
    })
    .await
}

/// 본문을 다 쓰고 파일을 닫는다. Windows에서는 열린 파일을 옮기지 못할 수 있다.
async fn receive(mut resp: Response, mut file: File, dest: &Path) -> Result<(), CliError> {
    while let Some(chunk) = resp.chunk().await.map_err(|e| transfer_failed(&e))? {
        let written = file.write_all(&chunk).await;
        written.map_err(|e| save_failed(dest, &e))?;
    }
    file.flush().await.map_err(|e| save_failed(dest, &e))?;
    let file = file.into_std().await;
    blocking(move || {
        drop(file);
        Ok(())
    })
    .await
}

/// `dest`에 저장할 수 있는지 확인하고 옆에 임시 파일을 만든다.
fn create(dest: &Path, force: bool) -> io::Result<NamedTempFile> {
    // 다 받은 뒤에야 실패하지 않도록 먼저 확인한다. 그사이에 생긴 파일은 옮길 때 막는다
    match dest.symlink_metadata() {
        Ok(_) if !force => return Err(ErrorKind::AlreadyExists.into()),
        Ok(metadata) if !metadata.is_file() && !metadata.is_symlink() => {
            return Err(io::Error::other("일반 파일이 아닙니다"));
        }
        Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
        Ok(_) | Err(_) => {}
    }
    let dir = match dest.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir,
        Some(_) | None => Path::new("."),
    };
    let mut builder = tempfile::Builder::new();
    builder.prefix(".vectio-");
    #[cfg(unix)]
    let permissions = std::os::unix::fs::PermissionsExt::from_mode(0o666);
    #[cfg(unix)]
    builder.permissions(permissions);
    builder.tempfile_in(dir)
}

fn persist(temp: TempPath, dest: &Path, force: bool) -> io::Result<()> {
    let persisted = if force {
        temp.persist(dest)
    } else {
        temp.persist_noclobber(dest)
    };
    persisted.map_err(|e| e.error)
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, CliError> + Send + 'static,
) -> Result<T, CliError> {
    spawn_blocking(f)
        .await
        .map_err(|e| CliError::Runtime(format!("파일 작업이 중단되었습니다: {e}")))?
}

fn save_failed(dest: &Path, e: &io::Error) -> CliError {
    let path = display_safe(&dest.to_string_lossy());
    CliError::Runtime(if e.kind() == ErrorKind::AlreadyExists {
        format!("이미 있습니다: {path}. 덮어쓰려면 --force를 쓰세요")
    } else {
        format!("저장하지 못했습니다: {path}: {e}")
    })
}

/// 원본을 받는 도중의 통신 오류.
pub(super) fn transfer_failed(e: &reqwest::Error) -> CliError {
    CliError::Runtime(format!("내려받지 못했습니다: {}", cause(e)))
}

/// 저장할 경로. `output`이 기존 디렉터리면 그 안의 `name`이다.
pub(super) async fn destination(output: Option<PathBuf>, name: &str) -> Result<PathBuf, CliError> {
    let Some(output) = output else {
        return Ok(PathBuf::from(name));
    };
    if tokio::fs::metadata(&output).await.is_ok_and(|m| m.is_dir()) {
        return Ok(output.join(name));
    }
    // 끝의 구분자는 디렉터리를 뜻하는데 Path는 이를 무시한다
    let text = output.to_string_lossy();
    if text.ends_with(std::path::is_separator) {
        return Err(CliError::Runtime(format!(
            "디렉터리가 없습니다: '{}'",
            display_safe(&text)
        )));
    }
    Ok(output)
}

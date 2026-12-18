//! macOS 연동: 앱을 실행할 때마다 CLI 경로와 Finder 빠른 동작을 등록한다.
//!
//! 앱 번들(`Vectio.app/Contents/MacOS/`)에는 CLI(`vectio`)가 함께 들어 있다. 앱을 한 번 실행하면
//! - `~/.local/bin/vectio` 심볼릭 링크를 만들고, 그 폴더가 셸 PATH에 없으면 `~/.zprofile`에 추가한다.
//! - Finder 우클릭 > 빠른 동작 > "Vectio로 공유"(`~/Library/Services`)를 앱의 `--share`로 연결한다.
//!
//! 매번 확인해 앱 위치가 바뀌어도 맞춰지고, 바뀐 것이 없으면 아무것도 쓰지 않는다.
//! Windows는 같은 일을 설치 파일(NSIS 훅, `windows/integrate.ps1`)이 한다.

use std::{
    env, fs,
    io::{self, ErrorKind, Write},
    os::unix::fs::symlink,
    path::{Path, PathBuf},
    process::Command,
};

/// 빠른 동작 이름(Finder 메뉴에 보이는 이름).
const QUICK_ACTION: &str = "Vectio로 공유";
/// `deploy/macos-quick-action.sh`도 같은 템플릿을 쓴다.
const INFO_TEMPLATE: &str = include_str!("../macos/Info.plist.in");
const WORKFLOW_TEMPLATE: &str = include_str!("../macos/document.wflow.in");
/// 셸 설정 파일에 덧붙이는 줄의 표시.
const PATH_MARK: &str = "# Vectio 앱이 추가: vectio CLI 경로";
/// 이미 PATH에 `~/.local/bin`을 넣었는지 볼 셸 설정 파일.
const SHELL_FILES: [&str; 5] = [
    ".zprofile",
    ".zshrc",
    ".zshenv",
    ".bash_profile",
    ".profile",
];

/// 백그라운드 스레드에서 연동을 확인한다. 실패해도 앱 동작에는 영향이 없다.
pub fn spawn() {
    std::thread::spawn(|| {
        if let Err(e) = run() {
            eprintln!("macOS 연동을 등록하지 못했습니다: {e}");
        }
    });
}

fn run() -> io::Result<()> {
    let exe = env::current_exe()?;
    // `cargo run`처럼 번들 밖에서 실행하면 등록하지 않는다
    if !exe.to_string_lossy().contains(".app/Contents/MacOS/") {
        return Ok(());
    }
    let home = env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::other("HOME이 없습니다"))?;
    let mut errors = Vec::new();
    if let Some(cli) = exe.parent().map(|dir| dir.join("vectio"))
        && cli.is_file()
    {
        if let Err(e) = link_cli(&home, &cli) {
            errors.push(format!("CLI 링크: {e}"));
        }
        if let Err(e) = ensure_path(&home) {
            errors.push(format!("PATH: {e}"));
        }
    }
    match install_quick_action(&home, &exe) {
        Ok(true) => refresh_services(),
        Ok(false) => {}
        Err(e) => errors.push(format!("빠른 동작: {e}")),
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(io::Error::other(errors.join(", ")))
    }
}

/// `~/.local/bin/vectio`가 `cli`를 가리키게 한다. 사용자가 둔 일반 파일은 덮어쓰지 않는다.
fn link_cli(home: &Path, cli: &Path) -> io::Result<()> {
    let bin = home.join(".local/bin");
    let link = bin.join("vectio");
    match fs::symlink_metadata(&link) {
        Ok(meta) if meta.file_type().is_symlink() => {
            if fs::read_link(&link)? == cli {
                return Ok(());
            }
            fs::remove_file(&link)?;
        }
        Ok(_) => {
            return Err(io::Error::other(format!(
                "{}이 이미 있어 덮어쓰지 않습니다",
                link.display()
            )));
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    fs::create_dir_all(&bin)?;
    symlink(cli, &link)
}

/// 셸 설정 파일 어디에도 `.local/bin`이 없으면 `~/.zprofile`(bash면 `~/.bash_profile`)에 PATH를 추가한다.
fn ensure_path(home: &Path) -> io::Result<()> {
    for name in SHELL_FILES {
        match fs::read_to_string(home.join(name)) {
            Ok(text) if text.contains(".local/bin") => return Ok(()),
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    let bash = env::var("SHELL").is_ok_and(|shell| shell.ends_with("/bash"));
    let file = home.join(if bash { ".bash_profile" } else { ".zprofile" });
    let mut out = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)?;
    writeln!(out, "\n{PATH_MARK}\nexport PATH=\"$HOME/.local/bin:$PATH\"")
}

/// 빠른 동작을 앱의 `--share`로 연결한다. 파일을 새로 썼으면 `true`.
fn install_quick_action(home: &Path, exe: &Path) -> io::Result<bool> {
    let (info, workflow) = render_quick_action(exe)?;
    let dir = home
        .join("Library/Services")
        .join(format!("{QUICK_ACTION}.workflow"))
        .join("Contents");
    let mut changed = false;
    for (name, content) in [("Info.plist", info), ("document.wflow", workflow)] {
        let path = dir.join(name);
        if fs::read_to_string(&path).is_ok_and(|old| old == content) {
            continue;
        }
        fs::create_dir_all(&dir)?;
        fs::write(&path, content)?;
        changed = true;
    }
    Ok(changed)
}

/// 워크플로 파일 두 개(Info.plist, document.wflow)의 내용.
fn render_quick_action(exe: &Path) -> io::Result<(String, String)> {
    let exe = exe
        .to_str()
        .ok_or_else(|| io::Error::other("앱 경로가 UTF-8이 아닙니다"))?;
    // 셸 명령에 작은따옴표로 넣으므로 작은따옴표가 든 경로는 받지 않는다
    if exe.contains('\'') {
        return Err(io::Error::other(format!(
            "앱 경로에 작은따옴표가 있어 등록할 수 없습니다: {exe}"
        )));
    }
    let command = format!("exec '{exe}' --share \"$@\"");
    let command = command
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    Ok((
        INFO_TEMPLATE.replace("{{NAME}}", QUICK_ACTION),
        WORKFLOW_TEMPLATE.replace("{{COMMAND}}", &command),
    ))
}

/// 서비스 목록을 다시 읽게 한다. 실패해도 다음 로그인 때 반영되므로 무시한다.
fn refresh_services() {
    let _ = Command::new("/System/Library/CoreServices/pbs")
        .arg("-update")
        .status();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_링크는_한_번만_만들고_일반_파일은_둔다() {
        let home = tempfile::tempdir().unwrap();
        let cli = home.path().join("Vectio.app/Contents/MacOS/vectio");
        fs::create_dir_all(cli.parent().unwrap()).unwrap();
        fs::write(&cli, b"").unwrap();
        link_cli(home.path(), &cli).unwrap();
        link_cli(home.path(), &cli).unwrap();
        let link = home.path().join(".local/bin/vectio");
        assert_eq!(fs::read_link(&link).unwrap(), cli);

        // 앱 위치가 바뀌면 링크를 고친다
        let moved = home.path().join("moved/vectio");
        link_cli(home.path(), &moved).unwrap();
        assert_eq!(fs::read_link(&link).unwrap(), moved);

        fs::remove_file(&link).unwrap();
        fs::write(&link, b"user").unwrap();
        assert!(link_cli(home.path(), &cli).is_err());
        assert_eq!(fs::read(&link).unwrap(), b"user");
    }

    #[test]
    fn path는_없을_때만_한_번_추가한다() {
        let home = tempfile::tempdir().unwrap();
        ensure_path(home.path()).unwrap();
        ensure_path(home.path()).unwrap();
        let written: String = [".zprofile", ".bash_profile"]
            .iter()
            .filter_map(|name| fs::read_to_string(home.path().join(name)).ok())
            .collect();
        assert_eq!(written.matches(PATH_MARK).count(), 1);
        assert!(written.contains("export PATH=\"$HOME/.local/bin:$PATH\""));

        let other = tempfile::tempdir().unwrap();
        fs::write(
            other.path().join(".zshrc"),
            "export PATH=$HOME/.local/bin:$PATH\n",
        )
        .unwrap();
        ensure_path(other.path()).unwrap();
        assert!(!other.path().join(".zprofile").exists());
    }

    #[test]
    fn 빠른_동작은_앱_share로_연결하고_바뀔_때만_쓴다() {
        let home = tempfile::tempdir().unwrap();
        let exe = Path::new("/Applications/R&D <x>/Vectio.app/Contents/MacOS/vectio-app");
        assert!(install_quick_action(home.path(), exe).unwrap());
        assert!(!install_quick_action(home.path(), exe).unwrap());

        let dir = home
            .path()
            .join("Library/Services/Vectio로 공유.workflow/Contents");
        let workflow = fs::read_to_string(dir.join("document.wflow")).unwrap();
        assert!(workflow.contains(
            "<string>exec '/Applications/R&amp;D &lt;x&gt;/Vectio.app/Contents/MacOS/vectio-app' --share \"$@\"</string>"
        ));
        assert!(!workflow.contains("{{"));
        let info = fs::read_to_string(dir.join("Info.plist")).unwrap();
        assert!(info.contains("<string>Vectio로 공유</string>"));
        let lint = Command::new("plutil")
            .arg("-lint")
            .arg(dir.join("Info.plist"))
            .arg(dir.join("document.wflow"))
            .status()
            .unwrap();
        assert!(lint.success());

        assert!(render_quick_action(Path::new("/tmp/it's/vectio-app")).is_err());
    }
}

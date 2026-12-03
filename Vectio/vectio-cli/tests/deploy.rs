//! `deploy/` 셸 스크립트 검증. Tailscale·systemd 없이 가짜 `tailscale`과 가짜 바이너리로 돈다.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const SCRIPTS: [&str; 3] = ["install.sh", "serve.sh", "vectio.service.in"];
const ENV_KEYS: [&str; 6] = [
    "VECTIO_PORT",
    "VECTIO_TTL",
    "VECTIO_ALLOW_HOSTS",
    "VECTIO_LOOPBACK",
    "VECTIO_DATA_DIR",
    "VECTIO_BIN",
];

/// `deploy/`를 임시 디렉터리로 복사하고 가짜 실행 파일을 깔아 둔 작업 공간.
struct Fixture {
    dir: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let fixture = Fixture { dir };
        fixture.copy_deploy(&fixture.root());
        fixture.write_exe("fakebin/tailscale", "#!/bin/sh\necho 100.64.0.1\n");
        // 받은 인자를 한 줄씩 기록하는 가짜 vectio
        fixture.write_exe(
            "fake-vectio",
            &format!(
                "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\n",
                fixture.args_file().display()
            ),
        );
        fixture
    }

    /// 심볼릭 링크를 풀어 `pwd` 출력과 같은 경로를 돌려준다.
    fn root(&self) -> PathBuf {
        self.dir.path().canonicalize().unwrap()
    }

    fn deploy(&self) -> PathBuf {
        self.root().join("deploy")
    }

    fn args_file(&self) -> PathBuf {
        self.root().join("args.txt")
    }

    fn copy_deploy(&self, root: &Path) {
        // deploy/는 워크스페이스 루트에 있다
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../deploy");
        let dst = root.join("deploy");
        fs::create_dir_all(&dst).unwrap();
        for name in SCRIPTS {
            fs::copy(src.join(name), dst.join(name)).unwrap();
        }
    }

    fn write_exe(&self, rel: &str, body: &str) {
        let path = self.root().join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, body).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn command(&self, script: &str) -> Command {
        let path = format!(
            "{}:{}",
            self.root().join("fakebin").display(),
            std::env::var("PATH").unwrap()
        );
        let mut cmd = Command::new(self.deploy().join(script));
        cmd.env("PATH", path)
            .env("VECTIO_BIN", self.root().join("fake-vectio"));
        for key in ENV_KEYS.iter().filter(|key| **key != "VECTIO_BIN") {
            cmd.env_remove(key);
        }
        cmd
    }

    /// serve.sh를 돌리고 가짜 vectio가 받은 인자를 돌려준다. 실행되지 않았으면 None.
    fn serve(&self, envs: &[(&str, &str)]) -> (Output, Option<Vec<String>>) {
        let mut cmd = self.command("serve.sh");
        cmd.envs(envs.iter().copied());
        let output = cmd.output().unwrap();
        let args = fs::read_to_string(self.args_file())
            .ok()
            .map(|text| text.lines().map(str::to_string).collect());
        (output, args)
    }
}

fn host_name() -> String {
    let output = Command::new("hostname").output().unwrap();
    String::from_utf8(output.stdout).unwrap().trim().to_string()
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| item.to_string()).collect()
}

#[test]
fn 기본값으로_인자를_조립한다() {
    let fx = Fixture::new();
    let (output, args) = fx.serve(&[]);
    assert!(output.status.success(), "{output:?}");
    let data = fx.root().join("data");
    assert_eq!(
        args.unwrap(),
        strings(&[
            "serve",
            "--bind",
            "100.64.0.1:18080",
            "--ttl",
            "24h",
            "--allow-host",
            &host_name(),
            "--data-dir",
            data.to_str().unwrap(),
        ])
    );
}

#[test]
fn 루프백을_켜면_바인드가_하나_늘어난다() {
    let fx = Fixture::new();
    let (output, args) = fx.serve(&[("VECTIO_LOOPBACK", "1")]);
    assert!(output.status.success(), "{output:?}");
    let args = args.unwrap();
    assert_eq!(
        args[..5],
        strings(&[
            "serve",
            "--bind",
            "100.64.0.1:18080",
            "--bind",
            "127.0.0.1:18080"
        ])[..]
    );
}

#[test]
fn 허용_이름이_둘이면_allow_host가_두_번_나간다() {
    let fx = Fixture::new();
    let (output, args) = fx.serve(&[("VECTIO_ALLOW_HOSTS", "alpha  beta.ts.net")]);
    assert!(output.status.success(), "{output:?}");
    let args = args.unwrap();
    let hosts: Vec<&String> = args
        .iter()
        .zip(args.iter().skip(1))
        .filter(|(flag, _)| *flag == "--allow-host")
        .map(|(_, value)| value)
        .collect();
    assert_eq!(hosts, ["alpha", "beta.ts.net"]);
}

#[test]
fn 포트_ttl_데이터_경로를_바꿀_수_있다() {
    let fx = Fixture::new();
    let (output, args) = fx.serve(&[
        ("VECTIO_PORT", "9000"),
        ("VECTIO_TTL", "1h"),
        ("VECTIO_DATA_DIR", "store"),
    ]);
    assert!(output.status.success(), "{output:?}");
    let args = args.unwrap();
    let store = fx.root().join("store");
    assert_eq!(args[2], "100.64.0.1:9000");
    assert_eq!(args[4], "1h");
    assert_eq!(args.last().unwrap(), store.to_str().unwrap());
}

#[test]
fn vectio_env_파일을_읽는다() {
    let fx = Fixture::new();
    fs::write(
        fx.deploy().join("vectio.env"),
        "VECTIO_PORT=9100\nVECTIO_ALLOW_HOSTS=\"a b\"\n",
    )
    .unwrap();
    let (output, args) = fx.serve(&[]);
    assert!(output.status.success(), "{output:?}");
    let args = args.unwrap();
    assert_eq!(args[2], "100.64.0.1:9100");
    assert_eq!(args.iter().filter(|arg| *arg == "--allow-host").count(), 2);
}

#[test]
fn tailscale_ip가_실패하면_바이너리를_실행하지_않는다() {
    for body in ["#!/bin/sh\nexit 1\n", "#!/bin/sh\nexit 0\n"] {
        let fx = Fixture::new();
        fx.write_exe("fakebin/tailscale", body);
        let (output, args) = fx.serve(&[]);
        assert!(!output.status.success(), "{body:?}");
        assert!(args.is_none(), "{body:?}");
    }
}

#[test]
fn 경로에_공백이나_퍼센트가_있으면_렌더링이_실패한다() {
    for name in ["with space", "with%percent"] {
        let fx = Fixture::new();
        let root = fx.root().join(name);
        fx.copy_deploy(&root);
        let output = Command::new(root.join("deploy/install.sh"))
            .arg("--render")
            .output()
            .unwrap();
        assert!(!output.status.success(), "{name}: {output:?}");
        assert!(!root.join("deploy/vectio.service").exists(), "{name}");
    }
}

#[test]
fn 렌더링한_유닛에_필요한_항목이_있다() {
    let fx = Fixture::new();
    let output = fx.command("install.sh").arg("--render").output().unwrap();
    assert!(output.status.success(), "{output:?}");
    let unit = fs::read_to_string(fx.deploy().join("vectio.service")).unwrap();
    assert!(!unit.contains('@'), "{unit}");
    let user = Command::new("id").arg("-un").output().unwrap();
    let user = String::from_utf8(user.stdout).unwrap();
    let exec = format!("ExecStart={}/serve.sh", fx.deploy().display());
    let root = format!("WorkingDirectory={}", fx.root().display());
    for want in [
        format!("User={}", user.trim()),
        exec,
        root,
        "After=network-online.target tailscaled.service".to_string(),
        "Wants=network-online.target tailscaled.service".to_string(),
        "Restart=on-failure".to_string(),
        "RestartSec=5".to_string(),
        "UMask=0077".to_string(),
        "NoNewPrivileges=true".to_string(),
        "[Install]\nWantedBy=multi-user.target".to_string(),
        format!("ReadWritePaths={}/data", fx.root().display()),
    ]
    .into_iter()
    .chain(HARDENING.map(String::from))
    {
        assert!(unit.contains(&want), "누락: {want}\n{unit}");
    }
}

/// 유닛이 반드시 두는 격리 설정. `tailscale ip -4`가 tailscaled 유닉스 소켓을 써야 하므로
/// `AF_UNIX`를 막지 않는다.
const HARDENING: [&str; 12] = [
    "ProtectSystem=strict",
    "ProtectHome=read-only",
    "PrivateTmp=true",
    "PrivateDevices=true",
    "ProtectKernelTunables=true",
    "ProtectKernelModules=true",
    "ProtectKernelLogs=true",
    "ProtectControlGroups=true",
    "RestrictAddressFamilies=AF_INET AF_INET6 AF_UNIX",
    "RestrictNamespaces=true",
    "RestrictSUIDSGID=true",
    "LockPersonality=true",
];

/// 렌더링한 유닛의 `ReadWritePaths=` 값.
fn read_write_paths(fx: &Fixture) -> String {
    let unit = fs::read_to_string(fx.deploy().join("vectio.service")).unwrap();
    let line = unit.lines().find_map(|l| l.strip_prefix("ReadWritePaths="));
    line.expect("ReadWritePaths 없음").to_string()
}

#[test]
fn 데이터_디렉터리를_유닛에_쓰기_경로로_넣는다() {
    // vectio.env의 상대 경로는 Vectio 디렉터리 기준이다
    let fx = Fixture::new();
    fs::write(fx.deploy().join("vectio.env"), "VECTIO_DATA_DIR=store\n").unwrap();
    let output = fx.command("install.sh").arg("--render").output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        read_write_paths(&fx),
        format!("{}/store", fx.root().display())
    );

    // 절대 경로는 그대로 쓴다
    let fx = Fixture::new();
    let abs = fx.root().join("abs-data");
    let mut cmd = fx.command("install.sh");
    cmd.arg("--render").env("VECTIO_DATA_DIR", &abs);
    assert!(cmd.output().unwrap().status.success());
    assert_eq!(read_write_paths(&fx), abs.display().to_string());
}

#[test]
fn 데이터_디렉터리에_특수문자가_있으면_렌더링이_실패한다() {
    for value in ["with space", "with%percent", "a|b"] {
        let fx = Fixture::new();
        let mut cmd = fx.command("install.sh");
        cmd.arg("--render").env("VECTIO_DATA_DIR", value);
        let output = cmd.output().unwrap();
        assert!(!output.status.success(), "{value}: {output:?}");
        assert!(!fx.deploy().join("vectio.service").exists(), "{value}");
    }
}

#[test]
fn 설치하면_데이터_디렉터리를_만든다() {
    // 가짜 sudo로 systemctl 등록을 건너뛴다. ProtectSystem=strict에서는 쓰기 경로가 미리 있어야 한다
    let fx = Fixture::new();
    fx.write_exe("fakebin/sudo", "#!/bin/sh\nexit 0\n");
    let output = fx.command("install.sh").output().unwrap();
    assert!(output.status.success(), "{output:?}");
    let data = fx.root().join("data");
    assert!(data.is_dir());
    let mode = fs::metadata(&data).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700);
}

#[test]
fn 바이너리가_없으면_빌드를_안내하고_중단한다() {
    let fx = Fixture::new();
    let mut cmd = fx.command("install.sh");
    cmd.env("VECTIO_BIN", fx.root().join("missing"));
    let output = cmd.output().unwrap();
    assert!(!output.status.success(), "{output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("cargo build --release"), "{stderr}");
}

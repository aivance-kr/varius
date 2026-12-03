//! 명령행 인자와 명령 분기.

pub mod clipboard;
pub mod download;
mod list;
mod pull;
mod push;
pub mod share;

use std::{
    fmt,
    io::{self, Write},
    net::SocketAddr,
    path::PathBuf,
    process::ExitCode,
    time::Duration,
};

use clap::{Args, Parser, Subcommand};

use vectio_core::{
    client::Client,
    units::{DEFAULT_MAX_FILE, DEFAULT_MAX_TEXT, DEFAULT_MAX_TOTAL, parse_size, parse_ttl},
};

use crate::server::{ServeError, Server, ServerConfig, addr::validate_bind, store::Limits};

/// 업로드 데이터가 오지 않을 때 기다리는 시간.
const UPLOAD_IDLE: Duration = Duration::from_secs(60);

const EXIT_RUNTIME: u8 = 1;
const EXIT_USAGE: u8 = 2;

/// 명령 오류. 메시지는 `stderr`에 출력한다.
#[derive(Debug)]
pub enum CliError {
    /// 실행 오류(종료 코드 1).
    Runtime(String),
    /// 사용법 오류(종료 코드 2).
    Usage(String),
}

impl CliError {
    fn exit_code(&self) -> ExitCode {
        match self {
            Self::Runtime(_) => ExitCode::from(EXIT_RUNTIME),
            Self::Usage(_) => ExitCode::from(EXIT_USAGE),
        }
    }
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Runtime(message) | Self::Usage(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for CliError {}

/// 라이브러리 오류는 모두 실행 오류다.
impl From<vectio_core::Error> for CliError {
    fn from(e: vectio_core::Error) -> Self {
        Self::Runtime(e.into_message())
    }
}

impl From<ServeError> for CliError {
    fn from(e: ServeError) -> Self {
        match e {
            ServeError::Address(message) => Self::Usage(message),
            ServeError::Bind(..) | ServeError::Store(_) | ServeError::Stopped => {
                Self::Runtime(e.to_string())
            }
        }
    }
}

/// Tailscale 내부망 파일·클립보드 공유 허브
#[derive(Debug, Parser)]
#[command(name = "vectio", version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// 허브 서버를 실행한다
    Serve(ServeArgs),
    /// 텍스트나 파일을 허브에 올린다
    Push(push::PushArgs),
    /// 최신 텍스트를 출력하거나 파일을 내려받는다
    Pull(pull::PullArgs),
    /// 항목 목록을 최신순으로 출력한다
    List(list::ListArgs),
    /// 파일을 화면 없이 올리고 OS 알림으로 알린다 (`vectio <파일>`도 같다)
    Share(share::ShareArgs),
}

#[derive(Debug, Args)]
struct ServeArgs {
    /// 열 주소. 루프백과 Tailscale 주소만 허용하며 여러 번 지정할 수 있다
    #[arg(long, value_name = "주소:포트", required = true, value_parser = parse_bind)]
    bind: Vec<SocketAddr>,
    /// 항목 만료 시간(s/m/h/d)
    #[arg(long, value_name = "기간", default_value = "24h", value_parser = parse_ttl)]
    ttl: Duration,
    /// Host 헤더로 허용할 이름. 여러 번 지정할 수 있다
    #[arg(long = "allow-host", value_name = "이름")]
    allow_hosts: Vec<String>,
    /// 저장 디렉터리
    #[arg(long, value_name = "경로", default_value = "./data")]
    data_dir: PathBuf,
    /// 파일·이미지 하나의 최대 크기 [기본값: 1GB]
    #[arg(long, value_name = "크기", value_parser = parse_size)]
    max_file: Option<u64>,
    /// 텍스트 하나의 최대 크기 [기본값: 1MB]
    #[arg(long, value_name = "크기", value_parser = parse_size)]
    max_text: Option<u64>,
    /// 전체 최대 크기 [기본값: 10GB]
    #[arg(long, value_name = "크기", value_parser = parse_size)]
    max_total: Option<u64>,
}

impl From<ServeArgs> for ServerConfig {
    fn from(args: ServeArgs) -> Self {
        Self {
            binds: args.bind,
            allow_hosts: args.allow_hosts,
            data_dir: args.data_dir,
            ttl: args.ttl,
            limits: Limits {
                max_file: args.max_file.unwrap_or(DEFAULT_MAX_FILE),
                max_text: args.max_text.unwrap_or(DEFAULT_MAX_TEXT),
                max_total: args.max_total.unwrap_or(DEFAULT_MAX_TOTAL),
            },
            idle: UPLOAD_IDLE,
        }
    }
}

/// 명령행을 해석해 실행하고 종료 코드를 돌려준다.
pub async fn run() -> ExitCode {
    // 셸이 파일 경로만 넘겨 실행한 경우(`vectio <파일>`)는 `share`로 처리한다
    let raw: Vec<_> = std::env::args_os().skip(1).collect();
    let parsed = match share::from_bare_paths(&raw) {
        Some(args) => Ok(Cli {
            command: Command::Share(args),
        }),
        None => Cli::try_parse(),
    };
    let cli = match parsed {
        Ok(cli) => cli,
        Err(e) => {
            // 도움말·버전은 오류가 아니며 stdout에 출력된다
            let _ = e.print();
            return if e.use_stderr() {
                ExitCode::from(EXIT_USAGE)
            } else {
                ExitCode::SUCCESS
            };
        }
    };
    let result = match cli.command {
        Command::Serve(args) => serve(args).await,
        Command::Push(args) => match Client::from_env() {
            Ok(client) => push::run(args, &client).await,
            Err(e) => Err(e.into()),
        },
        Command::Pull(args) => match Client::from_env() {
            Ok(client) => pull::run(args, &client).await,
            Err(e) => Err(e.into()),
        },
        Command::List(args) => match Client::from_env() {
            Ok(client) => list::run(args, &client).await,
            Err(e) => Err(e.into()),
        },
        Command::Share(args) => share::run(args).await,
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let _ = writeln!(io::stderr(), "오류: {e}");
            e.exit_code()
        }
    }
}

async fn serve(args: ServeArgs) -> Result<(), CliError> {
    // 주소를 알린 직후의 신호도 놓치지 않도록 먼저 등록한다
    let shutdown = shutdown::signal()
        .map_err(|e| CliError::Runtime(format!("종료 신호를 등록하지 못했습니다: {e}")))?;
    let server = Server::bind(args.into()).await?;
    for addr in server.addrs() {
        // 표준 출력이 닫혀도 서버는 계속한다
        let _ = writeln!(io::stdout(), "수신 중: http://{addr}");
    }
    server.run(shutdown).await?;
    Ok(())
}

fn parse_bind(s: &str) -> Result<SocketAddr, String> {
    let addr = s
        .parse()
        .map_err(|_| "IP 주소와 포트가 필요합니다 (예: 100.64.0.1:18080)".to_string())?;
    validate_bind(addr)?;
    Ok(addr)
}

/// OS별 종료 신호.
mod shutdown {
    use std::io;

    /// 신호를 등록한다. 반환된 퓨처는 `SIGTERM`이나 `Ctrl+C`를 받으면 끝난다.
    #[cfg(unix)]
    pub fn signal() -> io::Result<impl Future<Output = ()> + Send + 'static> {
        use tokio::signal::unix::{SignalKind, signal};
        let mut terminate = signal(SignalKind::terminate())?;
        let mut interrupt = signal(SignalKind::interrupt())?;
        Ok(async move {
            tokio::select! {
                _ = terminate.recv() => {}
                _ = interrupt.recv() => {}
            }
        })
    }

    /// 신호를 등록한다. 반환된 퓨처는 `Ctrl+C`를 받으면 끝난다.
    #[cfg(windows)]
    pub fn signal() -> io::Result<impl Future<Output = ()> + Send + 'static> {
        let mut interrupt = tokio::signal::windows::ctrl_c()?;
        Ok(async move {
            interrupt.recv().await;
        })
    }
}

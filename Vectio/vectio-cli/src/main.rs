use std::process::ExitCode;

#[tokio::main]
async fn main() -> ExitCode {
    vectio_cli::cli::run().await
}

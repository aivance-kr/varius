use std::process::ExitCode;

#[tokio::main]
async fn main() -> ExitCode {
    vectio::cli::run().await
}

//! `serve` 명령: 실제 바이너리의 기동, 종료, 사용법 오류.

mod common;

use std::{net::TcpListener, path::Path, process::Output, time::Duration};

use tokio::{process::Command, time::timeout};

/// 바이너리를 실행할 명령. 결과를 기다리지 않고 버리면 프로세스를 끝낸다.
fn serve(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_vectio"));
    command
        .arg("serve")
        .args(args)
        .current_dir(dir)
        .kill_on_drop(true);
    command
}

/// 스스로 끝나야 하는 실행의 결과.
async fn output(dir: &Path, args: &[&str]) -> Output {
    timeout(Duration::from_secs(10), serve(dir, args).output())
        .await
        .expect("프로세스가 끝나지 않음")
        .unwrap()
}

#[cfg(unix)]
#[tokio::test]
async fn serve_기동() {
    use std::process::Stdio;

    use common::{client, item};
    use reqwest::multipart::{Form, Part};
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};

    for signal in ["-TERM", "-INT"] {
        let dir = tempfile::tempdir().unwrap();
        let mut child = serve(dir.path(), &["--bind", "127.0.0.1:0"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdout = BufReader::new(child.stdout.take().unwrap());
        let mut stderr = child.stderr.take().unwrap();
        let mut line = String::new();
        let read = stdout.read_line(&mut line);
        timeout(Duration::from_secs(10), read)
            .await
            .expect("주소를 출력하지 않음")
            .unwrap();
        let (_, url) = line.trim_end().split_once("http://").expect("주소 없음");
        assert!(url.starts_with("127.0.0.1:") && !url.ends_with(":0"));

        let form = Form::new()
            .text("kind", "file")
            .text("name", "비밀이름.txt")
            .part("content", Part::bytes(b"secret-content".to_vec()));
        let request = client().post(format!("http://{url}/api/v1/items"));
        let uploaded = item(request.multipart(form).send().await.unwrap()).await;
        // 저장 디렉터리의 기본값은 작업 디렉터리의 data다
        assert!(dir.path().join("data/items").join(&uploaded.id).is_dir());
        // 열린 SSE가 종료를 막지 않아야 한다
        let events = client().get(format!("http://{url}/api/v1/events"));
        let _events = events.send().await.unwrap();

        let pid = child.id().unwrap().to_string();
        let killed = Command::new("kill").args([signal, &pid]).status().await;
        assert!(killed.unwrap().success());
        let status = timeout(Duration::from_secs(5), child.wait())
            .await
            .expect("신호에 끝나지 않음")
            .unwrap();
        assert_eq!(status.code(), Some(0), "{signal}");

        let mut log = String::new();
        stdout.read_to_string(&mut log).await.unwrap();
        stderr.read_to_string(&mut log).await.unwrap();
        assert!(log.contains(&uploaded.id), "{log}");
        assert!(
            !log.contains("비밀이름") && !log.contains("secret"),
            "{log}"
        );
        assert!(!log.contains("http://"), "주소는 한 줄만 출력한다: {log}");
    }
}

#[tokio::test]
async fn serve_사용법() {
    let dir = tempfile::tempdir().unwrap();
    let bind = ["--bind", "127.0.0.1:0"];
    let cases: [&[&str]; 8] = [
        &[],
        &["--bind", "0.0.0.0:8080"],
        &["--bind", "127.0.0.1"],
        &[bind[0], bind[1], "--bind", "192.168.0.1:8080"],
        &[bind[0], bind[1], "--ttl", "0s"],
        &[bind[0], bind[1], "--max-file", "abc"],
        &[bind[0], bind[1], "--max-text", "0"],
        &[bind[0], bind[1], "--max-total", ""],
    ];
    for args in cases {
        let output = output(dir.path(), args).await;
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        assert!(!output.stderr.is_empty(), "{args:?}");
    }
    // 잘못된 사용법으로는 저장 디렉터리를 만들지 않는다
    assert!(!dir.path().join("data").exists());
}

#[tokio::test]
async fn serve_바인딩_실패() {
    let dir = tempfile::tempdir().unwrap();
    let used = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = used.local_addr().unwrap().to_string();
    // 열린 주소가 있어도 하나가 실패하면 전체를 끝낸다
    let output = output(dir.path(), &["--bind", "127.0.0.1:0", "--bind", &addr]).await;
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8(output.stderr).unwrap().contains(&addr));
}

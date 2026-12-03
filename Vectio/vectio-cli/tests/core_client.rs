//! `vectio_core::client`의 삭제·SSE 구독을 실제 서버에 대고 확인한다.

mod common;

use std::time::Duration;

use common::TestServer;
use futures_util::StreamExt;
use tokio::time::timeout;
use vectio_core::client::{Client, Event};

const WAIT: Duration = Duration::from_secs(5);

#[tokio::test]
async fn 구독하면_추가와_삭제를_받는다() {
    let server = TestServer::start().await;
    let client = Client::new(&server.url).unwrap();
    let mut events = Box::pin(client.subscribe().await.unwrap());

    let item = client
        .upload("text", None, "알림".into(), None)
        .await
        .unwrap();
    let added = timeout(WAIT, events.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(added, Event::Added(item.clone()));

    client.delete(&item.id).await.unwrap();
    let removed = timeout(WAIT, events.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(
        removed,
        Event::Removed {
            id: item.id.clone()
        }
    );
    assert!(client.list(&[], None, 10).await.unwrap().is_empty());
}

#[tokio::test]
async fn 없는_항목_삭제는_오류() {
    let server = TestServer::start().await;
    let client = Client::new(&server.url).unwrap();
    let error = client
        .delete("01890a5d-ac96-774b-bcce-b302099a8057")
        .await
        .unwrap_err();
    assert!(!error.message().is_empty());
}

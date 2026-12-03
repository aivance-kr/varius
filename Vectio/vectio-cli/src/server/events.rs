//! 목록 변경을 알리는 SSE.

use std::{pin::Pin, time::Duration};

use axum::{
    Error,
    extract::State,
    http::StatusCode,
    response::{
        Sse,
        sse::{self, KeepAlive},
    },
};
use futures_util::{Stream, StreamExt, stream};
use serde_json::json;
use tokio::sync::broadcast::{Receiver, error::RecvError};

use super::{AppState, closed, error::ApiError, store::Event};

const KEEP_ALIVE: Duration = Duration::from_secs(15);

/// `GET /api/v1/events`. 종료가 시작되면 스트림을 끝낸다.
/// 구독 자리가 없으면 503으로 거부한다.
pub(super) async fn events(
    State(state): State<AppState>,
) -> Result<Sse<impl Stream<Item = Result<sse::Event, Error>>>, ApiError> {
    let Ok(permit) = state.subscribers.try_acquire_owned() else {
        return Err(ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "TOO_MANY_SUBSCRIBERS",
            "동시 구독 수가 상한에 도달했습니다",
        ));
    };
    let changes = changes(state.store.subscribe(), closed(state.closing));
    // 스트림이 버려질 때 자리를 돌려주도록 허가를 스트림에 묶는다
    let changes = changes.map(move |event| {
        let _held = &permit;
        event
    });
    Ok(Sse::new(changes).keep_alive(KeepAlive::new().interval(KEEP_ALIVE)))
}

/// 저장소 알림을 SSE 이벤트로 바꾼다. 밀려서 놓친 알림이 있으면 `resync`를 보낸다.
fn changes(
    receiver: Receiver<Event>,
    closed: impl Future<Output = ()> + Send + 'static,
) -> impl Stream<Item = Result<sse::Event, Error>> {
    let closed: Pin<Box<dyn Future<Output = ()> + Send>> = Box::pin(closed);
    stream::unfold((receiver, closed), |(mut receiver, mut closed)| async {
        let received = tokio::select! {
            // 알림이 계속 쌓여도 종료가 늦어지지 않게 먼저 확인한다
            biased;
            () = &mut closed => return None,
            received = receiver.recv() => received,
        };
        let event = match received {
            Ok(event) => to_sse(&event),
            Err(RecvError::Lagged(_)) => Ok(sse::Event::default().event("resync").data("{}")),
            Err(RecvError::Closed) => return None,
        };
        Some((event, (receiver, closed)))
    })
}

fn to_sse(event: &Event) -> Result<sse::Event, Error> {
    match event {
        Event::Added(item) => sse::Event::default().event("added").json_data(item),
        Event::Removed(id) => sse::Event::default()
            .event("removed")
            .json_data(json!({"id": id})),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::response::IntoResponse;
    use futures_util::StreamExt;
    use std::future::pending;
    use tokio::sync::broadcast;

    /// 스트림이 내보내는 다음 원시 SSE 이벤트.
    async fn texts<const N: usize>(receiver: Receiver<Event>) -> [String; N] {
        let response = Sse::new(changes(receiver, pending())).into_response();
        let mut body = response.into_body().into_data_stream();
        let mut texts = [const { String::new() }; N];
        for text in &mut texts {
            let chunk = body.next().await.unwrap().unwrap();
            *text = String::from_utf8(chunk.to_vec()).unwrap();
        }
        texts
    }

    #[tokio::test]
    async fn 밀리면_resync() {
        let sender = broadcast::Sender::new(256);
        let receiver = sender.subscribe();
        for n in 0..300 {
            sender.send(Event::Removed(n.to_string())).unwrap();
        }
        // 놓친 뒤에도 스트림은 이어지고 남은 알림을 순서대로 보낸다
        let [first, second] = texts(receiver).await;
        assert_eq!(first, "event: resync\ndata: {}\n\n");
        assert_eq!(second, "event: removed\ndata: {\"id\":\"44\"}\n\n");
    }

    #[tokio::test]
    async fn 쌓인_알림이_있어도_종료가_먼저다() {
        let sender = broadcast::Sender::new(256);
        let receiver = sender.subscribe();
        sender.send(Event::Removed("a".to_string())).unwrap();
        let mut stream = std::pin::pin!(changes(receiver, async {}));
        assert!(stream.next().await.is_none());
    }
}

//! 업로드 스트림 수신: 상한·예약·유휴 검사와 UTF-8 증분 검사.

use std::{io, time::Duration};

use axum::body::Bytes;
use futures_util::{Stream, StreamExt, stream};
use tokio::io::{AsyncWriteExt, BufWriter};
use tokio_util::io::StreamReader;

use super::store::{Reservation, StoreError};

/// 보관하는 앞부분 길이. 미리보기 200자가 모두 4바이트 문자여도 담긴다.
const HEAD_LEN: usize = 800;
/// 디스크 쓰기 단위. 쓰기마다 블로킹 작업이 하나씩 생기므로 작은 청크를 모은다.
const WRITE_BUFFER: usize = 256 * 1024;

/// 수신 조건.
pub(super) struct Rules {
    pub max: u64,
    pub idle: Duration,
    pub text: bool,
}

/// 수신이 끝난 파일과 내용의 앞부분.
pub(super) struct Received {
    pub file: tokio::fs::File,
    pub head: Vec<u8>,
    pub size: u64,
}

/// `body`를 검사하면서 `file`에 쓴다. 받은 만큼 `reservation`을 늘린다.
pub(super) async fn receive<S>(
    body: S,
    file: tokio::fs::File,
    reservation: &mut Reservation,
    rules: Rules,
) -> Result<Received, StoreError>
where
    S: Stream<Item = io::Result<Bytes>> + Unpin + Send,
{
    let mut intake = Intake {
        body,
        reservation,
        max: rules.max,
        idle: rules.idle,
        utf8: rules.text.then(Utf8Check::default),
        head: Vec::with_capacity(HEAD_LEN),
        size: 0,
    };
    let mut writer = BufWriter::with_capacity(WRITE_BUFFER, file);
    {
        let chunks = stream::unfold(&mut intake, |intake| async move {
            let chunk = intake.next().await?;
            // `copy`를 통과한 뒤 `StoreError::from`이 다시 꺼낸다
            Some((chunk.map_err(io::Error::other), intake))
        });
        let chunks = std::pin::pin!(chunks);
        let mut reader = StreamReader::new(chunks);
        tokio::io::copy(&mut reader, &mut writer).await?;
    }
    writer.flush().await?;

    if intake.utf8.is_some_and(|utf8| !utf8.is_complete()) {
        return Err(StoreError::InvalidText);
    }
    Ok(Received {
        file: writer.into_inner(),
        head: intake.head,
        size: intake.size,
    })
}

/// 청크마다 검사를 수행하는 수신 상태.
struct Intake<'a, S> {
    body: S,
    reservation: &'a mut Reservation,
    max: u64,
    idle: Duration,
    utf8: Option<Utf8Check>,
    head: Vec<u8>,
    size: u64,
}

impl<S> Intake<'_, S>
where
    S: Stream<Item = io::Result<Bytes>> + Unpin,
{
    async fn next(&mut self) -> Option<Result<Bytes, StoreError>> {
        match tokio::time::timeout(self.idle, self.body.next()).await {
            Err(_) => Some(Err(StoreError::Idle)),
            Ok(None) => None,
            Ok(Some(Err(e))) => Some(Err(StoreError::Body(e))),
            Ok(Some(Ok(chunk))) => Some(self.check(&chunk).map(|()| chunk)),
        }
    }

    fn check(&mut self, chunk: &[u8]) -> Result<(), StoreError> {
        let len = chunk.len() as u64;
        let size = self.size.saturating_add(len);
        if size > self.max {
            return Err(StoreError::TooLarge);
        }
        self.reservation.grow(len)?;
        self.size = size;

        let room = HEAD_LEN.saturating_sub(self.head.len());
        self.head.extend(chunk.iter().take(room));
        if let Some(utf8) = &mut self.utf8
            && !utf8.push(chunk)
        {
            return Err(StoreError::InvalidText);
        }
        Ok(())
    }
}

/// 청크 경계에서 잘린 문자를 이어 붙이며 UTF-8을 검사한다.
#[derive(Default)]
struct Utf8Check {
    /// 아직 끝나지 않은 문자의 앞부분(최대 3바이트).
    pending: Vec<u8>,
}

impl Utf8Check {
    /// 다음 조각을 검사한다. 잘못된 바이트가 있으면 `false`다.
    fn push(&mut self, mut chunk: &[u8]) -> bool {
        while !self.pending.is_empty()
            && let [byte, rest @ ..] = chunk
        {
            self.pending.push(*byte);
            chunk = rest;
            match std::str::from_utf8(&self.pending) {
                Ok(_) => self.pending.clear(),
                Err(e) if e.error_len().is_none() => {}
                Err(_) => return false,
            }
        }
        match std::str::from_utf8(chunk) {
            Ok(_) => true,
            Err(e) if e.error_len().is_none() => {
                self.pending.extend(chunk.iter().skip(e.valid_up_to()));
                true
            }
            Err(_) => false,
        }
    }

    /// 잘린 문자 없이 끝났는지 확인한다.
    fn is_complete(&self) -> bool {
        self.pending.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `size`바이트씩 나눠 넣은 결과가 유효한 UTF-8인지 반환한다.
    fn valid(bytes: &[u8], size: usize) -> bool {
        let mut check = Utf8Check::default();
        bytes.chunks(size).all(|c| check.push(c)) && check.is_complete()
    }

    #[test]
    fn 청크_크기와_무관하게_표준_검사와_같다() {
        let cases: [&[u8]; 9] = [
            b"",
            "a한é🙂b".as_bytes(),
            &[0xff],
            &[0xed, 0x95],
            &[0xed, 0x95, b'a'],
            &[0xed, 0xa0, 0x80],
            &[0xc0, 0x80],
            &[0xf0, 0x9f, 0x99, b'a'],
            &[b'a', 0xf4, 0x90, 0x80, 0x80],
        ];
        for bytes in cases {
            for size in 1..=6 {
                assert_eq!(
                    valid(bytes, size),
                    std::str::from_utf8(bytes).is_ok(),
                    "{bytes:?} / {size}"
                );
            }
        }
    }

    #[test]
    fn 빈_조각은_상태를_바꾸지_않는다() {
        let mut check = Utf8Check::default();
        assert!(check.push(&[0xed]) && check.push(&[]) && check.push(&[0x95, 0x9c]));
        assert!(check.is_complete());
    }
}

//! Vectio 공용 라이브러리: 허브 API 클라이언트, 데이터 모델, OS 클립보드 처리.
//!
//! 서버·CLI 실행 파일(`vectio-cli`)과 다른 클라이언트가 함께 쓴다.

pub mod client;
pub mod clipboard;
mod error;
pub mod model;
pub mod names;
pub mod settings;
pub mod sniff;
pub mod units;

pub use error::Error;

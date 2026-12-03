//! 서버와 CLI가 함께 쓰는 JSON 타입.

use serde::{Deserialize, Serialize};

/// 항목 종류.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Text,
    Image,
    File,
}

/// 공유 항목 하나. 시각은 유닉스 밀리초다.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    /// 하이픈이 있는 소문자 UUID. 사전순이 곧 생성순이다.
    pub id: String,
    pub kind: Kind,
    pub name: Option<String>,
    pub size: u64,
    pub mime: String,
    pub preview: Option<String>,
    pub created_at: u64,
    pub expires_at: u64,
}

/// 항목 목록과 다음 쪽 커서.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ItemList {
    pub items: Vec<Item>,
    pub next_before: Option<String>,
}

/// 오류 응답 본문.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ErrorBody {
    pub error: ErrorDetail,
}

/// 오류 코드와 사람이 읽는 설명.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ErrorDetail {
    pub code: String,
    pub message: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item() -> Item {
        Item {
            id: "01890a5d-ac96-774b-bcce-b302099a8057".to_string(),
            kind: Kind::Image,
            name: None,
            size: 3,
            mime: "image/png".to_string(),
            preview: None,
            created_at: 1,
            expires_at: 2,
        }
    }

    #[test]
    fn 항목_직렬화() {
        let value = serde_json::to_value(item()).unwrap();
        assert_eq!(value["kind"], "image");
        // 없는 키를 조회해도 null이므로 키가 있는지도 확인한다
        assert_eq!(value.get("name"), Some(&serde_json::Value::Null));
    }

    #[test]
    fn 목록_왕복() {
        let list = ItemList {
            items: vec![item()],
            next_before: Some("x".to_string()),
        };
        let json = serde_json::to_string(&list).unwrap();
        assert_eq!(serde_json::from_str::<ItemList>(&json).unwrap(), list);
    }

    #[test]
    fn 오류_형식() {
        let body = ErrorBody {
            error: ErrorDetail {
                code: "NOT_FOUND".to_string(),
                message: "없음".to_string(),
            },
        };
        assert_eq!(
            serde_json::to_value(&body).unwrap(),
            serde_json::json!({"error": {"code": "NOT_FOUND", "message": "없음"}})
        );
    }
}

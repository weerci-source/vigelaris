use core_models::error::{CoreError, ErrorCode, ErrorSeverity};
use serde::Serialize;
use uuid::Uuid;

#[derive(Debug, Serialize)]
pub struct ApiError {
    pub key: &'static str,
    pub code: ErrorCode,
    pub severity: ErrorSeverity,
    pub args: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_id: Option<Uuid>,
}

impl From<&CoreError> for ApiError {
    fn from(error: &CoreError) -> Self {
        Self {
            key: error.key(),
            code: error.code(),
            severity: error.severity(),
            args: error.args().to_vec(),
            request_id: None,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum DispatchResponse<T> {
    Success { ok: bool, data: T },
    Failure { ok: bool, error: ApiError },
}

impl<T> DispatchResponse<T> {
    pub fn ok(data: T) -> Self {
        Self::Success { ok: true, data }
    }

    pub fn err(error: ApiError) -> Self {
        Self::Failure { ok: false, error }
    }
}

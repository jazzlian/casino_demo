use axum::{http::StatusCode, response::{IntoResponse, Response}, Json};
use serde_json::json;

/// 사용자에게 보여줄 업무 오류와 내부 오류를 구분한다
pub enum ApiError {
    Biz(StatusCode, &'static str, String),
    Internal(String),
}
pub type ApiResult<T = Json<serde_json::Value>> = Result<T, ApiError>;

pub fn reject<T>(msg: impl Into<String>) -> ApiResult<T> {
    Err(ApiError::Biz(StatusCode::CONFLICT, "REJECTED", msg.into()))
}
pub fn bad<T>(msg: impl Into<String>) -> ApiResult<T> {
    Err(ApiError::Biz(StatusCode::BAD_REQUEST, "INVALID", msg.into()))
}
pub fn forbidden<T>() -> ApiResult<T> {
    Err(ApiError::Biz(StatusCode::FORBIDDEN, "FORBIDDEN", "이 업무를 처리할 권한이 없습니다".into()))
}

impl From<sqlx::Error> for ApiError {
    fn from(e: sqlx::Error) -> Self {
        ApiError::Internal(e.to_string())
    }
}
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        match self {
            ApiError::Biz(s, code, msg) => (s, Json(json!({ "code": code, "error": msg }))).into_response(),
            ApiError::Internal(e) => {
                eprintln!("[오류] {e}");
                (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "code": "INTERNAL", "error": "처리 중 오류가 발생했습니다. 서버 로그를 확인하세요." }))).into_response()
            }
        }
    }
}

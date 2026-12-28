//! 외부기관 모의 서버. 금융정보분석원, 감독기관, 머신 관제, 카드 매입사, 환율 고시, 온라인여행사를 흉내 낸다.
//!
//! 실제 기관에는 아무것도 보내지 않는다. 답은 전문 열쇠로 정하므로 같은 전문을 몇 번 보내도 결과가 같다.

use anyhow::Result;
use axum::extract::Path;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::{Json, Router, routing};
use http_body_util::{BodyExt, Full};
use hyper_util::client::legacy::{Client, connect::HttpConnector};
use hyper_util::rt::TokioExecutor;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reply {
    pub code: String,
    pub message: String,
    pub receipt_no: Option<String>,
}

impl Reply {
    fn new(code: &str, message: &str) -> Self {
        Reply { code: code.into(), message: message.into(), receipt_no: None }
    }
    pub fn timeout() -> Self {
        Self::new("TIMEOUT", "응답 시간을 넘겼습니다")
    }
    pub fn down(why: &str) -> Self {
        Self::new("DOWN", &format!("상대에 연결할 수 없습니다: {}", why.chars().take(150).collect::<String>()))
    }
    pub fn ok(&self) -> bool {
        self.code == "0000"
    }
    /// 기다렸다 다시 보내면 될 일인지. 내용이 틀린 전문은 다시 보내도 소용없다
    pub fn retry(&self) -> bool {
        matches!(self.code.as_str(), "TIMEOUT" | "DOWN" | "E503")
    }
}

fn seed(key: &str) -> u64 {
    let d = Sha256::digest(key.as_bytes());
    u64::from_be_bytes(d[..8].try_into().expect("8바이트"))
}

fn receipt(prefix: &str, key: &str) -> String {
    format!("{prefix}{:010}", seed(key) % 10_000_000_000)
}

/// 기관의 답. 25건에 한 번은 첫 시도에 답하지 않아, 다시 보내기가 실제로 돈다
pub fn answer(path: &str, key: &str, attempt: i32, body: &Value) -> Reply {
    if attempt == 1 && seed(key).is_multiple_of(25) {
        return Reply::timeout();
    }
    let missing = |field: &str| body.get(field).is_some_and(|v| v.as_str().is_some_and(|s| s.trim().is_empty()));
    let absent = |field: &str| body.get(field).is_none();
    let prefix = match path {
        "/fiu/ctr" => {
            if missing("고객직업") {
                return Reply::new("E102", "필수 항목 누락: 고객 직업");
            }
            if absent("금액") || absent("보고번호") {
                return Reply::new("E101", "전문 형식이 잘못되었습니다");
            }
            "KF"
        }
        "/fiu/str" => {
            if missing("판단근거") || absent("의심사유") {
                return Reply::new("E102", "필수 항목 누락: 의심 사유와 판단 근거");
            }
            "KS"
        }
        "/regulator/monthly" => "RG",
        "/card/capture" => "CV",
        "/slot/meters" | "/slot/events" | "/fx/rates" | "/ota/bookings" | "/ota/inventory" => "",
        _ => return Reply::new("E404", "없는 주소입니다"),
    };
    Reply { code: "0000".into(), message: "정상 처리".into(), receipt_no: (!prefix.is_empty()).then(|| receipt(prefix, key)) }
}

// ---------------------------------------------------------------------------
// HTTP 로 부르는 쪽과 받는 쪽
// ---------------------------------------------------------------------------

/// 모의 기관 서버에 전문을 보낸다
pub struct Caller {
    base: String,
    client: Client<HttpConnector, Full<axum::body::Bytes>>,
}

impl Caller {
    pub fn new(base: &str) -> Result<Self> {
        let base = base.trim_end_matches('/').to_string();
        anyhow::ensure!(base.starts_with("http://"), "CASINO_PARTNER_URL 은 http:// 로 시작하는 주소여야 합니다: {base}");
        Ok(Caller { base, client: Client::builder(TokioExecutor::new()).build_http() })
    }
    pub async fn call(&self, path: &str, key: &str, attempt: i32, body: &Value) -> Result<Reply> {
        let bytes = serde_json::to_vec(&json!({ "key": key, "attempt": attempt, "body": body }))?;
        let request =
            axum::http::Request::post(format!("{}{path}", self.base)).header("content-type", "application/json").body(Full::from(bytes))?;
        let response = self.client.request(request).await?;
        if response.status() == StatusCode::SERVICE_UNAVAILABLE {
            return Ok(Reply::new("E503", "상대 시스템 점검중"));
        }
        Ok(serde_json::from_slice(&response.into_body().collect().await?.to_bytes())?)
    }
}

#[derive(Deserialize)]
struct Letter {
    key: String,
    attempt: i32,
    body: Value,
}

async fn receive(Path((office, topic)): Path<(String, String)>, Json(letter): Json<Letter>) -> Response {
    let path = format!("/{office}/{topic}");
    let reply = answer(&path, &letter.key, letter.attempt, &letter.body);
    tracing::info!("{path} {} → {} {}", letter.key, reply.code, reply.message);
    if reply.code == "TIMEOUT" {
        // 부른 쪽이 기다리다 끊게 한다
        tokio::time::sleep(std::time::Duration::from_secs(60)).await;
    }
    Json(reply).into_response()
}

pub fn router() -> Router {
    Router::new()
        .route("/", routing::get(|| async { "클라우드브로리조트 외부기관 모의 서버" }))
        .route("/{office}/{topic}", routing::post(receive))
}

/// 모의 기관 서버를 띄운다
pub async fn serve(listen: std::net::SocketAddr, ready: impl FnOnce()) -> Result<()> {
    let listener = tokio::net::TcpListener::bind(listen).await.map_err(|e| anyhow::anyhow!("{listen} 주소를 열 수 없습니다: {e}"))?;
    ready();
    axum::serve(listener, router()).with_graceful_shutdown(async { _ = tokio::signal::ctrl_c().await }).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 첫 시도에 답을 주는 열쇠
    fn prompt_key() -> String {
        (0..).map(|n| format!("K{n}")).find(|k| !seed(k).is_multiple_of(25)).unwrap()
    }

    #[test]
    fn answers_depend_only_on_the_message() {
        let key = prompt_key();
        let body = json!({ "보고번호": "CTR1", "금액": 1, "고객직업": "자영업" });
        let first = answer("/fiu/ctr", &key, 1, &body);
        assert!(first.ok() && first.receipt_no.as_ref().is_some_and(|r| r.starts_with("KF") && r.len() == 12));
        assert_eq!(first, answer("/fiu/ctr", &key, 2, &body), "다시 보내도 접수번호가 같다");
    }

    #[test]
    fn rejections_are_final_and_timeouts_are_not() {
        let key = prompt_key();
        let r = answer("/fiu/ctr", &key, 1, &json!({ "보고번호": "CTR1", "금액": 1, "고객직업": "" }));
        assert_eq!((r.code.as_str(), r.retry()), ("E102", false));
        assert!(Reply::timeout().retry() && Reply::down("x").retry());
        assert_eq!(answer("/nowhere/x", &key, 1, &json!({})).code, "E404");
    }

    #[test]
    fn some_first_attempts_time_out() {
        let slow = (0..2000).filter(|n| answer("/card/capture", &format!("C{n}"), 1, &json!({})).code == "TIMEOUT").count();
        assert!((40..130).contains(&slow), "{slow}");
        assert!((0..2000).all(|n| answer("/card/capture", &format!("C{n}"), 2, &json!({})).ok()));
    }

    #[tokio::test]
    async fn http_round_trip() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, router()).await });
        let caller = Caller::new(&format!("http://{address}/")).unwrap();
        let key = prompt_key();
        assert_eq!(
            caller.call("/card/capture", &key, 1, &json!({ "금액": 1 })).await.unwrap(),
            answer("/card/capture", &key, 1, &json!({ "금액": 1 }))
        );
        assert!(Caller::new("https://fiu.example").is_err());
    }
}

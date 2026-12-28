//! 로그인 세션, 비밀번호, 교차 출처 요청 차단

use std::net::{IpAddr, SocketAddr};

use anyhow::Result;
use argon2::Argon2;
use argon2::password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash};
use axum::extract::{ConnectInfo, FromRequestParts, Request};
use axum::http::request::Parts;
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use sha2::{Digest, Sha256};

use crate::AppState;
use crate::db::{self, exec, opt};
use crate::error::AppError;
use crate::row_struct;
use crate::view;

// ---------------------------------------------------------------------------
// 비밀번호
// ---------------------------------------------------------------------------

/// Argon2id 해시. CPU 를 많이 쓰므로 별도 스레드에서 계산한다
pub async fn hash_password(password: String) -> Result<String> {
    tokio::task::spawn_blocking(move || {
        Argon2::default().hash_password(password.as_bytes()).map(|h| h.to_string()).map_err(|e| anyhow::anyhow!("비밀번호 해시 실패: {e}"))
    })
    .await?
}

/// 저장된 해시가 없어도 같은 시간이 걸리게 해, 응답 시간으로 아이디 존재 여부를 알 수 없게 한다
pub async fn verify_password(password: String, stored: Option<String>) -> Result<bool> {
    tokio::task::spawn_blocking(move || {
        const DUMMY: &str = "$argon2id$v=19$m=19456,t=2,p=1$Y2FzaW5vLWR1bW15LXNhbHQh$PUyqIe3ma3rl0mEN3tWlBGMDeTVJL0sVCGGQXWvgFVk";
        let hash = PasswordHash::new(stored.as_deref().unwrap_or(DUMMY)).map_err(|e| anyhow::anyhow!("해시 형식 오류: {e}"))?;
        Ok(Argon2::default().verify_password(password.as_bytes(), &hash).is_ok() && stored.is_some())
    })
    .await?
}

/// 비밀번호 규칙. 어긋나면 이유를 돌려준다
pub fn password_problem(password: &str, login_id: &str) -> Option<&'static str> {
    let n = password.chars().count();
    if !(10..=64).contains(&n) {
        Some("비밀번호는 10자 이상 64자 이하로 입력해 주세요.")
    } else if !password.chars().any(|c| c.is_ascii_alphabetic()) || !password.chars().any(|c| !c.is_ascii_alphabetic()) {
        Some("영문자와 함께 숫자나 기호를 하나 이상 넣어 주세요.")
    } else if !login_id.is_empty() && password.to_lowercase().contains(&login_id.to_lowercase()) {
        Some("비밀번호에 아이디를 넣을 수 없습니다.")
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// 세션
// ---------------------------------------------------------------------------

const CUSTOMER_COOKIE: &str = "cb_session";
const STAFF_COOKIE: &str = "cb_staff";
/// 아무 동작이 없으면 끊기는 시간(분)
const IDLE_MINUTES: i32 = 30;

row_struct! {
    /// 로그인한 고객
    pub struct Customer {
        pub account_id: i64,
        pub customer_id: i64,
        pub customer_name: String,
        pub login_id: String,
        pub tier_name: Option<String>,
        pub casino_member: bool,
    }
}

row_struct! {
    /// 로그인한 직원
    pub struct Staff {
        pub user_id: String,
        pub user_name: String,
        pub dept_name: String,
        pub role_code: String,
        pub role_name: String,
        /// 맡은 사업장. 비어 있으면 모든 사업장을 본다
        pub property_code: Option<String>,
        pub property_name: Option<String>,
    }
}

/// 직원이 할 수 있는 업무
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Duty {
    /// 카지노 입장 확인
    Admission,
    /// 테이블 현황과 칩스전표
    Tables,
    /// 카지노 마감에서 테이블 칩스를 세어 넣는 일
    CloseTables,
    /// 드롭박스와 머신 현금함 계수
    Count,
    /// 케이지 거래와 시재 실사
    Cage,
    /// 카지노 마감 확정, 차이 사유, 전표 무효
    CloseConfirm,
    /// 티켓 조회. 지급은 케이지, 무효는 카지노 총괄이 한다
    Tito,
    /// 호텔 예약, 입실, 퇴실
    Hotel,
    /// 야간감사
    NightAudit,
    /// 고객 정보, 콤프, 출입제한
    Guests,
    /// 1:1 문의 답변
    Inquiries,
    Hr,
    /// 단가와 발주
    Pricing,
    /// 단가 인상 승인처럼 경영진만 하는 결재
    Executive,
    Compliance,
    Surveillance,
    Integration,
    /// 회계와 기금
    Finance,
    /// DW 분석
    Analysis,
    /// 영업일 마감
    DayClose,
    /// 개인정보 접근기록
    AccessLog,
}

impl Staff {
    pub fn can(&self, duty: Duty) -> bool {
        use Duty::*;
        let duties: &[Duty] = match self.role_code.as_str() {
            "EXECUTIVE" => return true,
            // 마감을 확정하는 사람은 칩스와 현금을 직접 세지 않는다
            "CASINO_MANAGER" => &[Admission, Tables, CloseConfirm, Tito, Guests, Analysis],
            "PIT" => &[Tables, CloseTables],
            "COUNT" => &[Count],
            "CAGE" => &[Cage, Tito],
            "ENTRY" => &[Admission],
            "HOST" => &[Guests, Inquiries],
            "FRONT" => &[Hotel],
            "NIGHT_AUDIT" => &[Hotel, NightAudit],
            "HR" => &[Hr],
            "PURCHASE" => &[Pricing],
            "COMPLIANCE" => &[Compliance, Guests, Finance, AccessLog],
            // 감시받는 부서와 업무가 섞이지 않게, 서베일런스는 마감도 케이지도 만지지 않는다
            "SURVEILLANCE" => &[Surveillance],
            "IT_OPS" => &[Integration, DayClose, AccessLog, Tito],
            _ => &[],
        };
        duties.contains(&duty)
    }
    pub fn require(&self, duty: Duty) -> Result<(), AppError> {
        if self.can(duty) { Ok(()) } else { Err(AppError::Forbidden) }
    }
    /// 이 사업장의 업무를 볼 수 있는지
    pub fn at(&self, property: &str) -> bool {
        self.property_code.as_deref().is_none_or(|p| p == property)
    }
    /// 업무와 사업장을 함께 확인한다. 다른 사업장은 '없음'으로 답한다
    pub fn require_at(&self, duty: Duty, property: &str) -> Result<(), AppError> {
        self.require(duty)?;
        if self.at(property) { Ok(()) } else { Err(AppError::NotFound) }
    }
    // 화면에서 쓰는 짧은 이름
    pub fn can_admission(&self) -> bool {
        self.can(Duty::Admission)
    }
    pub fn can_tables(&self) -> bool {
        self.can(Duty::Tables)
    }
    pub fn can_close(&self) -> bool {
        [Duty::CloseTables, Duty::Count, Duty::Cage, Duty::CloseConfirm].iter().any(|d| self.can(*d))
    }
    pub fn can_confirm(&self) -> bool {
        self.can(Duty::CloseConfirm)
    }
    pub fn can_cage(&self) -> bool {
        self.can(Duty::Cage)
    }
    pub fn can_tito(&self) -> bool {
        self.can(Duty::Tito)
    }
    pub fn can_hotel(&self) -> bool {
        self.can(Duty::Hotel)
    }
    pub fn can_audit(&self) -> bool {
        self.can(Duty::NightAudit)
    }
    pub fn can_guests(&self) -> bool {
        self.can(Duty::Guests)
    }
    /// 콤프는 고객을 맡은 호스트와 카지노 총괄만 발급한다. 준법감시는 고객을 보기만 한다
    pub fn can_comp(&self) -> bool {
        self.can(Duty::Inquiries) || self.can(Duty::CloseConfirm)
    }
    pub fn can_inquiries(&self) -> bool {
        self.can(Duty::Inquiries)
    }
    pub fn can_hr(&self) -> bool {
        self.can(Duty::Hr)
    }
    pub fn can_pricing(&self) -> bool {
        self.can(Duty::Pricing)
    }
    pub fn can_executive(&self) -> bool {
        self.can(Duty::Executive)
    }
    pub fn can_compliance(&self) -> bool {
        self.can(Duty::Compliance)
    }
    pub fn can_surveillance(&self) -> bool {
        self.can(Duty::Surveillance)
    }
    pub fn can_integration(&self) -> bool {
        self.can(Duty::Integration)
    }
    pub fn can_finance(&self) -> bool {
        self.can(Duty::Finance)
    }
    pub fn can_analysis(&self) -> bool {
        self.can(Duty::Analysis)
    }
    pub fn can_day_close(&self) -> bool {
        self.can(Duty::DayClose)
    }
    pub fn can_access_log(&self) -> bool {
        self.can(Duty::AccessLog)
    }
}

fn sha256_hex(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

/// 보존한 영상 구간의 해시. 이 사이트에는 실제 영상이 없어 구간 정보로 만든다
pub fn clip_hash(text: &str) -> String {
    sha256_hex(text.as_bytes())
}

fn cookie<'h>(headers: &'h HeaderMap, name: &str) -> Option<&'h str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .find_map(|p| p.trim().strip_prefix(name)?.strip_prefix('='))
}

fn cookie_header(name: &str, value: &str, max_age: i64, secure: bool) -> String {
    let secure = if secure { "; Secure" } else { "" };
    format!("{name}={value}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age}{secure}")
}

pub enum Who<'a> {
    Customer(i64),
    Staff(&'a str),
}

/// 세션을 만들고 쿠키에 넣을 값을 돌려준다. 로그인할 때마다 새 토큰을 쓰므로 세션 고정 공격이 통하지 않는다.
pub async fn start_session(state: &AppState, who: Who<'_>, ip: IpAddr) -> Result<String> {
    let mut raw = [0u8; 32];
    getrandom::fill(&mut raw).map_err(|e| anyhow::anyhow!("난수를 만들 수 없습니다: {e}"))?;
    let token: String = raw.iter().map(|b| format!("{b:02x}")).collect();
    let hash = sha256_hex(token.as_bytes());
    let c = state.pool.get().await?;
    let (kind, account_id, user_id, name) = match who {
        Who::Customer(id) => ("01", Some(id), None, CUSTOMER_COOKIE),
        Who::Staff(id) => ("02", None, Some(id), STAFF_COOKIE),
    };
    exec(&c, "DELETE FROM digital.web_session WHERE expires_at < now()", &[]).await?;
    exec(
        &c,
        "INSERT INTO digital.web_session (token_hash, user_type, account_id, user_id, expires_at, client_ip) \
         VALUES ($1, $2, $3, $4, now() + make_interval(mins => $5), $6::text::inet)",
        &[&hash, &kind, &account_id, &user_id, &IDLE_MINUTES, &ip.to_string()],
    )
    .await?;
    Ok(cookie_header(name, &token, 12 * 3600, state.config.secure_cookie))
}

/// 세션을 지우고 쿠키를 비우는 값을 돌려준다
pub async fn end_session(state: &AppState, headers: &HeaderMap, staff: bool) -> Result<String> {
    let name = if staff { STAFF_COOKIE } else { CUSTOMER_COOKIE };
    if let Some(token) = cookie(headers, name) {
        let c = state.pool.get().await?;
        exec(&c, "DELETE FROM digital.web_session WHERE token_hash = $1", &[&sha256_hex(token.as_bytes())]).await?;
    }
    Ok(cookie_header(name, "", 0, state.config.secure_cookie))
}

async fn load_customer(state: &AppState, headers: &HeaderMap) -> Result<Option<Customer>> {
    let Some(token) = cookie(headers, CUSTOMER_COOKIE) else { return Ok(None) };
    let c = state.pool.get().await?;
    opt(
        &c,
        "WITH s AS (UPDATE digital.web_session SET last_seen_at = now(), expires_at = now() + make_interval(mins => $2) \
                     WHERE token_hash = $1 AND user_type = '01' AND expires_at > now() RETURNING account_id) \
         SELECT a.account_id, a.customer_id, c.customer_name, a.login_id, t.tier_name, c.casino_yn = 'Y' AS casino_member \
           FROM s JOIN digital.online_account a USING (account_id) JOIN customer.customer c USING (customer_id) \
           LEFT JOIN customer.membership m USING (customer_id) LEFT JOIN customer.tier t USING (tier_code) WHERE a.account_status = '01'",
        &[&sha256_hex(token.as_bytes()), &IDLE_MINUTES],
    )
    .await
}

async fn load_staff(state: &AppState, headers: &HeaderMap) -> Result<Option<Staff>> {
    let Some(token) = cookie(headers, STAFF_COOKIE) else { return Ok(None) };
    let c = state.pool.get().await?;
    opt(
        &c,
        "WITH s AS (UPDATE digital.web_session SET last_seen_at = now(), expires_at = now() + make_interval(mins => $2) \
                     WHERE token_hash = $1 AND user_type = '02' AND expires_at > now() RETURNING user_id) \
         SELECT u.user_id, u.user_name, COALESCE(u.dept_name, '') AS dept_name, u.role_code, COALESCE(common.fn_code_name('USER_ROLE', u.role_code), u.role_code) AS role_name, u.property_code::text AS property_code, p.short_name AS property_name \
           FROM s JOIN common.app_user u USING (user_id) LEFT JOIN resort.property p USING (property_code) WHERE u.user_status = '01'",
        &[&sha256_hex(token.as_bytes()), &IDLE_MINUTES],
    )
    .await
}

/// 로그인했으면 `Some`. 로그인 여부와 관계없이 볼 수 있는 화면에서 쓴다
pub struct MaybeCustomer(pub Option<Customer>);

impl FromRequestParts<AppState> for MaybeCustomer {
    type Rejection = AppError;
    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, AppError> {
        Ok(MaybeCustomer(load_customer(state, &parts.headers).await?))
    }
}

/// 로그인 뒤 돌아올 주소. 화면을 여는 요청만 되돌려보내고, 저장 요청은 첫 화면으로 보낸다
fn return_path(parts: &Parts, fallback: &str) -> String {
    if parts.method == Method::GET {
        parts.uri.path_and_query().map_or_else(|| fallback.into(), ToString::to_string)
    } else {
        fallback.into()
    }
}

impl FromRequestParts<AppState> for Customer {
    type Rejection = AppError;
    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, AppError> {
        load_customer(state, &parts.headers).await?.ok_or_else(|| AppError::Login { staff: false, next: return_path(parts, "/my") })
    }
}

impl FromRequestParts<AppState> for Staff {
    type Rejection = AppError;
    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, AppError> {
        load_staff(state, &parts.headers).await?.ok_or_else(|| AppError::Login { staff: true, next: return_path(parts, "/staff") })
    }
}

/// 접속한 쪽의 주소. 프록시 헤더는 위조할 수 있으므로 쓰지 않는다
pub struct ClientIp(pub IpAddr);

impl<S: Send + Sync> FromRequestParts<S> for ClientIp {
    type Rejection = std::convert::Infallible;
    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        let ip = parts.extensions.get::<ConnectInfo<SocketAddr>>().map_or(IpAddr::from([127, 0, 0, 1]), |c| c.0.ip());
        Ok(ClientIp(ip))
    }
}

/// 요청한 기기의 접속 채널 코드(01 PC웹, 02 모바일웹)
pub struct Access(pub &'static str);

impl<S: Send + Sync> FromRequestParts<S> for Access {
    type Rejection = std::convert::Infallible;
    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        let agent = parts.headers.get(header::USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or("");
        Ok(Access(if agent.contains("Mobi") || agent.contains("Android") { "02" } else { "01" }))
    }
}

/// 다른 사이트에서 보낸 저장 요청을 막는다(CSRF).
///
/// 브라우저가 붙이는 `Sec-Fetch-Site` 를 먼저 보고, 없으면 `Origin` 이 이 서버와 같은지 비교한다.
/// 둘 다 없는 요청은 브라우저가 아니므로 쿠키를 훔쳐 쓸 수 없다.
pub async fn block_cross_origin(req: Request, next: Next) -> Response {
    if matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS) || same_origin(req.headers()) {
        return next.run(req).await;
    }
    view::error_page(StatusCode::FORBIDDEN, "다른 사이트에서 보낸 요청입니다", "이 사이트의 화면에서 다시 시도해 주세요.").into_response()
}

fn same_origin(headers: &HeaderMap) -> bool {
    let get = |name: &str| headers.get(name).and_then(|v| v.to_str().ok());
    if let Some(site) = get("sec-fetch-site") {
        return matches!(site, "same-origin" | "none");
    }
    let Some(origin) = get("origin") else { return true };
    let host = origin.split_once("://").map(|(_, h)| h);
    host.is_some() && host == get("host")
}

/// 로그인 뒤 이동할 주소가 이 사이트 안인지 확인한다. 밖으로 보내는 주소는 버린다
pub fn safe_next(next: Option<&str>, fallback: &str) -> String {
    match next {
        Some(n) if n.starts_with('/') && !n.starts_with("//") && !n.contains('\\') && !n.contains(['\r', '\n']) => n.to_string(),
        _ => fallback.to_string(),
    }
}

/// 개인정보 접근기록. 직원이 고객 정보나 고객이 찍힌 영상을 볼 때마다 남긴다
pub struct Look<'a> {
    pub customer_id: Option<i64>,
    /// 01 조회, 02 신분증 번호 열람, 03 다운로드, 04 영상 열람
    pub kind: &'a str,
    /// 01 입장 확인, 02 거래 처리, 03 투숙 업무, 04 준법 업무, 05 감시·사건, 06 고객 응대
    pub purpose: &'a str,
    pub menu: &'a str,
}

pub async fn log_access(state: &AppState, staff: &Staff, look: Look<'_>, ip: IpAddr) -> Result<()> {
    let c = state.pool.get().await?;
    exec(
        &c,
        "INSERT INTO audit.personal_data_access_log (accessed_at, user_id, customer_id, access_type, purpose_code, menu_code, client_ip) \
         VALUES (now(), $1, $2, $3, $4, $5, $6::text::inet)",
        &[&staff.user_id, &look.customer_id, &look.kind, &look.purpose, &look.menu, &ip.to_string()],
    )
    .await?;
    Ok(())
}

/// 로그인·로그아웃 감사로그(직원)
pub async fn log_staff_session(state: &AppState, user_id: &str, action: &str, ip: IpAddr) -> Result<()> {
    let c = state.pool.get().await?;
    db::exec(
        &c,
        "INSERT INTO audit.audit_log (logged_at, user_id, action_type, target_schema, target_table, target_key, client_ip, app_name) \
         VALUES (now(), $1, $2, 'common', 'app_user', $1, $3::text::inet, 'casino-web')",
        &[&user_id, &action, &ip.to_string()],
    )
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(&'static str, &str)]) -> HeaderMap {
        pairs.iter().map(|(k, v)| (header::HeaderName::from_static(k), v.parse().unwrap())).collect()
    }

    #[test]
    fn cross_origin_posts_are_rejected() {
        assert!(same_origin(&headers(&[("sec-fetch-site", "same-origin")])));
        assert!(!same_origin(&headers(&[("sec-fetch-site", "cross-site"), ("host", "a"), ("origin", "http://a")])));
        assert!(!same_origin(&headers(&[("sec-fetch-site", "same-site")])));
        assert!(same_origin(&headers(&[("origin", "http://localhost:8080"), ("host", "localhost:8080")])));
        assert!(!same_origin(&headers(&[("origin", "http://evil.example"), ("host", "localhost:8080")])));
        assert!(!same_origin(&headers(&[("origin", "null"), ("host", "localhost:8080")])));
    }

    #[test]
    fn next_must_stay_on_site() {
        assert_eq!(safe_next(Some("/my/claims?x=1"), "/my"), "/my/claims?x=1");
        for bad in ["//evil.example", "https://evil.example", "/\\evil.example", "javascript:alert(1)", "/a\r\nSet-Cookie: x"] {
            assert_eq!(safe_next(Some(bad), "/my"), "/my", "{bad}");
        }
    }

    #[test]
    fn reads_only_the_named_cookie() {
        let h = headers(&[("cookie", "x=1; cb_session=abc; cb_staff=def")]);
        assert_eq!((cookie(&h, "cb_session"), cookie(&h, "cb_staff"), cookie(&h, "cb")), (Some("abc"), Some("def"), None));
    }

    #[test]
    fn duties_are_kept_apart() {
        let staff = |role: &str, property: Option<&str>| Staff {
            user_id: "U1".into(),
            user_name: String::new(),
            dept_name: String::new(),
            role_code: role.into(),
            role_name: String::new(),
            property_code: property.map(Into::into),
            property_name: None,
        };
        // 확정하는 사람은 세지 않고, 세는 사람은 확정하지 않는다
        for role in ["PIT", "COUNT", "CAGE"] {
            assert!(!staff(role, None).can(Duty::CloseConfirm), "{role}");
        }
        for duty in [Duty::CloseTables, Duty::Count, Duty::Cage] {
            assert!(!staff("CASINO_MANAGER", None).can(duty), "{duty:?}");
        }
        for duty in [Duty::Tables, Duty::Count, Duty::Cage, Duty::CloseConfirm] {
            assert!(!staff("SURVEILLANCE", None).can(duty), "{duty:?}");
        }
        let pus = staff("CAGE", Some("PUS"));
        assert!(pus.require_at(Duty::Cage, "PUS").is_ok() && pus.require_at(Duty::Cage, "ICN").is_err());
        assert!(!staff("SYSTEM", None).can(Duty::DayClose));
    }

    #[tokio::test]
    async fn password_round_trip() {
        let hash = hash_password("구름처럼-단단하게1a".into()).await.unwrap();
        assert!(hash.starts_with("$argon2id$"));
        assert!(verify_password("구름처럼-단단하게1a".into(), Some(hash.clone())).await.unwrap());
        assert!(!verify_password("틀린 비밀번호".into(), Some(hash)).await.unwrap());
        assert!(!verify_password("아무거나".into(), None).await.unwrap(), "해시가 없으면 언제나 실패");
    }

    #[test]
    fn password_rules() {
        assert!(password_problem("short1", "me").is_some());
        assert!(password_problem("onlyletters", "me").is_some());
        assert!(password_problem("hong1234567", "hong").is_some());
        assert!(password_problem("bluecloud-2026", "hong").is_none());
    }
}

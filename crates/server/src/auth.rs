//! 로그인, 세션, 역할 확인, 감사로그
use crate::{error::{ApiError, ApiResult}, App};
use argon2::{Argon2, PasswordHash, PasswordVerifier};
use axum::{
    extract::{ConnectInfo, FromRequestParts, State},
    http::{header, request::Parts, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use cbr_domain::crypto::sha256;
use rand::RngCore;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::PgConnection;
use std::net::SocketAddr;

pub struct User {
    pub login: String,
    pub name: String,
    pub role: String,
    pub emp_id: Option<i32>,
    pub ip: String,
}

impl User {
    pub fn need(&self, roles: &[&str]) -> ApiResult<()> {
        if roles.contains(&self.role.as_str()) { Ok(()) } else { crate::error::forbidden() }
    }
}

/// 역할별 조회 가능 모듈. 쓰기 권한은 actions.rs 의 각 업무에서 따로 확인한다.
pub fn modules(role: &str) -> &'static [&'static str] {
    match role {
        "EXEC" => &["ir", "cms", "tito", "pms", "hr", "prc", "cmp", "dw"],
        "CASINO" => &["cms", "tito"],
        "HOTEL" => &["pms"],
        "HR" => &["hr"],
        "PRCSTAFF" | "PRCMGR" => &["prc"],
        "AML" => &["cmp", "cms"],
        "AUDITOR" => &["ir", "cms", "tito", "cmp", "dw", "sec"],
        "ADMIN" => &["dw", "sec"],
        _ => &[],
    }
}

fn cookie_token(parts: &Parts) -> Option<String> {
    parts.headers.get(header::COOKIE)?.to_str().ok()?.split(';').find_map(|c| c.trim().strip_prefix("cbr_session=").map(str::to_owned))
}

impl FromRequestParts<App> for User {
    type Rejection = ApiError;
    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, ApiError> {
        let deny = || ApiError::Biz(StatusCode::UNAUTHORIZED, "LOGIN", "로그인이 필요합니다".into());
        let token = cookie_token(parts).ok_or_else(deny)?;
        let ip = parts.extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip().to_string()).unwrap_or_default();
        let row: Option<(String, String, String, Option<i32>)> = sqlx::query_as(
            "SELECT u.login_id, u.user_name, u.role_code, u.emp_id FROM sec.session s JOIN sec.app_user u USING (login_id) WHERE s.token_hash = $1 AND s.expires_at > now()",
        )
        .bind(sha256(token.as_bytes()))
        .fetch_optional(&app.db)
        .await?;
        let (login, name, role, emp_id) = row.ok_or_else(deny)?;
        Ok(User { login, name, role, emp_id, ip })
    }
}

/// 감사로그 기록. 업무 변경과 같은 트랜잭션에서 호출해 둘 중 하나만 남는 일이 없게 한다.
pub async fn audit(conn: &mut PgConnection, login: &str, ip: &str, action: &str, target: &str, customer: Option<i64>, detail: Value) -> Result<(), sqlx::Error> {
    sqlx::query("INSERT INTO sec.audit_log (login_id, client_ip, action, target, customer_id, detail) VALUES ($1, $2, $3, $4, $5, $6)")
        .bind(login).bind(ip).bind(action).bind(target).bind(customer).bind(detail)
        .execute(conn).await?;
    Ok(())
}

pub async fn login_info(State(app): State<App>) -> ApiResult {
    // 데모 모드에서만 계정 목록을 보여준다
    if !app.demo {
        return Ok(Json(json!({ "accounts": [] })));
    }
    let v: Value = sqlx::query_scalar("SELECT coalesce(json_agg(json_build_object('login', login_id, 'name', user_name) ORDER BY array_position(ARRAY['exec','casino','hotel','hr','prcstaff','prcmgr','aml','auditor','admin'], login_id)), '[]') FROM sec.app_user").fetch_one(&app.db).await?;
    Ok(Json(json!({ "accounts": v })))
}

#[derive(Deserialize)]
pub struct Login {
    login: String,
    password: String,
}

pub async fn login(State(app): State<App>, ConnectInfo(addr): ConnectInfo<SocketAddr>, Json(req): Json<Login>) -> ApiResult<Response> {
    let ip = addr.ip().to_string();
    let fail = || ApiError::Biz(StatusCode::UNAUTHORIZED, "LOGIN", "아이디 또는 비밀번호가 맞지 않습니다".into());
    let mut tx = app.db.begin().await?;
    let row: Option<(String, bool)> = sqlx::query_as("SELECT pw_hash, coalesce(locked_until > now(), false) FROM sec.app_user WHERE login_id = $1 FOR UPDATE")
        .bind(&req.login).fetch_optional(&mut *tx).await?;
    let Some((hash, locked)) = row else {
        return Err(fail());
    };
    if locked {
        return Err(ApiError::Biz(StatusCode::TOO_MANY_REQUESTS, "LOCKED", "로그인에 5회 실패해 10분 동안 잠겼습니다".into()));
    }
    let ok = PasswordHash::new(&hash).is_ok_and(|h| Argon2::default().verify_password(req.password.as_bytes(), &h).is_ok());
    if !ok {
        sqlx::query("UPDATE sec.app_user SET locked_until = CASE WHEN fail_count + 1 >= 5 THEN now() + interval '10 minutes' END, fail_count = CASE WHEN fail_count + 1 >= 5 THEN 0 ELSE fail_count + 1 END WHERE login_id = $1")
            .bind(&req.login).execute(&mut *tx).await?;
        audit(&mut tx, &req.login, &ip, "LOGIN_FAIL", "sec.session", None, json!({})).await?;
        tx.commit().await?;
        return Err(fail());
    }
    let mut raw = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut raw);
    let token: String = raw.iter().map(|b| format!("{b:02x}")).collect();
    sqlx::query("DELETE FROM sec.session WHERE expires_at < now()").execute(&mut *tx).await?;
    sqlx::query("INSERT INTO sec.session VALUES ($1, $2, now() + interval '8 hours')").bind(sha256(token.as_bytes())).bind(&req.login).execute(&mut *tx).await?;
    sqlx::query("UPDATE sec.app_user SET fail_count = 0, locked_until = NULL WHERE login_id = $1").bind(&req.login).execute(&mut *tx).await?;
    audit(&mut tx, &req.login, &ip, "LOGIN", "sec.session", None, json!({})).await?;
    tx.commit().await?;
    let cookie = format!("cbr_session={token}; HttpOnly; SameSite=Strict; Path=/; Max-Age=28800{}", if app.secure_cookie { "; Secure" } else { "" });
    Ok(([(header::SET_COOKIE, cookie)], Json(json!({ "ok": true }))).into_response())
}

pub async fn logout(State(app): State<App>, user: User) -> ApiResult<Response> {
    sqlx::query("DELETE FROM sec.session WHERE login_id = $1").bind(&user.login).execute(&app.db).await?;
    Ok(([(header::SET_COOKIE, "cbr_session=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0")], Json(json!({ "ok": true }))).into_response())
}

pub async fn me(State(app): State<App>, user: User) -> ApiResult {
    let biz: String = sqlx::query_scalar("SELECT param_value FROM ir.system_param WHERE param_key = 'BIZ_DATE'").fetch_one(&app.db).await?;
    Ok(Json(json!({ "login": user.login, "name": user.name, "role": user.role, "modules": modules(&user.role), "biz_date": biz })))
}

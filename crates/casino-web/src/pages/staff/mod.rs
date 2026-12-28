//! 직원 업무화면

mod access;
mod admission;
mod analysis;
mod cage;
mod casino_close;
mod compliance;
mod dashboard;
mod day_close;
mod finance;
mod floor;
mod guests;
mod hotel;
mod hr;
mod inquiries;
mod integration;
mod night_audit;
mod pricing;
mod surveillance;
mod tito;

pub use dashboard::Stats;

use anyhow::Result;
use askama::Template;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, header};
use axum::response::{IntoResponse, Redirect, Response};
use axum::{Form, Router, routing};

use crate::AppState;
use crate::auth::{self, ClientIp, Staff, Who, log_staff_session, safe_next, start_session, verify_password};
use crate::db::{all, exec, opt};
use crate::domain::Params;
use crate::error::{AppError, AppResult};
use crate::row_struct;
use crate::view::{Opt, Ui, Visit, filters, render, render_invalid};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/staff/login", routing::get(login_form).post(login))
        .route("/staff/login/demo", routing::post(demo_login))
        .route("/staff/logout", routing::post(logout))
        .merge(dashboard::routes())
        .merge(admission::routes())
        .merge(floor::routes())
        .merge(casino_close::routes())
        .merge(cage::routes())
        .merge(tito::routes())
        .merge(hotel::routes())
        .merge(night_audit::routes())
        .merge(guests::routes())
        .merge(inquiries::routes())
        .merge(hr::routes())
        .merge(pricing::routes())
        .merge(finance::routes())
        .merge(analysis::routes())
        .merge(compliance::routes())
        .merge(surveillance::routes())
        .merge(integration::routes())
        .merge(day_close::routes())
        .merge(access::routes())
}

/// 목록에서 한 번에 보여 주는 줄 수
const PAGE: i64 = 50;

/// 목록의 쪽 번호. 1부터 센다
fn page_of(params: &Params) -> i64 {
    params.get("page").and_then(|p| p.parse().ok()).filter(|p| (1..=10_000).contains(p)).unwrap_or(1)
}

/// 저장한 뒤 돌아갈 화면
fn done(path: impl AsRef<str>, code: &str) -> AppResult {
    let path = path.as_ref();
    let (path, anchor) = path.split_once('#').map_or((path, String::new()), |(p, a)| (p, format!("#{a}")));
    let mark = if path.contains('?') { '&' } else { '?' };
    Ok(Redirect::to(&format!("{path}{mark}done={code}{anchor}")).into_response())
}

/// 볼 사업장을 정한다. 한 곳만 맡은 직원은 언제나 그곳이고, 전사 직원은 주소의 `p` 로 고른다
fn property(state: &AppState, staff: &Staff, params: &Params, hotels_only: bool) -> (String, Vec<Opt>) {
    let list: Vec<_> = state.codes.properties.iter().filter(|p| staff.at(&p.code) && (!hotels_only || p.hotel)).collect();
    let wanted = params.get("p").map(String::as_str);
    let current = list.iter().find(|p| Some(p.code.as_str()) == wanted).or(list.first()).map_or_else(String::new, |p| p.code.clone());
    let tabs = list.iter().map(|p| Opt { value: p.code.clone(), label: p.name.clone(), selected: p.code == current }).collect();
    (current, tabs)
}

/// 역할과 사업장이 맞는 직원 목록(선택 상자용)
async fn colleagues(c: &impl deadpool_postgres::GenericClient, role: &str, property: &str, current: &str) -> Result<Vec<Opt>> {
    row_struct! {
        struct Person {
            user_id: String,
            user_name: String,
        }
    }
    let list: Vec<Person> = all(
        c,
        "SELECT user_id, user_name FROM common.app_user WHERE role_code = $1 AND user_status = '01' AND (property_code = $2 OR property_code IS NULL) ORDER BY user_name, user_id LIMIT 200",
        &[&role, &property],
    )
    .await?;
    Ok(list
        .into_iter()
        .map(|p| Opt { label: format!("{} ({})", p.user_name, p.user_id), selected: p.user_id == current, value: p.user_id })
        .collect())
}

row_struct! {
    struct DemoStaff {
        user_id: String,
        user_name: String,
        role_code: String,
        role_name: String,
        property_name: Option<String>,
    }
}

/// 체험 로그인에 보여 주는 역할과, 그 역할로 볼 수 있는 일
const DEMO_ROLES: &[(&str, &str)] = &[
    ("EXECUTIVE", "모든 사업장과 모든 업무를 봅니다. 단가 인상을 결재합니다."),
    ("CASINO_MANAGER", "칩스전표를 확인하고 카지노 마감을 확정합니다."),
    ("PIT", "칩스전표를 발행하고 테이블 칩스를 세어 마감합니다."),
    ("COUNT", "드롭박스와 머신 현금함을 계수합니다."),
    ("CAGE", "환전, 칩스 교환, 티켓 지급, 크레딧을 처리하고 시재를 실사합니다."),
    ("ENTRY", "신분증을 확인해 카지노 입장을 판정합니다."),
    ("HOST", "고객을 관리하고 콤프를 발급합니다. 1:1 문의에 답합니다."),
    ("FRONT", "호텔 예약, 입실, 퇴실을 처리합니다."),
    ("NIGHT_AUDIT", "호텔 야간감사를 실행합니다."),
    ("SURVEILLANCE", "감시 알림을 확인하고 사건과 영상을 관리합니다."),
    ("COMPLIANCE", "고액현금거래와 의심거래를 보고합니다."),
    ("PURCHASE", "품목 단가와 발주를 관리합니다."),
    ("HR", "근무시간, 휴가, 교육, 급여를 봅니다."),
    ("IT_OPS", "외부 연동을 살피고 영업일을 마감합니다."),
];

impl DemoStaff {
    fn story(&self) -> &'static str {
        DEMO_ROLES.iter().find(|(r, _)| *r == self.role_code).map_or("", |(_, s)| s)
    }
}

#[derive(Template)]
#[template(path = "staff/login.html")]
struct LoginPage {
    ui: Ui,
    next: String,
    user_id: String,
    error: Option<&'static str>,
    demos: Vec<DemoStaff>,
}

/// 역할마다 체험 계정 하나. 사업장이 있는 역할은 인천 직원을 고른다
const DEMO_USERS: &str = "SELECT DISTINCT ON (array_position($1::text[], u.role_code::text)) u.user_id, u.user_name, u.role_code, common.fn_code_name('USER_ROLE', u.role_code) AS role_name, p.short_name AS property_name \
    FROM common.app_user u LEFT JOIN resort.property p USING (property_code) WHERE u.user_status = '01' AND u.role_code = ANY($1) ORDER BY array_position($1::text[], u.role_code::text), (u.property_code = 'ICN') DESC NULLS LAST, u.user_id";

async fn login_page(state: &AppState, ui: Ui, next: String, user_id: String, error: Option<&'static str>) -> AppResult {
    let demos = if state.config.demo_login {
        let c = state.pool.get().await?;
        let roles: Vec<&str> = DEMO_ROLES.iter().map(|(r, _)| *r).collect();
        all(&c, DEMO_USERS, &[&roles]).await?
    } else {
        Vec::new()
    };
    let page = LoginPage { ui: ui.titled("직원 로그인"), next, user_id, error, demos };
    if page.error.is_some() { render_invalid(page) } else { render(page) }
}

async fn login_form(State(state): State<AppState>, Visit(ui): Visit, Query(params): Query<Params>) -> AppResult {
    let next = safe_next(params.get("next").map(String::as_str), "/staff");
    login_page(&state, ui, next, String::new(), None).await
}

row_struct! {
    struct Credential {
        user_id: String,
        password_hash: String,
        locked: bool,
    }
}

async fn login(State(state): State<AppState>, Visit(ui): Visit, ClientIp(ip): ClientIp, Form(params): Form<Params>) -> AppResult {
    let get = |k: &str| params.get(k).cloned().unwrap_or_default();
    let next = safe_next(params.get("next").map(String::as_str), "/staff");
    let user_id = get("user_id").trim().to_uppercase();
    let c = state.pool.get().await?;
    let known: Option<Credential> = opt(
        &c,
        "SELECT u.user_id, k.password_hash, COALESCE(k.locked_until > now(), false) AS locked FROM common.app_user u JOIN common.user_credential k USING (user_id) WHERE u.user_id = $1 AND u.user_status = '01'",
        &[&user_id],
    )
    .await?;
    let matched = verify_password(get("password"), known.as_ref().map(|k| k.password_hash.clone())).await?;
    let wrong = "사번 또는 비밀번호가 맞지 않습니다.";
    let Some(known) = known else { return login_page(&state, ui, next, user_id, Some(wrong)).await };
    if known.locked {
        return login_page(&state, ui, next, user_id, Some("비밀번호를 여러 번 틀려 잠시 잠긴 계정입니다. 10분 뒤에 다시 시도해 주세요."))
            .await;
    }
    if !matched {
        exec(
            &c,
            "UPDATE common.user_credential SET login_fail_count = CASE WHEN login_fail_count + 1 >= common.fn_param('LOGIN_MAX_FAIL') THEN 0 ELSE login_fail_count + 1 END, \
                    locked_until = CASE WHEN login_fail_count + 1 >= common.fn_param('LOGIN_MAX_FAIL') THEN now() + make_interval(mins => common.fn_param('LOGIN_LOCK_MINUTES')::int) END WHERE user_id = $1",
            &[&known.user_id],
        )
        .await?;
        return login_page(&state, ui, next, user_id, Some(wrong)).await;
    }
    exec(&c, "UPDATE common.user_credential SET login_fail_count = 0, locked_until = NULL WHERE user_id = $1", &[&known.user_id]).await?;
    enter(&state, &known.user_id, ip, &next).await
}

async fn enter(state: &AppState, user_id: &str, ip: std::net::IpAddr, next: &str) -> AppResult {
    let c = state.pool.get().await?;
    exec(&c, "UPDATE common.app_user SET last_login_at = now() WHERE user_id = $1", &[&user_id]).await?;
    log_staff_session(state, user_id, "LOGIN", ip).await?;
    let cookie = start_session(state, Who::Staff(user_id), ip).await?;
    Ok(([(header::SET_COOKIE, cookie)], Redirect::to(next)).into_response())
}

async fn demo_login(State(state): State<AppState>, ClientIp(ip): ClientIp, Form(params): Form<Params>) -> AppResult {
    let role = params.get("role").map(String::as_str).unwrap_or("");
    if !state.config.demo_login || !DEMO_ROLES.iter().any(|(r, _)| *r == role) {
        return Err(AppError::NotFound);
    }
    let c = state.pool.get().await?;
    let found: Option<DemoStaff> = opt(&c, DEMO_USERS, &[&vec![role]]).await?;
    let user = found.ok_or(AppError::NotFound)?;
    enter(&state, &user.user_id, ip, &safe_next(params.get("next").map(String::as_str), "/staff")).await
}

async fn logout(State(state): State<AppState>, ClientIp(ip): ClientIp, headers: HeaderMap, desk: crate::view::Desk) -> AppResult<Response> {
    log_staff_session(&state, &desk.staff.user_id, "LOGOUT", ip).await?;
    let cookie = auth::end_session(&state, &headers, true).await?;
    Ok(([(header::SET_COOKIE, cookie)], Redirect::to("/staff/login")).into_response())
}

/// 직원 비밀번호를 정한다. 명령줄에서만 부른다
pub async fn set_password(c: &tokio_postgres::Client, user_id: &str, password: String) -> Result<()> {
    if let Some(problem) = auth::password_problem(&password, user_id) {
        anyhow::bail!(problem);
    }
    let hash = auth::hash_password(password).await?;
    let n = c
        .execute(
            "INSERT INTO common.user_credential (user_id, password_hash, password_changed_at) SELECT user_id, $2, now() FROM common.app_user WHERE user_id = $1 AND user_status = '01' \
             ON CONFLICT (user_id) DO UPDATE SET password_hash = EXCLUDED.password_hash, password_changed_at = now(), login_fail_count = 0, locked_until = NULL",
            &[&user_id, &hash],
        )
        .await?;
    anyhow::ensure!(n == 1, "재직 중인 직원이 아닙니다: {user_id}");
    Ok(())
}

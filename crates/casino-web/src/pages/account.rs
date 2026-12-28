//! 로그인, 회원가입, 내 정보

use std::net::IpAddr;

use anyhow::Result;
use askama::Template;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, header};
use axum::response::{IntoResponse, Redirect};
use axum::{Form, Router, routing};
use chrono::NaiveDate;
use deadpool_postgres::GenericClient;

use crate::AppState;
use crate::auth::{self, Access, ClientIp, Who, hash_password, password_problem, safe_next, start_session, verify_password};
use crate::db::{SELF_SERVICE, all, begin, exec, one, opt, value};
use crate::domain::Params;
use crate::domain::guest::{self, NewMember};
use crate::error::{AppError, AppResult};
use crate::row_struct;
use crate::view::{Member, Opt, Ui, Visit, filters, options, render, render_invalid};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/login", routing::get(login_form).post(login))
        .route("/login/demo", routing::post(demo_login))
        .route("/logout", routing::post(logout))
        .route("/join", routing::get(join_form).post(join))
        .route("/my/profile", routing::get(profile))
        .route("/my/profile/contact", routing::post(save_contact))
        .route("/my/profile/password", routing::post(save_password))
}

// ---------------------------------------------------------------------------
// 로그인
// ---------------------------------------------------------------------------

row_struct! {
    /// 해 볼 일이 서로 다른 체험 고객
    struct Persona {
        ord: i32,
        account_id: i64,
        name: String,
        country: String,
        story: String,
    }
}

/// 상황마다 한 명씩 고른다. 예약을 취소하거나 퇴실하면 다음 사람으로 바뀐다
const PERSONAS: &str = "WITH day AS (SELECT common.fn_business_date() AS d), pick AS ( \
      (SELECT 1 AS ord, a.account_id, '곧 도착할 예약이 있는 고객. 예약을 확인하고 취소해 보세요.' AS story FROM day JOIN hotel.reservation r ON r.reservation_status = '01' AND r.arrival_date BETWEEN day.d + 3 AND day.d + 40 AND r.channel_code = '01' JOIN digital.online_account a USING (customer_id) WHERE a.account_status = '01' ORDER BY r.arrival_date, r.reservation_id LIMIT 1) \
      UNION ALL (SELECT 2, a.account_id, '지금 부산이나 인천에 묵고 있는 고객. 객실에 달린 이용 내역을 볼 수 있습니다.' FROM hotel.stay s JOIN digital.online_account a USING (customer_id) JOIN hotel.folio f USING (stay_id) WHERE s.stay_status = '01' AND a.account_status = '01' \
                   AND (SELECT count(*) FROM hotel.folio_line l WHERE l.folio_id = f.folio_id AND l.business_date >= f.opened_date) >= 2 ORDER BY s.planned_departure_date DESC, s.stay_id LIMIT 1) \
      UNION ALL (SELECT 3, a.account_id, '플래티넘 회원. 객실 할인을 받고, 쌓은 포인트를 볼 수 있습니다.' FROM customer.membership m JOIN digital.online_account a USING (customer_id) JOIN customer.customer c USING (customer_id) WHERE m.tier_code = '04' AND a.account_status = '01' AND c.casino_yn = 'Y' AND m.point_balance > 100000 \
                   AND NOT EXISTS (SELECT 1 FROM customer.exclusion x WHERE x.customer_id = m.customer_id AND x.exclusion_status = '01') ORDER BY m.customer_id LIMIT 1) \
      UNION ALL (SELECT 4, a.account_id, '호텔만 이용하는 국내 회원. 새 객실을 예약해 보세요.' FROM customer.customer c JOIN digital.online_account a USING (customer_id) JOIN customer.membership m USING (customer_id) WHERE c.resident_type = '03' AND a.account_status = '01' AND m.tier_code = '02' \
                   AND NOT EXISTS (SELECT 1 FROM hotel.reservation r WHERE r.customer_id = c.customer_id AND r.reservation_status IN ('01','02')) ORDER BY c.customer_id LIMIT 1) \
      UNION ALL (SELECT 5, a.account_id, '문의 답변을 기다리는 고객. 문의 내용을 보고 새 문의를 남겨 보세요.' FROM digital.inquiry q JOIN digital.online_account a USING (customer_id) WHERE q.inquiry_status = '01' AND a.account_status = '01' ORDER BY q.asked_at DESC, q.inquiry_id LIMIT 1)) \
    SELECT pick.ord, pick.account_id, c.customer_name AS name, n.country_name AS country, pick.story FROM pick JOIN digital.online_account a USING (account_id) JOIN customer.customer c USING (customer_id) JOIN common.country n ON n.country_code = c.nationality_code ORDER BY pick.ord";

#[derive(Template)]
#[template(path = "login.html")]
struct LoginPage {
    ui: Ui,
    next: String,
    login_id: String,
    error: Option<&'static str>,
    personas: Vec<Persona>,
}

async fn login_page(state: &AppState, ui: Ui, next: &str, login_id: &str, error: Option<&'static str>) -> AppResult {
    let personas = if state.config.demo_login { all(&state.pool.get().await?, PERSONAS, &[]).await? } else { Vec::new() };
    let page = LoginPage { ui: ui.titled("로그인"), next: next.into(), login_id: login_id.into(), error, personas };
    if error.is_some() { render_invalid(page) } else { render(page) }
}

fn next_of(params: &Params) -> String {
    safe_next(params.get("next").map(String::as_str), "/my")
}

async fn login_form(State(state): State<AppState>, Visit(ui): Visit, Query(params): Query<Params>) -> AppResult {
    let next = next_of(&params);
    if ui.customer.is_some() {
        return Ok(Redirect::to(&next).into_response());
    }
    login_page(&state, ui, &next, "", None).await
}

row_struct! {
    struct Account {
        account_id: i64,
        password_hash: Option<String>,
        locked: bool,
    }
}

async fn log_login(c: &impl GenericClient, account_id: i64, access: &str, ok: bool, ip: IpAddr) -> Result<()> {
    let yn = if ok { "Y" } else { "N" };
    exec(c, "INSERT INTO digital.login_history (attempted_at, account_id, access_channel, client_ip, success_yn) VALUES (common.fn_business_now(), $1, $2, $3::text::inet, $4)", &[&account_id, &access, &ip.to_string(), &yn]).await?;
    Ok(())
}

async fn signed_in(state: &AppState, account_id: i64, access: &str, ip: IpAddr, next: &str) -> AppResult {
    let c = state.pool.get().await?;
    exec(&c, "UPDATE digital.online_account SET login_fail_count = 0, locked_until = NULL, last_login_at = common.fn_business_now() WHERE account_id = $1", &[&account_id]).await?;
    log_login(&c, account_id, access, true, ip).await?;
    drop(c);
    let cookie = start_session(state, Who::Customer(account_id), ip).await?;
    Ok(([(header::SET_COOKIE, cookie)], Redirect::to(next)).into_response())
}

async fn login(
    State(state): State<AppState>,
    Visit(ui): Visit,
    ClientIp(ip): ClientIp,
    Access(access): Access,
    Form(params): Form<Params>,
) -> AppResult {
    let next = next_of(&params);
    let get = |k: &str| params.get(k).cloned().unwrap_or_default();
    let login_id = get("login_id").trim().to_lowercase();
    let c = state.pool.get().await?;
    let account: Option<Account> = opt(&c, "SELECT account_id, password_hash, COALESCE(locked_until > now(), false) AS locked FROM digital.online_account WHERE login_id = $1 AND account_status IN ('01','02')", &[&login_id]).await?;
    let matched = verify_password(get("password"), account.as_ref().and_then(|a| a.password_hash.clone())).await?;
    let wrong = "아이디 또는 비밀번호가 맞지 않습니다.";
    let Some(account) = account else { return login_page(&state, ui, &next, &login_id, Some(wrong)).await };
    if account.locked {
        log_login(&c, account.account_id, access, false, ip).await?;
        return login_page(
            &state,
            ui,
            &next,
            &login_id,
            Some("비밀번호를 여러 번 틀려 잠시 잠긴 계정입니다. 10분 뒤에 다시 시도해 주세요."),
        )
        .await;
    }
    if !matched {
        log_login(&c, account.account_id, access, false, ip).await?;
        exec(
            &c,
            "UPDATE digital.online_account SET login_fail_count = CASE WHEN login_fail_count + 1 >= common.fn_param('LOGIN_MAX_FAIL') THEN 0 ELSE login_fail_count + 1 END, \
                    locked_until = CASE WHEN login_fail_count + 1 >= common.fn_param('LOGIN_MAX_FAIL') THEN now() + make_interval(mins => common.fn_param('LOGIN_LOCK_MINUTES')::int) END WHERE account_id = $1",
            &[&account.account_id],
        )
        .await?;
        return login_page(&state, ui, &next, &login_id, Some(wrong)).await;
    }
    drop(c);
    signed_in(&state, account.account_id, access, ip, &next).await
}

/// 체험 고객으로 들어간다. 화면이 보여 준 상황 번호만 받으므로 다른 고객으로는 들어갈 수 없다
async fn demo_login(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Access(access): Access,
    Form(params): Form<Params>,
) -> AppResult {
    if !state.config.demo_login {
        return Err(AppError::NotFound);
    }
    let ord: i32 = params.get("persona").and_then(|v| v.parse().ok()).ok_or(AppError::NotFound)?;
    let list: Vec<Persona> = all(&state.pool.get().await?, PERSONAS, &[]).await?;
    let who = list.iter().find(|p| p.ord == ord).ok_or(AppError::NotFound)?;
    signed_in(&state, who.account_id, access, ip, &next_of(&params)).await
}

async fn logout(State(state): State<AppState>, headers: HeaderMap) -> AppResult {
    let cookie = auth::end_session(&state, &headers, false).await?;
    Ok(([(header::SET_COOKIE, cookie)], Redirect::to("/")).into_response())
}

// ---------------------------------------------------------------------------
// 회원가입
// ---------------------------------------------------------------------------

#[derive(Default)]
struct JoinForm {
    name: String,
    birth: String,
    gender: String,
    mobile: String,
    email: String,
    login_id: String,
    marketing: bool,
}

impl JoinForm {
    fn read(params: &Params) -> Self {
        let get = |k: &str| params.get(k).map(|v| v.trim().to_string()).unwrap_or_default();
        JoinForm {
            name: get("name"),
            birth: get("birth"),
            gender: get("gender"),
            mobile: get("mobile"),
            email: get("email"),
            login_id: get("login_id").to_lowercase(),
            marketing: params.contains_key("agree_marketing"),
        }
    }
}

fn looks_like_email(s: &str) -> bool {
    s.len() <= 100
        && s.split_once('@')
            .is_some_and(|(id, host)| !id.is_empty() && host.contains('.') && !host.starts_with('.') && !host.ends_with('.'))
        && !s.contains(char::is_whitespace)
}

fn login_id_problem(id: &str) -> Option<&'static str> {
    let ok = (5..=20).contains(&id.len())
        && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        && id.starts_with(|c: char| c.is_ascii_lowercase());
    (!ok).then_some("아이디는 영문 소문자로 시작하는 5~20자로 만들어 주세요. 숫자와 밑줄을 쓸 수 있습니다.")
}

#[derive(Template)]
#[template(path = "join.html")]
struct JoinPage {
    ui: Ui,
    form: JoinForm,
    genders: Vec<Opt>,
    next: String,
    error: Option<String>,
}

fn join_page(ui: Ui, form: JoinForm, next: String, error: Option<String>) -> AppResult {
    let page =
        JoinPage { genders: options([("F", "여성"), ("M", "남성")], &form.gender), ui: ui.titled("회원가입"), form, next, error };
    if page.error.is_some() { render_invalid(page) } else { render(page) }
}

async fn join_form(Visit(ui): Visit, Query(params): Query<Params>) -> AppResult {
    join_page(ui, JoinForm::read(&params), next_of(&params), None)
}

async fn join(
    State(state): State<AppState>,
    Visit(ui): Visit,
    ClientIp(ip): ClientIp,
    Access(access): Access,
    Form(params): Form<Params>,
) -> AppResult {
    let form = JoinForm::read(&params);
    let next = next_of(&params);
    match register(&state, &form, &params).await {
        Ok(account_id) => {
            let to = if next == "/my" { "/my?done=joined".to_string() } else { next };
            signed_in(&state, account_id, access, ip, &to).await
        }
        Err(AppError::Rule(message)) => join_page(ui, form, next, Some(message)),
        Err(e) => Err(e),
    }
}

async fn register(state: &AppState, form: &JoinForm, params: &Params) -> AppResult<i64> {
    let fail = |m: &str| Err(AppError::Rule(m.to_string()));
    if !(2..=50).contains(&form.name.chars().count()) {
        return fail("이름을 입력해 주세요.");
    }
    let Ok(birth) = form.birth.parse::<NaiveDate>() else { return fail("생년월일을 입력해 주세요.") };
    if !matches!(form.gender.as_str(), "M" | "F") {
        return fail("성별을 골라 주세요.");
    }
    let Some(mobile) = guest::normalize_mobile(&form.mobile) else {
        return fail("휴대폰 번호를 010-0000-0000처럼 입력해 주세요.");
    };
    if !form.email.is_empty() && !looks_like_email(&form.email) {
        return fail("이메일 주소를 다시 확인해 주세요.");
    }
    if let Some(problem) = login_id_problem(&form.login_id) {
        return fail(problem);
    }
    let password = params.get("password").cloned().unwrap_or_default();
    if let Some(problem) = password_problem(&password, &form.login_id) {
        return fail(problem);
    }
    if params.get("password2") != Some(&password) {
        return fail("비밀번호를 두 칸에 똑같이 입력해 주세요.");
    }
    if !params.contains_key("agree_privacy") {
        return fail("개인정보 수집·이용에 동의해야 가입할 수 있습니다.");
    }
    let member = NewMember {
        name: form.name.clone(),
        birth,
        gender: form.gender.clone(),
        mobile,
        email: Some(form.email.clone()).filter(|e| !e.is_empty()),
        login_id: form.login_id.clone(),
        password_hash: hash_password(password).await?,
        marketing: form.marketing,
    };
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, SELF_SERVICE).await?;
    let account = guest::join(&tx, &member).await?;
    tx.commit().await?;
    Ok(account)
}

// ---------------------------------------------------------------------------
// 내 정보
// ---------------------------------------------------------------------------

row_struct! {
    struct Contact {
        customer_no: String,
        mobile: Option<String>,
        email: Option<String>,
        marketing: bool,
        has_password: bool,
    }
}

#[derive(Template)]
#[template(path = "my/profile.html")]
struct Profile {
    ui: Ui,
    contact: Contact,
    login_id: String,
    error: Option<&'static str>,
}

async fn profile_page(state: &AppState, m: Member, error: Option<&'static str>) -> AppResult {
    let c = state.pool.get().await?;
    let contact = one(
        &c,
        "SELECT c.customer_no, c.mobile_no AS mobile, c.email, c.marketing_yn = 'Y' AS marketing, a.password_hash IS NOT NULL AS has_password FROM customer.customer c JOIN digital.online_account a USING (customer_id) WHERE a.account_id = $1",
        &[&m.me.account_id],
    )
    .await?;
    let page = Profile { contact, login_id: m.me.login_id, error, ui: m.ui.titled("내 정보") };
    if error.is_some() { render_invalid(page) } else { render(page) }
}

async fn profile(State(state): State<AppState>, m: Member) -> AppResult {
    profile_page(&state, m, None).await
}

async fn save_contact(State(state): State<AppState>, m: Member, Form(params): Form<Params>) -> AppResult {
    let get = |k: &str| params.get(k).map(|v| v.trim().to_string()).unwrap_or_default();
    let (mobile, email) = (get("mobile"), Some(get("email")).filter(|e| !e.is_empty()));
    // 외국 번호는 국가번호를 붙여 그대로 받는다
    let mobile = if mobile.starts_with('+')
        && (8..=20).contains(&mobile.len())
        && mobile[1..].chars().all(|c| c.is_ascii_digit() || matches!(c, '-' | ' '))
    {
        Some(mobile)
    } else {
        guest::normalize_mobile(&mobile)
    };
    let Some(mobile) = mobile else {
        return profile_page(&state, m, Some("휴대폰 번호를 010-0000-0000이나 +81-90-0000-0000처럼 입력해 주세요.")).await;
    };
    if email.as_deref().is_some_and(|e| !looks_like_email(e)) {
        return profile_page(&state, m, Some("이메일 주소를 다시 확인해 주세요.")).await;
    }
    let marketing = if params.contains_key("marketing") { "Y" } else { "N" };
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, SELF_SERVICE).await?;
    let before: String =
        value(&tx, "SELECT marketing_yn::text FROM customer.customer WHERE customer_id = $1 FOR UPDATE", &[&m.me.customer_id]).await?;
    exec(
        &tx,
        "UPDATE customer.customer SET mobile_no = $2, email = $3, marketing_yn = $4, updated_at = now() WHERE customer_id = $1",
        &[&m.me.customer_id, &mobile, &email, &marketing],
    )
    .await?;
    if before != marketing {
        // 동의와 철회는 고치지 않고 한 줄씩 쌓는다
        exec(&tx, "INSERT INTO customer.consent (customer_id, consent_type, consent_yn, consent_at, channel_code) VALUES ($1, '02', $2, common.fn_business_now(), '02')", &[&m.me.customer_id, &marketing]).await?;
    }
    tx.commit().await?;
    Ok(Redirect::to("/my/profile?done=saved").into_response())
}

async fn save_password(State(state): State<AppState>, m: Member, ClientIp(ip): ClientIp, Form(params): Form<Params>) -> AppResult {
    let get = |k: &str| params.get(k).cloned().unwrap_or_default();
    let c = state.pool.get().await?;
    let stored: Option<String> =
        value(&c, "SELECT password_hash FROM digital.online_account WHERE account_id = $1", &[&m.me.account_id]).await?;
    // 체험 고객은 비밀번호가 없으므로 처음 한 번은 지금 비밀번호를 묻지 않는다
    if stored.is_some() && !verify_password(get("current"), stored).await? {
        return profile_page(&state, m, Some("지금 비밀번호가 맞지 않습니다.")).await;
    }
    let password = get("password");
    if let Some(problem) = password_problem(&password, &m.me.login_id) {
        return profile_page(&state, m, Some(problem)).await;
    }
    if get("password2") != password {
        return profile_page(&state, m, Some("새 비밀번호를 두 칸에 똑같이 입력해 주세요.")).await;
    }
    let hash = hash_password(password).await?;
    exec(&c, "UPDATE digital.online_account SET password_hash = $2 WHERE account_id = $1", &[&m.me.account_id, &hash]).await?;
    // 다른 기기의 로그인을 모두 끊고 이 기기만 다시 잇는다
    exec(&c, "DELETE FROM digital.web_session WHERE account_id = $1", &[&m.me.account_id]).await?;
    drop(c);
    let cookie = start_session(&state, Who::Customer(m.me.account_id), ip).await?;
    Ok(([(header::SET_COOKIE, cookie)], Redirect::to("/my/profile?done=password")).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emails_are_checked() {
        assert!(looks_like_email("a@b.co") && !looks_like_email("a@b") && !looks_like_email("a b@c.co"));
    }

    #[test]
    fn login_ids() {
        assert!(login_id_problem("cloud_01").is_none());
        for bad in ["abc", "1cloud", "Cloud1", "cloud-01", "한글아이디"] {
            assert!(login_id_problem(bad).is_some(), "{bad}");
        }
    }
}

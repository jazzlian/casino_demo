//! 개인정보 접근기록과 감사로그

use askama::Template;
use axum::extract::{Query, State};
use axum::{Router, routing};
use chrono::NaiveDate;

use super::{PAGE, page_of};
use crate::AppState;
use crate::auth::Duty;
use crate::domain::Params;
use crate::error::AppResult;
use crate::grid::{Grid, grid};
use crate::view::{Desk, Opt, Ui, filters, options, render};

pub fn routes() -> Router<AppState> {
    Router::new().route("/staff/access-log", routing::get(show))
}

#[derive(Template)]
#[template(path = "staff/access.html")]
struct Page {
    ui: Ui,
    user: String,
    kind: Vec<Opt>,
    from: NaiveDate,
    many: Grid,
    night: Grid,
    list: Grid,
    page: i64,
    more: bool,
    keep: String,
}

async fn show(State(state): State<AppState>, desk: Desk, Query(params): Query<Params>) -> AppResult {
    desk.staff.require(Duty::AccessLog)?;
    let user = params.get("user").map(|u| u.trim().to_uppercase()).unwrap_or_default();
    let kind = params.get("kind").filter(|k| state.codes.has("ACCESS_TYPE", k)).cloned().unwrap_or_default();
    // 기록은 실제 시각으로 남는다. 영업일이 아니라 오늘 날짜에서 거슬러 센다
    let c = state.pool.get().await?;
    let newest: NaiveDate = crate::db::value(&c, "SELECT COALESCE(max(accessed_at), now())::date FROM audit.personal_data_access_log WHERE accessed_at > now() - interval '400 days'", &[]).await?;
    let from = params.get("from").and_then(|d| d.parse().ok()).unwrap_or(newest - chrono::Days::new(30));
    let page = page_of(&params);
    let many = grid(
        &c,
        "SELECT a.user_id AS \"사번\", u.user_name AS \"이름\", common.fn_code_name('USER_ROLE', u.role_code) AS \"역할\", count(*) AS \"접근|num\", count(DISTINCT a.customer_id) AS \"고객 수|num\", count(*) FILTER (WHERE a.access_type = '02') AS \"신분증 번호|num\", count(*) FILTER (WHERE a.access_type = '03') AS \"다운로드|num\" \
           FROM audit.personal_data_access_log a LEFT JOIN common.app_user u USING (user_id) WHERE a.accessed_at >= $1::date AND a.accessed_at < $1::date + 31 GROUP BY a.user_id, u.user_name, u.role_code ORDER BY count(*) DESC LIMIT 8",
        &[&from],
    )
    .await?
    .titled("많이 본 직원(한 달)");
    let night = grid(
        &c,
        "SELECT a.accessed_at AS \"시각\", a.user_id AS \"사번\", u.user_name AS \"이름\", common.fn_code_name('USER_ROLE', u.role_code) AS \"역할\", common.fn_code_name('PURPOSE', a.purpose_code) AS \"목적\" \
           FROM audit.personal_data_access_log a JOIN common.app_user u USING (user_id) WHERE a.accessed_at >= $1::date AND a.accessed_at < $1::date + 31 AND u.role_code IN ('COMPLIANCE','HR','PURCHASE','IT_OPS','EXECUTIVE') AND (extract(hour FROM a.accessed_at) >= 22 OR extract(hour FROM a.accessed_at) < 6) ORDER BY a.accessed_at DESC LIMIT 8",
        &[&from],
    )
    .await?
    .titled("사무직의 밤 10시부터 새벽 6시 사이 접근")
    .or("심야 접근이 없습니다.");
    let mut list = grid(
        &c,
        "SELECT a.accessed_at AS \"시각\", a.user_id AS \"사번\", u.user_name AS \"이름\", c.customer_no AS \"고객번호\", CASE a.access_type WHEN '01' THEN 'off ' ELSE 'warn ' END || common.fn_code_name('ACCESS_TYPE', a.access_type) AS \"유형|tag\", common.fn_code_name('PURPOSE', a.purpose_code) AS \"목적\", CASE a.menu_code WHEN 'admission' THEN '입장 확인' WHEN 'cage' THEN '케이지' WHEN 'guests' THEN '고객 조회' WHEN 'inquiries' THEN '1:1 문의' WHEN 'hotel' THEN '객실과 예약' WHEN 'surveillance' THEN '서베일런스' WHEN 'compliance' THEN '준법감시' ELSE a.menu_code END AS \"화면\", host(a.client_ip) AS \"접속 IP\" \
           FROM audit.personal_data_access_log a LEFT JOIN common.app_user u USING (user_id) LEFT JOIN customer.customer c USING (customer_id) WHERE a.accessed_at >= $1::date AND a.accessed_at < $1::date + 31 AND ($2 = '' OR a.user_id = $2) AND ($3 = '' OR a.access_type = $3) ORDER BY a.accessed_at DESC, a.access_id DESC LIMIT $4 OFFSET $5",
        &[&from, &user, &kind, &(PAGE + 1), &((page - 1) * PAGE)],
    )
    .await?
    .titled("접근기록")
    .or("조건에 맞는 기록이 없습니다.");
    let more = list.take_page(PAGE);
    let mut kinds = options([("", "모든 유형")], &kind);
    kinds.extend(state.codes.options("ACCESS_TYPE", &kind));
    render(Page {
        ui: desk.ui.titled("접근기록"),
        keep: format!("user={}&kind={kind}&from={from}&", crate::view::encode_query(&user)),
        user,
        kind: kinds,
        from,
        many,
        night,
        list,
        page,
        more,
    })
}

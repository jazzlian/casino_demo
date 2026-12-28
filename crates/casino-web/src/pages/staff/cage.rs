//! 케이지 창구

use askama::Template;
use axum::extract::{Path, Query, State};
use axum::{Form, Router, routing};

use super::{colleagues, done, property};
use crate::AppState;
use crate::auth::{ClientIp, Duty, Look, log_access};
use crate::db::{all, begin};
use crate::domain::cage::{self, Paid, Patron, Rate};
use crate::domain::casino_close::{CagePosition, cage_position};
use crate::domain::{Input, Params, param};
use crate::error::{AppError, AppResult, rule};
use crate::grid::{Grid, grid};
use crate::row_struct;
use crate::view::{Desk, Opt, Ui, filters, render};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/staff/cage", routing::get(home))
        .route("/staff/cage/ticket", routing::post(pay_ticket))
        .route("/staff/cage/customers/{id}", routing::get(show))
        .route("/staff/cage/customers/{id}/{action}", routing::post(act))
}

#[derive(Template)]
#[template(path = "staff/cage.html")]
struct HomePage {
    ui: Ui,
    property: String,
    tabs: Vec<Opt>,
    query: String,
    found: Option<Grid>,
    position: CagePosition,
    rates: Grid,
    recent: Grid,
    refused: Option<String>,
}

async fn home_page(state: &AppState, desk: Desk, params: &Params, refused: Option<String>) -> AppResult {
    let (p, tabs) = property(state, &desk.staff, params, false);
    let query = params.get("q").map_or("", |q| q.trim()).to_string();
    let c = state.pool.get().await?;
    let found = if query.is_empty() {
        None
    } else {
        // 오늘 이 사업장에 들어온 고객을 먼저 보여 준다
        let sql = "SELECT '/staff/cage/customers/' || c.customer_id || '?p=' || $3::text || ' ' || c.customer_no AS \"고객번호|link\", c.customer_name AS \"성명\", n.country_name AS \"국적\", COALESCE(t.tier_name, '') AS \"등급\", CASE WHEN a.at IS NULL THEN 'off 오늘 입장 안 함' ELSE 'good ' || to_char(a.at, 'HH24:MI') || ' 입장' END AS \"오늘|tag\" \
             FROM customer.customer c JOIN common.country n ON n.country_code = c.nationality_code LEFT JOIN customer.membership m USING (customer_id) LEFT JOIN customer.tier t USING (tier_code) \
             LEFT JOIN LATERAL (SELECT max(admitted_at) AS at FROM casino.admission x WHERE x.customer_id = c.customer_id AND x.property_code = $3 AND x.business_date = common.fn_business_date() AND x.decision = '01') a ON true \
            WHERE c.casino_yn = 'Y' AND c.customer_id IN (SELECT customer_id FROM customer.customer WHERE customer_no = upper($1) UNION SELECT customer_id FROM customer.identity_document WHERE document_no_hash = $2 \
                  UNION (SELECT customer_id FROM customer.customer WHERE customer_name LIKE upper($1) || '%' AND length($1) >= 2 ORDER BY customer_name, customer_id LIMIT 30)) ORDER BY a.at DESC NULLS LAST, c.customer_name LIMIT 30";
        Some(grid(&c, sql, &[&query, &state.vault.lookup(&query), &p]).await?.or("찾는 카지노 고객이 없습니다."))
    };
    let recent = grid(
        &c,
        "SELECT t.txn_at AS \"시각|hm\", common.fn_code_name('CAGE_TXN_TYPE', t.txn_type) AS \"거래\", '/staff/cage/customers/' || c.customer_id || '?p=' || t.property_code || ' ' || c.customer_no AS \"고객|link\", CASE WHEN t.foreign_amount IS NOT NULL THEN t.currency_code || ' ' || to_char(t.foreign_amount, 'FM999,999,999') ELSE '' END AS \"외화\", \
                t.cash_in AS \"받은 현금|won\", t.cash_out AS \"준 현금|won\", t.chip_in AS \"받은 칩스|won\", t.chip_out AS \"준 칩스|won\", CASE t.kyc_checked_yn WHEN 'Y' THEN 'good 확인' ELSE 'off 기준 미만' END AS \"고객확인|tag\", COALESCE(u.user_name, t.cashier_user_id) AS \"담당\" \
           FROM cage.cage_transaction t JOIN customer.customer c USING (customer_id) LEFT JOIN common.app_user u ON u.user_id = t.cashier_user_id WHERE t.property_code = $1 AND t.business_date = common.fn_business_date() ORDER BY t.txn_at DESC, t.txn_id DESC LIMIT 40",
        &[&p],
    )
    .await?
    .titled("오늘 거래")
    .or("오늘 거래가 아직 없습니다.");
    let rates = grid(
        &c,
        "SELECT r.currency_code AS \"통화\", r.base_rate AS \"매매기준율\", r.buy_rate AS \"살 때\", r.sell_rate AS \"팔 때\", round(100 * (r.base_rate / y.base_rate - 1), 2) AS \"전일 대비(%)\" FROM cage.fx_rate r LEFT JOIN cage.fx_rate y ON y.currency_code = r.currency_code AND y.rate_date = r.rate_date - 1 WHERE r.rate_date = common.fn_business_date() ORDER BY r.currency_code",
        &[],
    )
    .await?
    .titled("오늘 환율(원)");
    render(HomePage {
        position: cage_position(&c, &p).await?,
        ui: desk.ui.titled("케이지"),
        property: p,
        tabs,
        query,
        found,
        rates,
        recent,
        refused,
    })
}

async fn home(State(state): State<AppState>, desk: Desk, Query(params): Query<Params>) -> AppResult {
    desk.staff.require(Duty::Cage)?;
    home_page(&state, desk, &params, None).await
}

async fn pay_ticket(State(state): State<AppState>, desk: Desk, Form(params): Form<Params>) -> AppResult {
    let input = Input(&params);
    let p = input.text("p", "사업장", 3)?;
    desk.staff.require_at(Duty::Cage, &p)?;
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    let no = cage::normalize_ticket_no(&tx, input.get("no")).await?;
    let paid = cage::pay_ticket(&tx, &no, &p, &desk.staff.user_id).await?;
    // 거절한 시도도 이력으로 남겨야 하므로 어느 쪽이든 저장한다
    tx.commit().await?;
    drop(c);
    match paid {
        Paid::Yes => done(format!("/staff/cage?p={p}"), "ticketpaid"),
        Paid::Refused(why) => home_page(&state, desk, &[("p".to_string(), p)].into(), Some(why)).await,
    }
}

row_struct! {
    struct Marker {
        marker_id: i64,
        marker_no: String,
        due: chrono::NaiveDate,
        left_amount: i64,
        late: bool,
    }
}

#[derive(Template)]
#[template(path = "staff/cage_patron.html")]
struct PatronPage {
    ui: Ui,
    property: String,
    c: Patron,
    rates: Vec<Rate>,
    markers: Vec<Marker>,
    today: Grid,
    managers: Vec<Opt>,
    kyc_chip: i64,
    kyc_usd: i64,
    ctr: i64,
}

async fn show(
    State(state): State<AppState>,
    desk: Desk,
    Path(id): Path<i64>,
    Query(params): Query<Params>,
    ClientIp(ip): ClientIp,
) -> AppResult {
    desk.staff.require(Duty::Cage)?;
    let (p, _) = property(&state, &desk.staff, &params, false);
    let c = state.pool.get().await?;
    let patron = cage::patron(&c, id, &p).await?.ok_or(AppError::NotFound)?;
    let rates = all(
        &c,
        "SELECT r.currency_code::text AS currency, r.base_rate::float8 AS base, r.buy_rate::float8 AS buy, r.sell_rate::float8 AS sell, 0::float8 AS usd FROM cage.fx_rate r WHERE r.rate_date = common.fn_business_date() ORDER BY (r.currency_code = $1) DESC, r.currency_code",
        &[&patron.currency],
    )
    .await?;
    let markers = all(
        &c,
        "SELECT marker_id, marker_no, due_date AS due, (amount - settled_amount)::bigint AS left_amount, due_date < common.fn_business_date() AS late FROM cage.marker WHERE customer_id = $1 AND marker_status <> '02' ORDER BY due_date",
        &[&id],
    )
    .await?;
    let today = grid(
        &c,
        "SELECT txn_at AS \"시각|hm\", (SELECT short_name FROM resort.property p WHERE p.property_code = t.property_code) AS \"사업장\", common.fn_code_name('CAGE_TXN_TYPE', txn_type) AS \"거래\", cash_in AS \"받은 현금|won\", cash_out AS \"준 현금|won\", chip_in AS \"받은 칩스|won\", chip_out AS \"준 칩스|won\" FROM cage.cage_transaction t WHERE customer_id = $1 AND business_date = common.fn_business_date() ORDER BY txn_at DESC, txn_id DESC",
        &[&id],
    )
    .await?
    .titled("이 고객의 오늘 거래")
    .or("오늘 거래가 없습니다.");
    let page = PatronPage {
        managers: colleagues(&c, "CASINO_MANAGER", &p, "").await?,
        kyc_chip: param(&c, "KYC_CHIP_AMOUNT").await? as i64,
        kyc_usd: param(&c, "KYC_FX_USD").await? as i64,
        ctr: param(&c, "CTR_AMOUNT").await? as i64,
        ui: desk.ui.titled("케이지 거래"),
        property: p,
        c: patron,
        rates,
        markers,
        today,
    };
    drop(c);
    log_access(&state, &desk.staff, Look { customer_id: Some(id), kind: "01", purpose: "02", menu: "cage" }, ip).await?;
    render(page)
}

async fn act(State(state): State<AppState>, desk: Desk, Path((id, action)): Path<(i64, String)>, Form(params): Form<Params>) -> AppResult {
    let input = Input(&params);
    let p = input.text("p", "사업장", 3)?;
    desk.staff.require_at(Duty::Cage, &p)?;
    let user = &desk.staff.user_id;
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, user).await?;
    let code = match action.as_str() {
        "exchange" => cage::exchange(&tx, &state.codes, &input, id, &p, user).await.map(|_| "exchanged")?,
        "chips" => cage::chips(&tx, &state.codes, &input, id, &p, user).await.map(|_| "chips")?,
        "marker" => cage::issue_marker(&tx, &input, id, &p, user).await.map(|_| "marker")?,
        "settle" => cage::settle_marker(&tx, &input, id, &p, user).await.map(|_| "settled")?,
        _ => return rule("없는 거래입니다."),
    };
    tx.commit().await?;
    done(format!("/staff/cage/customers/{id}?p={p}"), code)
}

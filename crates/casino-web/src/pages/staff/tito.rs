//! 티켓(TITO) 조회와 이력

use askama::Template;
use axum::extract::{Path, Query, State};
use axum::{Form, Router, routing};

use super::{done, property};
use crate::AppState;
use crate::auth::Duty;
use crate::db::begin;
use crate::domain::cage::{self, Ticket};
use crate::domain::{Input, Params};
use crate::error::{AppError, AppResult};
use crate::grid::{Grid, grid};
use crate::view::{Desk, Opt, Ui, filters, render};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/staff/tito", routing::get(home))
        .route("/staff/tito/{no}", routing::get(show))
        .route("/staff/tito/{no}/void", routing::post(void))
}

#[derive(Template)]
#[template(path = "staff/tito.html")]
struct HomePage {
    ui: Ui,
    tabs: Vec<Opt>,
    query: String,
    problem: Option<String>,
    liability: Grid,
    recent: Grid,
    expiring: Grid,
    refused: Grid,
}

async fn home(State(state): State<AppState>, desk: Desk, Query(params): Query<Params>) -> AppResult {
    desk.staff.require(Duty::Tito)?;
    let (p, tabs) = property(&state, &desk.staff, &params, false);
    let query = params.get("no").map_or("", |q| q.trim()).to_string();
    let c = state.pool.get().await?;
    let mut problem = None;
    if !query.is_empty() {
        match cage::normalize_ticket_no(&c, &query).await {
            Ok(no) if cage::ticket(&c, &no).await?.is_some() => {
                return Ok(axum::response::IntoResponse::into_response(axum::response::Redirect::to(&format!("/staff/tito/{no}"))));
            }
            Ok(_) => problem = Some("발권 기록이 없는 번호입니다. 위조 여부를 확인해 주세요.".to_string()),
            Err(AppError::Rule(m)) => problem = Some(m),
            Err(e) => return Err(e),
        }
    }
    let liability = grid(
        &c,
        "SELECT p.short_name AS \"사업장\", count(*) FILTER (WHERE t.ticket_status = '01') AS \"미사용 매수|num\", COALESCE(sum(t.amount) FILTER (WHERE t.ticket_status = '01'), 0) AS \"미사용 금액|won\", count(*) FILTER (WHERE t.business_date = common.fn_business_date()) AS \"오늘 발권|num\", \
                COALESCE(sum(t.amount) FILTER (WHERE t.business_date = common.fn_business_date()), 0) AS \"오늘 발권액|won\", COALESCE(sum(t.amount) FILTER (WHERE t.redeemed_date = common.fn_business_date()), 0) AS \"오늘 회수액|won\" \
           FROM resort.property p LEFT JOIN tito.ticket t ON t.property_code = p.property_code AND (t.ticket_status = '01' OR t.business_date = common.fn_business_date() OR t.redeemed_date = common.fn_business_date()) WHERE $1::text IS NULL OR p.property_code = $1 GROUP BY p.property_code ORDER BY p.sort_order",
        &[&desk.staff.property_code],
    )
    .await?
    .titled("미사용 티켓은 고객에게 갚을 돈입니다");
    let recent = grid(
        &c,
        "SELECT t.issued_at AS \"발권|hm\", '/staff/tito/' || t.validation_no || ' ' || t.validation_no AS \"검증번호|link\", m.machine_no AS \"머신\", t.amount AS \"금액|won\", CASE t.ticket_status WHEN '01' THEN 'good ' WHEN '02' THEN 'off ' ELSE 'bad ' END || common.fn_code_name('TICKET_STATUS', t.ticket_status) AS \"상태|tag\", COALESCE(common.fn_code_name('REDEEM_TYPE', t.redeem_type), '') AS \"회수 경로\" \
           FROM tito.ticket t JOIN casino.gaming_machine m USING (machine_id) WHERE t.property_code = $1 AND t.business_date = common.fn_business_date() ORDER BY t.issued_at DESC LIMIT 30",
        &[&p],
    )
    .await?
    .titled("오늘 발권");
    let expiring = grid(
        &c,
        "SELECT '/staff/tito/' || t.validation_no || ' ' || t.validation_no AS \"검증번호|link\", t.amount AS \"금액|won\", t.valid_until AS \"유효일\", t.valid_until - common.fn_business_date() AS \"남은 날|num\" FROM tito.ticket t WHERE t.property_code = $1 AND t.ticket_status = '01' ORDER BY t.valid_until, t.amount DESC LIMIT 10",
        &[&p],
    )
    .await?
    .titled("곧 만료");
    let refused = grid(
        &c,
        "SELECT e.event_at AS \"시각\", '/staff/tito/' || e.validation_no || ' ' || e.validation_no AS \"검증번호|link\", e.message AS \"사유\", COALESCE(u.user_name, e.user_id) AS \"담당\" FROM tito.ticket_event e LEFT JOIN common.app_user u USING (user_id) JOIN tito.ticket t USING (ticket_id) \
          WHERE e.event_type = '06' AND e.event_at >= common.fn_business_date() - 30 AND t.property_code = $1 ORDER BY e.event_at DESC LIMIT 10",
        &[&p],
    )
    .await?
    .titled("지급을 거절한 티켓(30일)")
    .or("거절한 티켓이 없습니다.");
    render(HomePage { ui: desk.ui.titled("티켓"), tabs, query, problem, liability, recent, expiring, refused })
}

#[derive(Template)]
#[template(path = "staff/ticket.html")]
struct ShowPage {
    ui: Ui,
    t: Ticket,
    events: Grid,
    may_pay: bool,
    may_void: bool,
}

async fn show(State(state): State<AppState>, desk: Desk, Path(no): Path<String>) -> AppResult {
    desk.staff.require(Duty::Tito)?;
    let c = state.pool.get().await?;
    let t = cage::ticket(&c, &no).await?.ok_or(AppError::NotFound)?;
    let events = grid(
        &c,
        "SELECT e.event_at AS \"시각\", common.fn_code_name('TICKET_EVENT_TYPE', e.event_type) AS \"이력\", CASE e.device_type WHEN '01' THEN '머신 ' || COALESCE((SELECT machine_no FROM casino.gaming_machine m WHERE m.machine_id = e.device_id), '') WHEN '02' THEN '케이지' WHEN '03' THEN '무인교환기' ELSE '업무화면' END AS \"어디서\", COALESCE(u.user_name, e.user_id, '') AS \"처리\", e.message AS \"내용\" \
           FROM tito.ticket_event e LEFT JOIN common.app_user u USING (user_id) WHERE e.ticket_id = $1 ORDER BY e.event_at, e.event_id",
        &[&t.ticket_id],
    )
    .await?
    .titled("이력");
    let open = t.ticket_status == "01";
    render(ShowPage {
        may_pay: open && desk.staff.require_at(Duty::Cage, &t.property_code).is_ok(),
        may_void: open && desk.staff.require_at(Duty::CloseConfirm, &t.property_code).is_ok(),
        ui: desk.ui.titled("티켓 조회"),
        t,
        events,
    })
}

async fn void(State(state): State<AppState>, desk: Desk, Path(no): Path<String>, Form(params): Form<Params>) -> AppResult {
    desk.staff.require(Duty::CloseConfirm)?;
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    let property = cage::void_ticket(&tx, &Input(&params), &no, &desk.staff.user_id).await?;
    desk.staff.require_at(Duty::CloseConfirm, &property)?;
    tx.commit().await?;
    done(format!("/staff/tito/{no}"), "ticketvoid")
}

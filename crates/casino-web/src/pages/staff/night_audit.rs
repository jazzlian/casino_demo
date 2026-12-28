//! 호텔 야간감사: 사전 점검, 실행, 일일 영업보고

use askama::Template;
use axum::extract::{Path, State};
use axum::{Router, routing};
use chrono::NaiveDate;

use super::done;
use crate::AppState;
use crate::auth::Duty;
use crate::chart::{Chart, signed_columns};
use crate::db::{all, begin};
use crate::domain::hotel::{self, Audit, Preflight};
use crate::error::{AppError, AppResult};
use crate::grid::{Grid, grid};
use crate::row_struct;
use crate::view::{Desk, Ui, filters, render};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/staff/night-audit", routing::get(list))
        .route("/staff/night-audit/{p}", routing::get(show))
        .route("/staff/night-audit/{p}/start", routing::post(start))
        .route("/staff/night-audit/{p}/finish", routing::post(finish))
        .route("/staff/night-audit/{p}/{date}", routing::get(report))
}

struct Card {
    a: Audit,
    f: Preflight,
}

#[derive(Template)]
#[template(path = "staff/night_audit.html")]
struct ListPage {
    ui: Ui,
    cards: Vec<Card>,
    history: Grid,
}

async fn list(State(state): State<AppState>, desk: Desk) -> AppResult {
    desk.staff.require(Duty::Hotel)?;
    let c = state.pool.get().await?;
    let mut cards = Vec::new();
    for p in state.codes.properties.iter().filter(|p| p.hotel && desk.staff.at(&p.code)) {
        if let Some(a) = hotel::audit(&c, &p.code, desk.ui.today).await? {
            cards.push(Card { a, f: hotel::preflight(&c, &p.code).await? });
        }
    }
    let history = grid(
        &c,
        "SELECT '/staff/night-audit/' || a.property_code || '/' || a.business_date || ' ' || to_char(a.business_date, 'YYYY.MM.DD') AS \"영업일|link\", p.short_name AS \"호텔\", h.rooms_sold AS \"판매 객실|num\", h.occupancy_rate AS \"점유율|pct\", h.adr AS \"ADR|won\", h.revpar AS \"RevPAR|won\", h.room_revenue AS \"객실매출|won\", a.closing_ledger AS \"미결잔액|won\", \
                CASE WHEN EXISTS (SELECT 1 FROM hotel.night_audit_step s WHERE s.audit_id = a.audit_id AND s.step_result = '02') THEN 'warn 확인 필요' ELSE 'good 정상' END AS \"결과|tag\", COALESCE(u.user_name, a.auditor_user_id) AS \"감사자\" \
           FROM hotel.night_audit a JOIN resort.property p USING (property_code) JOIN hotel.hotel_day h USING (property_code, business_date) LEFT JOIN common.app_user u ON u.user_id = a.auditor_user_id \
          WHERE a.audit_status = '02' AND a.business_date >= common.fn_business_date() - 14 AND ($1::text IS NULL OR a.property_code = $1) ORDER BY a.business_date DESC, p.sort_order",
        &[&desk.staff.property_code],
    )
    .await?
    .titled("지난 감사");
    render(ListPage { ui: desk.ui.titled("야간감사"), cards, history })
}

#[derive(Template)]
#[template(path = "staff/night_audit_run.html")]
struct RunPage {
    ui: Ui,
    a: Audit,
    f: Preflight,
    may_run: bool,
    late: Grid,
}

async fn show(State(state): State<AppState>, desk: Desk, Path(p): Path<String>) -> AppResult {
    desk.staff.require_at(Duty::Hotel, &p)?;
    let c = state.pool.get().await?;
    let a = hotel::audit(&c, &p, desk.ui.today).await?.ok_or(AppError::NotFound)?;
    let f = hotel::preflight(&c, &p).await?;
    let late = grid(
        &c,
        "SELECT '/staff/hotel/reservations/' || r.reservation_id || ' ' || r.reservation_no AS \"예약번호|link\", c.customer_name AS \"성명\", t.type_name AS \"객실\", common.fn_code_name('RESERVATION_CHANNEL', r.channel_code) AS \"채널\", \
                CASE WHEN r.comp_id IS NOT NULL THEN 0 ELSE round(hotel.fn_night_rate(r.room_type_id, r.arrival_date, r.discount_rate) * common.fn_param('NO_SHOW_FEE_RATE') / 100, -2) END AS \"위약금(부가세 별도)|won\" \
           FROM hotel.reservation r JOIN customer.customer c USING (customer_id) JOIN hotel.room_type t USING (room_type_id) WHERE r.property_code = $1 AND r.arrival_date = common.fn_business_date() AND r.reservation_status = '01' ORDER BY r.reservation_no LIMIT 50",
        &[&p],
    )
    .await?
    .titled("아직 도착하지 않은 예약")
    .or("도착할 예약이 남아 있지 않습니다.");
    render(RunPage {
        may_run: desk.staff.can(Duty::NightAudit), ui: desk.ui.titled(format!("{} 야간감사", a.property_name)), a, f, late
    })
}

async fn start(State(state): State<AppState>, desk: Desk, Path(p): Path<String>) -> AppResult {
    desk.staff.require_at(Duty::NightAudit, &p)?;
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    hotel::start_audit(&tx, &p, &desk.staff.user_id).await?;
    tx.commit().await?;
    done(format!("/staff/night-audit/{p}"), "auditstart")
}

async fn finish(State(state): State<AppState>, desk: Desk, Path(p): Path<String>) -> AppResult {
    desk.staff.require_at(Duty::NightAudit, &p)?;
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    hotel::finish_audit(&tx, &p, &desk.staff.user_id).await?;
    tx.commit().await?;
    *state.stats.lock().await = None;
    done(format!("/staff/night-audit/{p}/{}", desk.ui.today), "audited")
}

row_struct! {
    struct DayRate {
        day: String,
        rate: i64,
    }
}

#[derive(Template)]
#[template(path = "staff/night_audit_report.html")]
struct ReportPage {
    ui: Ui,
    a: Audit,
    summary: Grid,
    steps: Grid,
    revenue: Grid,
    types: Grid,
    trend: Chart,
}

async fn report(State(state): State<AppState>, desk: Desk, Path((p, date)): Path<(String, NaiveDate)>) -> AppResult {
    desk.staff.require_at(Duty::Hotel, &p)?;
    let c = state.pool.get().await?;
    let a = hotel::audit(&c, &p, date).await?.filter(Audit::done).ok_or(AppError::NotFound)?;
    let summary = grid(
        &c,
        "SELECT rooms_total AS \"전체 객실|num\", rooms_out AS \"판매 중지|num\", rooms_sold AS \"판매|num\", rooms_comp AS \"콤프|num\", arrival_count AS \"입실|num\", departure_count AS \"퇴실|num\", no_show_count AS \"노쇼|num\", guest_count AS \"투숙객|num\", occupancy_rate AS \"점유율|pct\", adr AS \"ADR|won\", revpar AS \"RevPAR|won\" FROM hotel.hotel_day WHERE property_code = $1 AND business_date = $2",
        &[&p, &date],
    )
    .await?
    .titled("객실 실적");
    let steps = grid(
        &c,
        "SELECT s.step_no AS \"순서|num\", s.step_name AS \"단계\", CASE s.step_result WHEN '01' THEN 'good ' ELSE 'warn ' END || common.fn_code_name('AUDIT_STEP_RESULT', s.step_result) AS \"결과|tag\", s.item_count AS \"건수|num\", s.amount AS \"금액|won\", s.message AS \"내용\" FROM hotel.night_audit_step s WHERE s.audit_id = $1 ORDER BY s.step_no",
        &[&a.audit_id],
    )
    .await?
    .titled("단계별 결과");
    let revenue = grid(
        &c,
        "SELECT COALESCE(x.kind, '합계') AS \"구분\", count(*) AS \"건수|num\", sum(x.net) AS \"공급가액|won\", sum(x.vat) AS \"부가세|won\", sum(x.amount) AS \"금액|won\" FROM (SELECT common.fn_code_name('FOLIO_LINE_TYPE', line_type) AS kind, line_type, net_amount AS net, vat_amount AS vat, amount FROM hotel.folio_line WHERE property_code = $1 AND business_date = $2) x \
          GROUP BY ROLLUP ((x.line_type, x.kind)) ORDER BY x.line_type NULLS LAST",
        &[&p, &date],
    )
    .await?
    .titled("고객계정에 오른 금액");
    let types = grid(
        &c,
        "SELECT t.type_name AS \"객실유형\", count(*) AS \"판매|num\", round(avg(l.net_amount)) AS \"평균 단가|won\", sum(l.net_amount) AS \"매출|won\" FROM hotel.folio_line l JOIN hotel.folio f USING (folio_id) JOIN hotel.reservation r ON r.reservation_id = f.reservation_id JOIN hotel.room_type t USING (room_type_id) WHERE l.property_code = $1 AND l.business_date = $2 AND l.line_type = '01' GROUP BY t.room_type_id ORDER BY t.room_type_id",
        &[&p, &date],
    )
    .await?
    .titled("객실유형별");
    let days: Vec<DayRate> = all(&c, "SELECT to_char(business_date, 'FMMM.DD') AS day, round(occupancy_rate)::bigint AS rate FROM hotel.hotel_day WHERE property_code = $1 AND business_date BETWEEN $2::date - 29 AND $2 ORDER BY business_date", &[&p, &date]).await?;
    let trend = signed_columns(
        900.0,
        &days.iter().map(|d| d.day.clone()).collect::<Vec<_>>(),
        &days.iter().map(|d| d.rate).collect::<Vec<_>>(),
        "날짜",
        "점유율",
        "%",
    );
    render(ReportPage { ui: desk.ui.titled(format!("{} 일일 영업보고", a.property_name)), a, summary, steps, revenue, types, trend })
}

//! 내 예약, 포인트, 문의

use askama::Template;
use axum::extract::{Path, Query, State};
use axum::response::{IntoResponse, Redirect};
use axum::{Form, Router, routing};
use chrono::{DateTime, NaiveDate, Timelike, Utc};

use crate::AppState;
use crate::db::{SELF_SERVICE, all, begin, exec, one, opt, value};
use crate::domain::hotel::{self, Reservation};
use crate::domain::{Input, Params, param};
use crate::error::{AppError, AppResult, rule};
use crate::grid::{Grid, grid};
use crate::row_struct;
use crate::scene;
use crate::view::{Member, Opt, Ui, filters, render, seoul};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/my", routing::get(home))
        .route("/my/reservations", routing::get(reservations))
        .route("/my/reservations/{id}", routing::get(show))
        .route("/my/reservations/{id}/cancel", routing::post(cancel))
        .route("/my/points", routing::get(points))
        .route("/my/inquiries", routing::get(inquiries).post(ask))
}

row_struct! {
    struct Trip {
        id: i64,
        no: String,
        property: String,
        room: String,
        view: String,
        arrival: NaiveDate,
        departure: NaiveDate,
        status: String,
        status_name: String,
    }
}

impl Trip {
    fn nights(&self) -> i64 {
        (self.departure - self.arrival).num_days()
    }
}

const TRIPS: &str = "SELECT r.reservation_id AS id, r.reservation_no AS no, p.property_name AS property, t.type_name AS room, t.view_name AS view, r.arrival_date AS arrival, r.departure_date AS departure, r.reservation_status AS status, common.fn_code_name('RESERVATION_STATUS', r.reservation_status) AS status_name \
   FROM hotel.reservation r JOIN resort.property p USING (property_code) JOIN hotel.room_type t USING (room_type_id) WHERE r.customer_id = $1";

row_struct! {
    struct Standing {
        tier_code: Option<String>,
        points: i64,
        earned: i64,
        next_name: Option<String>,
        next_point: Option<i64>,
        until: Option<NaiveDate>,
        waiting: i64,
        answered: i64,
    }
}

impl Standing {
    fn left(&self) -> i64 {
        (self.next_point.unwrap_or(0) - self.earned).max(0)
    }
}

#[derive(Template)]
#[template(path = "my/home.html")]
struct Home {
    ui: Ui,
    name: String,
    tier_name: Option<String>,
    s: Standing,
    tier_svg: String,
    next: Option<Trip>,
    pane: String,
    others: i64,
}

async fn home(State(state): State<AppState>, m: Member) -> AppResult {
    let c = state.pool.get().await?;
    let next: Option<Trip> = opt(&c, &format!("{TRIPS} AND r.reservation_status IN ('01','02') AND r.departure_date >= common.fn_business_date() ORDER BY r.reservation_status DESC, r.arrival_date LIMIT 1"), &[&m.me.customer_id]).await?;
    let s: Standing = one(
        &c,
        "SELECT m.tier_code, COALESCE(m.point_balance, 0)::bigint AS points, COALESCE(e.earned, 0)::bigint AS earned, n.tier_name AS next_name, n.min_point::bigint AS next_point, m.tier_valid_until AS until, \
                (SELECT count(*) FROM digital.inquiry q WHERE q.customer_id = c.customer_id AND q.inquiry_status = '01') AS waiting, (SELECT count(*) FROM digital.inquiry q WHERE q.customer_id = c.customer_id AND q.inquiry_status = '02') AS answered \
           FROM customer.customer c LEFT JOIN customer.membership m USING (customer_id) LEFT JOIN LATERAL (SELECT sum(point_amount) AS earned FROM customer.point_ledger l WHERE l.customer_id = c.customer_id AND l.entry_type IN ('01','02') AND l.business_date > common.fn_business_date() - 365) e ON true \
           LEFT JOIN LATERAL (SELECT tier_name, min_point FROM customer.tier t WHERE t.tier_code > m.tier_code ORDER BY t.tier_code LIMIT 1) n ON true WHERE c.customer_id = $1",
        &[&m.me.customer_id],
    )
    .await?;
    let now: DateTime<Utc> = value(&c, "SELECT common.fn_business_now()", &[]).await?;
    let others: i64 = value(&c, "SELECT count(*) FROM hotel.reservation WHERE customer_id = $1", &[&m.me.customer_id]).await?;
    render(Home {
        pane: next.as_ref().map(|t| scene::window(&t.view, seoul(now).hour())).unwrap_or_default(),
        tier_svg: scene::tier(s.tier_code.as_deref().and_then(|t| t.parse().ok()).unwrap_or(0)),
        name: m.me.customer_name,
        tier_name: m.me.tier_name,
        ui: m.ui.titled("내 예약과 멤버십"),
        s,
        next,
        others,
    })
}

#[derive(Template)]
#[template(path = "my/reservations.html")]
struct ListPage {
    ui: Ui,
    list: Vec<Trip>,
}

async fn reservations(State(state): State<AppState>, m: Member) -> AppResult {
    let c = state.pool.get().await?;
    let list = all(&c, &format!("{TRIPS} ORDER BY (r.reservation_status IN ('01','02')) DESC, CASE WHEN r.reservation_status IN ('01','02') THEN r.arrival_date END, r.arrival_date DESC LIMIT 100"), &[&m.me.customer_id]).await?;
    render(ListPage { ui: m.ui.titled("내 예약"), list })
}

#[derive(Template)]
#[template(path = "my/reservation.html")]
struct ShowPage {
    ui: Ui,
    r: Reservation,
    pane: String,
    lines: Grid,
    balance: i64,
    can_cancel: bool,
    fee_rate: f64,
}

/// 내 예약만 찾는다. 남의 예약 번호를 넣으면 없는 화면으로 답한다
async fn mine(c: &impl deadpool_postgres::GenericClient, id: i64, customer_id: i64) -> AppResult<Reservation> {
    hotel::reservation(c, id).await?.filter(|r| r.customer_id == customer_id).ok_or(AppError::NotFound)
}

async fn show(State(state): State<AppState>, m: Member, Path(id): Path<i64>) -> AppResult {
    let c = state.pool.get().await?;
    let r = mine(&c, id, m.me.customer_id).await?;
    let lines = grid(
        &c,
        "SELECT x.day AS \"날짜\", x.what AS \"내용\", x.amount AS \"금액|won\" FROM (SELECT l.business_date AS day, l.description AS what, l.amount, l.posted_at AS at FROM hotel.folio f JOIN hotel.folio_line l ON l.folio_id = f.folio_id AND l.business_date >= f.opened_date WHERE f.reservation_id = $1) x \
         UNION ALL SELECT NULL, '합계', sum(l.amount) FROM hotel.folio f JOIN hotel.folio_line l ON l.folio_id = f.folio_id AND l.business_date >= f.opened_date WHERE f.reservation_id = $1 HAVING count(*) > 0 ORDER BY 1 NULLS LAST",
        &[&id],
    )
    .await?
    .titled("이용 내역(부가세 포함)")
    .or("아직 이용 내역이 없습니다. 입실한 뒤 객실료와 식음 이용이 하루 단위로 올라옵니다.");
    let balance: i64 = value(&c, "SELECT COALESCE(sum(l.amount), 0)::bigint FROM hotel.folio f JOIN hotel.folio_line l ON l.folio_id = f.folio_id AND l.business_date >= f.opened_date WHERE f.reservation_id = $1", &[&id]).await?;
    let now: DateTime<Utc> = value(&c, "SELECT common.fn_business_now()", &[]).await?;
    let free = param(&c, "CANCEL_FREE_DAYS").await? as i64;
    render(ShowPage {
        pane: scene::window(&r.view_name, seoul(now).hour()),
        can_cancel: r.status == "01" && (r.arrival - m.ui.today).num_days() >= free,
        fee_rate: param(&c, "NO_SHOW_FEE_RATE").await?,
        ui: m.ui.titled("예약 확인"),
        lines,
        balance,
        r,
    })
}

async fn cancel(State(state): State<AppState>, m: Member, Path(id): Path<i64>) -> AppResult {
    let mut c = state.pool.get().await?;
    mine(&c, id, m.me.customer_id).await?;
    let tx = begin(&mut c, SELF_SERVICE).await?;
    hotel::cancel(&tx, id, true).await?;
    tx.commit().await?;
    Ok(Redirect::to(&format!("/my/reservations/{id}?done=canceled")).into_response())
}

#[derive(Template)]
#[template(path = "my/points.html")]
struct PointsPage {
    ui: Ui,
    balance: i64,
    grid: Grid,
    page: i64,
    more: bool,
    keep: String,
}

async fn points(State(state): State<AppState>, m: Member, Query(params): Query<Params>) -> AppResult {
    const SIZE: i64 = 20;
    let page: i64 = params.get("page").and_then(|p| p.parse().ok()).filter(|p| (1..=1000).contains(p)).unwrap_or(1);
    let c = state.pool.get().await?;
    let mut list = grid(
        &c,
        "SELECT l.business_date AS \"날짜\", common.fn_code_name('POINT_ENTRY_TYPE', l.entry_type) AS \"내용\", p.short_name AS \"사업장\", l.point_amount AS \"포인트|num\" FROM customer.point_ledger l LEFT JOIN resort.property p USING (property_code) WHERE l.customer_id = $1 ORDER BY l.business_date DESC, l.ledger_id DESC LIMIT $2 OFFSET $3",
        &[&m.me.customer_id, &(SIZE + 1), &((page - 1) * SIZE)],
    )
    .await?
    .or("아직 쌓이거나 쓴 포인트가 없습니다.");
    let more = list.take_page(SIZE);
    let balance: i64 = value(
        &c,
        "SELECT COALESCE((SELECT point_balance FROM customer.membership WHERE customer_id = $1), 0)::bigint",
        &[&m.me.customer_id],
    )
    .await?;
    render(PointsPage { ui: m.ui.titled("포인트"), balance, grid: list, page, more, keep: String::new() })
}

row_struct! {
    struct Inquiry {
        title: String,
        category: String,
        body: String,
        asked_at: DateTime<Utc>,
        answer: Option<String>,
        answered_at: Option<DateTime<Utc>>,
    }
}

#[derive(Template)]
#[template(path = "my/inquiries.html")]
struct InquiriesPage {
    ui: Ui,
    list: Vec<Inquiry>,
    categories: Vec<Opt>,
}

async fn inquiries(State(state): State<AppState>, m: Member) -> AppResult {
    let c = state.pool.get().await?;
    let list = all(&c, "SELECT title, common.fn_code_name('FAQ_CATEGORY', inquiry_category) AS category, body, asked_at, answer, answered_at FROM digital.inquiry WHERE customer_id = $1 ORDER BY asked_at DESC, inquiry_id DESC LIMIT 50", &[&m.me.customer_id]).await?;
    render(InquiriesPage { categories: state.codes.options("FAQ_CATEGORY", "01"), ui: m.ui.titled("1:1 문의"), list })
}

async fn ask(State(state): State<AppState>, m: Member, Form(params): Form<Params>) -> AppResult {
    let input = Input(&params);
    let category = input.code(&state.codes, "FAQ_CATEGORY", "category", "분류")?;
    let (title, body) = (input.text("title", "제목", 100)?, input.text("body", "내용", 2000)?);
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, SELF_SERVICE).await?;
    // 같은 고객이 한꺼번에 많이 올리지 못하게 한다
    exec(&tx, "SELECT 1 FROM digital.online_account WHERE account_id = $1 FOR UPDATE", &[&m.me.account_id]).await?;
    let waiting: i64 =
        value(&tx, "SELECT count(*) FROM digital.inquiry WHERE customer_id = $1 AND inquiry_status = '01'", &[&m.me.customer_id]).await?;
    if waiting >= 10 {
        return rule("답변을 기다리는 문의가 10건입니다. 답변을 받은 뒤 새로 남겨 주세요.");
    }
    exec(&tx, "INSERT INTO digital.inquiry (customer_id, inquiry_category, title, body, asked_at) VALUES ($1, $2, $3, $4, common.fn_business_now())", &[&m.me.customer_id, &category, &title, &body]).await?;
    tx.commit().await?;
    Ok(Redirect::to("/my/inquiries?done=inquired").into_response())
}

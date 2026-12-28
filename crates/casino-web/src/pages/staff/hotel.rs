//! 객실 현황, 예약, 입실, 고객계정, 퇴실

use askama::Template;
use axum::extract::{Path, Query, State};
use axum::{Form, Router, routing};
use chrono::Days;

use super::{PAGE, done, page_of, property};
use crate::AppState;
use crate::auth::{ClientIp, Duty, Look, log_access};
use crate::db::{all, begin, value_opt};
use crate::domain::guest;
use crate::domain::hotel::{self, InHouse, Offer, Reservation};
use crate::domain::{Input, Params};
use crate::error::{AppError, AppResult, rule};
use crate::grid::{Grid, grid};
use crate::row_struct;
use crate::view::{Desk, Opt, Ui, encode_query, filters, render};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/staff/hotel", routing::get(board))
        .route("/staff/hotel/reservations", routing::get(list))
        .route("/staff/hotel/reservations/new", routing::get(form).post(book))
        .route("/staff/hotel/guests", routing::post(register))
        .route("/staff/hotel/reservations/{id}", routing::get(show))
        .route("/staff/hotel/reservations/{id}/cancel", routing::post(cancel))
        .route("/staff/hotel/reservations/{id}/check-in", routing::post(check_in))
        .route("/staff/hotel/stays/{id}", routing::get(stay))
        .route("/staff/hotel/stays/{id}/{action}", routing::post(act))
        .route("/staff/hotel/rooms/{id}", routing::post(room))
}

row_struct! {
    struct Room {
        room_id: i32,
        room_no: String,
        floor: i32,
        type_name: String,
        status: String,
        status_name: String,
        stay_id: Option<i64>,
        guest: Option<String>,
        due_out: bool,
    }
}

impl Room {
    fn class(&self) -> &'static str {
        match self.status.as_str() {
            "01" => "ready",
            "02" => "dirty",
            "03" => "in",
            _ => "out",
        }
    }
}

struct Floor {
    no: i32,
    rooms: Vec<Room>,
}

#[derive(Template)]
#[template(path = "staff/hotel.html")]
struct BoardPage {
    ui: Ui,
    property: String,
    tabs: Vec<Opt>,
    floors: Vec<Floor>,
    dirty: Vec<Room>,
    out: Vec<Room>,
    counts: [usize; 4],
    arrivals: Grid,
    departures: Grid,
}

async fn board(State(state): State<AppState>, desk: Desk, Query(params): Query<Params>) -> AppResult {
    desk.staff.require(Duty::Hotel)?;
    let (p, tabs) = property(&state, &desk.staff, &params, true);
    if p.is_empty() {
        return Err(AppError::NotFound);
    }
    let c = state.pool.get().await?;
    let rooms: Vec<Room> = all(
        &c,
        "SELECT room_id, room_no, floor_no::int AS floor, type_name, room_status AS status, room_status_name AS status_name, stay_id, customer_name AS guest, COALESCE(planned_departure_date <= common.fn_business_date(), false) AS due_out FROM hotel.v_room_board WHERE property_code = $1 ORDER BY floor_no DESC, room_no",
        &[&p],
    )
    .await?;
    let count = |s: &str| rooms.iter().filter(|r| r.status == s).count();
    let counts = [count("03"), count("01"), count("02"), count("04")];
    let pick = |s: &str| rooms.iter().filter(|r| r.status == s).cloned().collect::<Vec<_>>();
    let (dirty, out) = (pick("02"), pick("04"));
    let mut floors: Vec<Floor> = Vec::new();
    for r in rooms {
        match floors.last_mut().filter(|f| f.no == r.floor) {
            Some(f) => f.rooms.push(r),
            None => floors.push(Floor { no: r.floor, rooms: vec![r] }),
        }
    }
    let arrivals = grid(
        &c,
        "SELECT '/staff/hotel/reservations/' || r.reservation_id || ' ' || r.reservation_no AS \"예약번호|link\", c.customer_name AS \"성명\", COALESCE(tr.tier_name, '') AS \"등급\", t.type_name AS \"객실\", r.departure_date - r.arrival_date AS \"박|num\", common.fn_code_name('RESERVATION_CHANNEL', r.channel_code) AS \"채널\", r.request_note AS \"요청\" \
           FROM hotel.reservation r JOIN customer.customer c USING (customer_id) JOIN hotel.room_type t USING (room_type_id) LEFT JOIN customer.membership m USING (customer_id) LEFT JOIN customer.tier tr USING (tier_code) \
          WHERE r.property_code = $1 AND r.arrival_date = common.fn_business_date() AND r.reservation_status = '01' ORDER BY m.tier_code DESC NULLS LAST, r.reservation_no LIMIT 100",
        &[&p],
    )
    .await?
    .titled("오늘 도착할 예약")
    .or("도착할 예약이 모두 입실했습니다.");
    let departures = grid(
        &c,
        "SELECT '/staff/hotel/stays/' || s.stay_id || ' ' || rm.room_no AS \"객실|link\", c.customer_name AS \"성명\", s.check_in_date AS \"입실일\", b.balance AS \"남은 금액|won\" FROM hotel.stay s JOIN hotel.room rm USING (room_id) JOIN customer.customer c USING (customer_id) JOIN hotel.v_folio_balance b USING (stay_id) \
          WHERE s.property_code = $1 AND s.stay_status = '01' AND s.planned_departure_date <= common.fn_business_date() ORDER BY rm.room_no",
        &[&p],
    )
    .await?
    .titled("오늘 떠날 손님")
    .or("떠날 손님이 모두 퇴실했습니다.");
    render(BoardPage { ui: desk.ui.titled("객실과 예약"), property: p, tabs, floors, dirty, out, counts, arrivals, departures })
}

async fn room(State(state): State<AppState>, desk: Desk, Path(id): Path<i32>, Form(params): Form<Params>) -> AppResult {
    desk.staff.require(Duty::Hotel)?;
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    let action = params.get("action").map_or("", String::as_str).to_string();
    let p = hotel::set_room(&tx, id, &action).await?;
    desk.staff.require_at(Duty::Hotel, &p)?;
    tx.commit().await?;
    done(format!("/staff/hotel?p={p}"), if action == "out" { "roomout" } else { "roomready" })
}

#[derive(Template)]
#[template(path = "staff/reservations.html")]
struct ListPage {
    ui: Ui,
    tabs: Vec<Opt>,
    property: String,
    query: String,
    status: Vec<Opt>,
    grid: Grid,
    page: i64,
    more: bool,
    keep: String,
}

async fn list(State(state): State<AppState>, desk: Desk, Query(params): Query<Params>) -> AppResult {
    desk.staff.require(Duty::Hotel)?;
    let (p, tabs) = property(&state, &desk.staff, &params, true);
    let query = params.get("q").map_or("", |q| q.trim()).to_string();
    let status = params.get("status").cloned().unwrap_or_else(|| "01".into());
    let page = page_of(&params);
    let c = state.pool.get().await?;
    let mut list = grid(
        &c,
        "SELECT '/staff/hotel/reservations/' || r.reservation_id || ' ' || r.reservation_no AS \"예약번호|link\", c.customer_name AS \"성명\", t.type_name AS \"객실\", r.arrival_date AS \"도착\", r.departure_date AS \"출발\", r.guest_count AS \"인원|num\", common.fn_code_name('RESERVATION_CHANNEL', r.channel_code) AS \"채널\", r.room_amount AS \"객실료|won\", \
                CASE r.reservation_status WHEN '01' THEN 'good ' WHEN '02' THEN 'warn ' WHEN '05' THEN 'bad ' ELSE 'off ' END || common.fn_code_name('RESERVATION_STATUS', r.reservation_status) AS \"상태|tag\" \
           FROM hotel.reservation r JOIN customer.customer c USING (customer_id) JOIN hotel.room_type t USING (room_type_id) \
          WHERE r.property_code = $1 AND CASE WHEN $2 <> '' THEN r.reservation_no = upper($2) OR r.external_no = upper($2) OR c.customer_no = upper($2) OR c.customer_name LIKE upper($2) || '%' ELSE r.reservation_status = $3 AND (r.reservation_status <> '01' OR r.arrival_date >= common.fn_business_date()) END \
          ORDER BY CASE WHEN r.reservation_status = '01' THEN r.arrival_date END, r.arrival_date DESC, r.reservation_id LIMIT $4 OFFSET $5",
        &[&p, &query, &status, &(PAGE + 1), &((page - 1) * PAGE)],
    )
    .await?
    .or("조건에 맞는 예약이 없습니다.");
    let more = list.take_page(PAGE);
    render(ListPage {
        keep: format!("p={p}&status={status}&q={}&", encode_query(&query)),
        status: state.codes.options("RESERVATION_STATUS", &status),
        ui: desk.ui.titled("예약 조회"),
        tabs,
        property: p,
        query,
        grid: list,
        page,
        more,
    })
}

#[derive(Template)]
#[template(path = "staff/reservation.html")]
struct ShowPage {
    ui: Ui,
    r: Reservation,
    rooms: Vec<Opt>,
    arriving: bool,
}

async fn show(State(state): State<AppState>, desk: Desk, Path(id): Path<i64>, ClientIp(ip): ClientIp) -> AppResult {
    desk.staff.require(Duty::Hotel)?;
    let c = state.pool.get().await?;
    let r = hotel::reservation(&c, id).await?.ok_or(AppError::NotFound)?;
    desk.staff.require_at(Duty::Hotel, &r.property_code)?;
    row_struct! {
        struct Free {
            room_id: i32,
            room_no: String,
        }
    }
    let arriving = r.status == "01" && r.arrival == desk.ui.today;
    let free: Vec<Free> = if arriving {
        all(&c, "SELECT room_id, room_no FROM hotel.room WHERE property_code = $1 AND room_type_id = $2 AND room_status = '01' ORDER BY room_no", &[&r.property_code, &r.room_type_id]).await?
    } else {
        Vec::new()
    };
    drop(c);
    log_access(&state, &desk.staff, Look { customer_id: Some(r.customer_id), kind: "01", purpose: "03", menu: "hotel" }, ip).await?;
    render(ShowPage {
        rooms: free.into_iter().map(|f| Opt { value: f.room_id.to_string(), label: format!("{}호", f.room_no), selected: false }).collect(),
        ui: desk.ui.titled("예약"),
        r,
        arriving,
    })
}

async fn cancel(State(state): State<AppState>, desk: Desk, Path(id): Path<i64>) -> AppResult {
    desk.staff.require(Duty::Hotel)?;
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    let r = hotel::cancel(&tx, id, false).await?;
    desk.staff.require_at(Duty::Hotel, &r.property_code)?;
    tx.commit().await?;
    done(format!("/staff/hotel/reservations/{id}"), "canceled")
}

async fn check_in(State(state): State<AppState>, desk: Desk, Path(id): Path<i64>, Form(params): Form<Params>) -> AppResult {
    desk.staff.require(Duty::Hotel)?;
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    let r = hotel::reservation(&tx, id).await?.ok_or(AppError::NotFound)?;
    desk.staff.require_at(Duty::Hotel, &r.property_code)?;
    let stay = hotel::check_in(&tx, id, Input(&params).id32("room_id")?, &desk.staff.user_id).await?;
    tx.commit().await?;
    done(format!("/staff/hotel/stays/{stay}"), "checkedin")
}

row_struct! {
    struct Person {
        customer_id: i64,
        customer_no: String,
        customer_name: String,
        country_name: String,
        mobile: Option<String>,
        tier_name: Option<String>,
        last_stay: Option<chrono::NaiveDate>,
    }
}

#[derive(Template)]
#[template(path = "staff/reservation_new.html")]
struct NewPage {
    ui: Ui,
    property: String,
    tabs: Vec<Opt>,
    query: String,
    guest: Option<Person>,
    /// 이름이 같은 손님이 여럿이면 고르게 한다
    people: Vec<Person>,
    /// 찾는 손님이 없을 때 새로 등록하는 양식의 국적 목록
    newcomer: Option<Vec<Opt>>,
    problem: Option<String>,
    from: String,
    to: String,
    guests: String,
    offers: Vec<Offer>,
}

/// 전화나 현장에서 받는 예약
async fn form(State(state): State<AppState>, desk: Desk, Query(params): Query<Params>, ClientIp(ip): ClientIp) -> AppResult {
    desk.staff.require(Duty::Hotel)?;
    let (p, tabs) = property(&state, &desk.staff, &params, true);
    let input = Input(&params);
    let query = input.get("customer").to_string();
    let today = desk.ui.today;
    let or = |key: &str, v: String| input.opt(key).unwrap_or(v);
    let (from, to, guests) = (or("from", today.to_string()), or("to", (today + Days::new(1)).to_string()), or("guests", "2".into()));
    let c = state.pool.get().await?;
    let mut page = NewPage {
        ui: desk.ui.titled("새 예약"),
        property: p.clone(),
        tabs,
        query: query.clone(),
        guest: None,
        people: Vec::new(),
        newcomer: None,
        problem: None,
        from: from.clone(),
        to: to.clone(),
        guests: guests.clone(),
        offers: Vec::new(),
    };
    if query.is_empty() {
        return render(page);
    }
    let mobile = guest::normalize_mobile(&query).unwrap_or_else(|| query.clone());
    let mut people: Vec<Person> = all(
        &c,
        "SELECT c.customer_id, c.customer_no, c.customer_name, n.country_name, c.mobile_no AS mobile, t.tier_name, (SELECT max(s.check_in_date) FROM hotel.stay s WHERE s.customer_id = c.customer_id) AS last_stay \
           FROM customer.customer c JOIN common.country n ON n.country_code = c.nationality_code LEFT JOIN customer.membership m USING (customer_id) LEFT JOIN customer.tier t USING (tier_code) \
          WHERE c.customer_status <> '03' AND (c.customer_no = upper($1) OR c.customer_name = upper($1) OR c.mobile_no = $2) ORDER BY last_stay DESC NULLS LAST, c.customer_id LIMIT 20",
        &[&query, &mobile],
    )
    .await?;
    if people.is_empty() {
        page.problem = Some("찾는 손님이 없습니다. 처음 온 손님이면 아래에 등록해 주세요.".into());
        page.newcomer = Some(super::admission::countries(&c, false).await?);
        return render(page);
    }
    let single = if people.len() == 1 { people.pop() } else { None };
    if let Some(g) = &single {
        let wanted: Params = [("from".to_string(), from), ("to".to_string(), to), ("guests".to_string(), guests)].into();
        match hotel::read_stay(&Input(&wanted), today) {
            Ok(stay) => {
                page.offers = hotel::offers(&c, Some(&p), None, &stay, hotel::member_discount(&c, g.customer_id).await?).await?;
            }
            Err(AppError::Rule(m)) => page.problem = Some(m),
            Err(e) => return Err(e),
        }
    }
    drop(c);
    log_access(
        &state,
        &desk.staff,
        Look { customer_id: single.as_ref().map(|g| g.customer_id), kind: "01", purpose: "03", menu: "hotel" },
        ip,
    )
    .await?;
    page.people = people;
    page.guest = single;
    render(page)
}

/// 처음 온 손님을 등록하고 객실 고르기로 돌아간다
async fn register(State(state): State<AppState>, desk: Desk, Form(params): Form<Params>) -> AppResult {
    desk.staff.require(Duty::Hotel)?;
    let input = Input(&params);
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    let no = guest::register(&tx, &input).await?;
    tx.commit().await?;
    let keep = |key: &str| encode_query(input.get(key));
    done(
        format!(
            "/staff/hotel/reservations/new?p={}&customer={no}&from={}&to={}&guests={}",
            keep("p"),
            keep("from"),
            keep("to"),
            keep("guests")
        ),
        "guestnew",
    )
}

async fn book(State(state): State<AppState>, desk: Desk, Form(params): Form<Params>) -> AppResult {
    desk.staff.require(Duty::Hotel)?;
    let input = Input(&params);
    let (guest, room_type) = (input.id("customer_id")?, input.id32("room_type")?);
    let stay = hotel::read_stay(&input, desk.ui.today)?;
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    let p: String = value_opt::<String>(&tx, "SELECT property_code::text FROM hotel.room_type WHERE room_type_id = $1", &[&room_type])
        .await?
        .ok_or(AppError::NotFound)?;
    desk.staff.require_at(Duty::Hotel, &p)?;
    let channel = if stay.from == desk.ui.today { "06" } else { "02" };
    let id = hotel::book(&tx, guest, room_type, &stay, channel, input.opt("note")).await?;
    tx.commit().await?;
    done(format!("/staff/hotel/reservations/{id}"), "booked")
}

row_struct! {
    struct Line {
        day: chrono::NaiveDate,
        kind: String,
        description: String,
        net: i64,
        vat: i64,
        amount: i64,
        balance: i64,
    }
}

#[derive(Template)]
#[template(path = "staff/stay.html")]
struct StayPage {
    ui: Ui,
    s: InHouse,
    lines: Vec<Line>,
    payable: i64,
}

async fn stay(State(state): State<AppState>, desk: Desk, Path(id): Path<i64>, ClientIp(ip): ClientIp) -> AppResult {
    desk.staff.require(Duty::Hotel)?;
    let c = state.pool.get().await?;
    let s = hotel::in_house(&c, id).await?.ok_or(AppError::NotFound)?;
    desk.staff.require_at(Duty::Hotel, &s.property_code)?;
    let lines = all(
        &c,
        "SELECT l.business_date AS day, common.fn_code_name('FOLIO_LINE_TYPE', l.line_type) AS kind, l.description, l.net_amount::bigint AS net, l.vat_amount::bigint AS vat, l.amount::bigint AS amount, sum(l.amount) OVER (ORDER BY l.business_date, l.posted_at, l.line_id)::bigint AS balance FROM hotel.folio_line l WHERE l.folio_id = $1 AND l.business_date >= $2 ORDER BY l.business_date, l.posted_at, l.line_id",
        &[&s.folio_id, &s.check_in],
    )
    .await?;
    drop(c);
    log_access(&state, &desk.staff, Look { customer_id: Some(s.customer_id), kind: "01", purpose: "03", menu: "hotel" }, ip).await?;
    render(StayPage { payable: (s.balance - s.comp_due).max(0), ui: desk.ui.titled(format!("{}호 고객계정", s.room_no)), s, lines })
}

async fn act(State(state): State<AppState>, desk: Desk, Path((id, action)): Path<(i64, String)>, Form(params): Form<Params>) -> AppResult {
    desk.staff.require(Duty::Hotel)?;
    let input = Input(&params);
    let user = &desk.staff.user_id;
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, user).await?;
    let s = hotel::in_house(&tx, id).await?.ok_or(AppError::NotFound)?;
    desk.staff.require_at(Duty::Hotel, &s.property_code)?;
    let code = match action.as_str() {
        "charge" => hotel::charge(&tx, &input, id, user).await.map(|()| "charged")?,
        "pay" => hotel::pay(&tx, &state.codes, &input, id, user).await.map(|()| "paid")?,
        "check-out" => hotel::check_out(&tx, id, user).await.map(|_| "checkedout")?,
        _ => return rule("없는 처리입니다."),
    };
    tx.commit().await?;
    done(format!("/staff/hotel/stays/{id}"), code)
}

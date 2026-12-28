//! 첫 화면, 객실 찾기와 예약, 식음·시설, 멤버십, 카지노 이용 안내, 고객센터

use askama::Template;
use axum::extract::{Path, Query, State};
use axum::response::{IntoResponse, Redirect};
use axum::{Form, Router, routing};
use chrono::{DateTime, Datelike, Days, Months, NaiveDate, Timelike, Utc, Weekday};
use deadpool_postgres::GenericClient;

use crate::AppState;
use crate::db::{SELF_SERVICE, all, begin, opt, value};
use crate::domain::hotel::{self, Offer, Stay};
use crate::domain::{Input, Params, guest};
use crate::error::{AppError, AppResult, rule};
use crate::row_struct;
use crate::scene::{self, DayRow};
use crate::view::{Member, Opt, Ui, Visit, encode_query, filters, options, render, render_invalid, seoul};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/", routing::get(home))
        .route("/rooms", routing::get(rooms))
        .route("/rooms/{id}", routing::get(room))
        .route("/rooms/{id}/book", routing::post(book))
        .route("/facilities", routing::get(facilities))
        .route("/membership", routing::get(membership))
        .route("/casino", routing::get(casino))
        .route("/casino/limit", routing::post(limit))
        .route("/support", routing::get(support))
        .route("/notices/{id}", routing::get(notice))
}

/// 업무 시각의 시와 분. 풍경의 하늘빛과 영업 중 표시에 쓴다
async fn clock(c: &impl GenericClient) -> anyhow::Result<(u32, u32)> {
    let now: DateTime<Utc> = value(c, "SELECT common.fn_business_now()", &[]).await?;
    let t = seoul(now);
    Ok((t.hour(), t.minute()))
}

fn hotels(state: &AppState, current: &str) -> Vec<Opt> {
    options(state.codes.properties.iter().filter(|p| p.hotel).map(|p| (&p.code, &p.full_name)), current)
}

fn guests(current: i16) -> Vec<Opt> {
    options((1..=6).map(|n| (n.to_string(), format!("{n}명"))), &current.to_string())
}

row_struct! {
    pub struct Notice {
        pub notice_id: i32,
        pub title: String,
        pub published: NaiveDate,
        pub pinned: bool,
    }
}

async fn notices(c: &impl GenericClient, limit: i64) -> anyhow::Result<Vec<Notice>> {
    all(c, "SELECT notice_id, title, published_date AS published, pinned_yn = 'Y' AS pinned FROM digital.notice WHERE published_date <= common.fn_business_date() ORDER BY pinned_yn DESC, published_date DESC LIMIT $1", &[&limit]).await
}

row_struct! {
    struct Place {
        property_code: String,
        name: String,
        kind: String,
        hours: String,
        capacity: Option<i32>,
        description: String,
        facility_type: String,
    }
}

impl Place {
    /// 클럽은 금요일과 토요일에만 연다
    fn opens_on(&self, day: NaiveDate) -> bool {
        self.facility_type != "03" || matches!(day.weekday(), Weekday::Fri | Weekday::Sat)
    }
}

/// 호텔이 있는 사업장의 업장만 보여 준다. 카지노 고객 라운지는 빠진다
async fn places(c: &impl GenericClient) -> anyhow::Result<Vec<Place>> {
    all(
        c,
        "SELECT f.property_code::text AS property_code, f.facility_name AS name, common.fn_code_name('FACILITY_TYPE', f.facility_type) AS kind, COALESCE(f.open_hours, '') AS hours, f.capacity, COALESCE(f.description, '') AS description, f.facility_type \
           FROM resort.facility f JOIN resort.property p USING (property_code) WHERE p.hotel_yn = 'Y' AND f.facility_status = '01' ORDER BY p.sort_order, f.facility_type, f.facility_id",
        &[],
    )
    .await
}

// ---------------------------------------------------------------------------
// 첫 화면
// ---------------------------------------------------------------------------

#[derive(Template)]
#[template(path = "home.html")]
struct Home {
    ui: Ui,
    pane: String,
    hotels: Vec<Opt>,
    guests: Vec<Opt>,
    from: NaiveDate,
    to: NaiveDate,
    rooms: Vec<Card>,
    day: Vec<DayRow>,
    notices: Vec<Notice>,
}

/// 객실유형 하나를 풍경과 함께 보여 주는 카드
struct Card {
    id: i32,
    name: String,
    property: String,
    view: String,
    pane: String,
    price: i64,
}

async fn home(State(state): State<AppState>, Visit(ui): Visit) -> AppResult {
    let c = state.pool.get().await?;
    let (hour, minute) = clock(&c).await?;
    row_struct! {
        struct Kind {
            id: i32,
            name: String,
            property: String,
            view: String,
            price: i64,
        }
    }
    // 앞으로 30일 가운데 가장 싼 날의 요금(부가세 포함)
    let kinds: Vec<Kind> = all(
        &c,
        "SELECT t.room_type_id AS id, t.type_name AS name, p.short_name AS property, t.view_name AS view, round(min(r.rate_amount) * 1.1)::bigint AS price FROM hotel.room_type t JOIN resort.property p USING (property_code) \
           JOIN hotel.rate_calendar r ON r.room_type_id = t.room_type_id AND r.closed_yn = 'N' AND r.stay_date BETWEEN common.fn_business_date() AND common.fn_business_date() + 30 GROUP BY t.room_type_id, p.property_code ORDER BY t.sort_order, p.sort_order",
        &[],
    )
    .await?;
    let day = places(&c)
        .await?
        .into_iter()
        .filter(|p| p.property_code == "ICN" && p.hours.contains('~'))
        .map(|p| scene::day_row(&p.name, &p.hours, p.opens_on(ui.today), hour, minute))
        .collect();
    render(Home {
        pane: scene::window("바다", hour),
        hotels: hotels(&state, "ICN"),
        guests: guests(2),
        from: ui.today + Days::new(1),
        to: ui.today + Days::new(2),
        rooms: kinds
            .into_iter()
            .map(|k| Card {
                pane: scene::window(&k.view, hour),
                id: k.id,
                name: k.name,
                property: k.property,
                view: k.view,
                price: k.price,
            })
            .collect(),
        day,
        notices: notices(&c, 4).await?,
        ui,
    })
}

// ---------------------------------------------------------------------------
// 객실
// ---------------------------------------------------------------------------

/// 화면에서 고른 숙박. 비어 있거나 잘못된 날짜면 내일 하룻밤으로 둔다
fn stay_or_default(params: &Params, today: NaiveDate) -> (Stay, Option<String>) {
    let tomorrow = Stay { from: today + Days::new(1), to: today + Days::new(2), guests: 2 };
    if !params.contains_key("from") {
        return (tomorrow, None);
    }
    match hotel::read_stay(&Input(params), today) {
        Ok(stay) => (stay, None),
        Err(AppError::Rule(m)) => (tomorrow, Some(m)),
        Err(_) => (tomorrow, None),
    }
}

struct Found {
    offer: Offer,
    pane: String,
}

#[derive(Template)]
#[template(path = "rooms.html")]
struct Rooms {
    ui: Ui,
    hotels: Vec<Opt>,
    guests: Vec<Opt>,
    stay: Stay,
    problem: Option<String>,
    list: Vec<Found>,
    discount: f64,
}

async fn discount_of(c: &impl GenericClient, ui: &Ui) -> anyhow::Result<f64> {
    match &ui.customer {
        Some(me) => hotel::member_discount(c, me.customer_id).await,
        None => Ok(0.0),
    }
}

async fn rooms(State(state): State<AppState>, Visit(ui): Visit, Query(params): Query<Params>) -> AppResult {
    let c = state.pool.get().await?;
    let (hour, _) = clock(&c).await?;
    let (stay, problem) = stay_or_default(&params, ui.today);
    let property = params.get("p").filter(|p| state.codes.property(p).is_some_and(|x| x.hotel)).cloned();
    let discount = discount_of(&c, &ui).await?;
    let list = hotel::offers(&c, property.as_deref(), None, &stay, discount).await?;
    let mut choices = options([("", "모든 호텔")], property.as_deref().unwrap_or(""));
    choices.extend(hotels(&state, property.as_deref().unwrap_or("")));
    render(Rooms {
        hotels: choices,
        guests: guests(stay.guests),
        list: list.into_iter().map(|offer| Found { pane: scene::window(&offer.view_name, hour), offer }).collect(),
        problem,
        stay,
        discount: discount * 100.0,
        ui: ui.titled("객실 예약"),
    })
}

row_struct! {
    struct Kind {
        room_type_id: i32,
        property_name: String,
        type_name: String,
        area: f64,
        max_guests: i16,
        bed: String,
        view: String,
        description: String,
    }
}

row_struct! {
    struct Night {
        date: NaiveDate,
        rate: Option<i64>,
        left_rooms: i64,
    }
}

/// 달력 한 칸
struct Cell {
    day: u32,
    price: String,
    full: bool,
    low: bool,
}

#[derive(Template)]
#[template(path = "room.html")]
struct Room {
    ui: Ui,
    k: Kind,
    pane: String,
    month: NaiveDate,
    /// 첫날 앞의 빈칸
    blanks: std::ops::Range<u32>,
    cells: Vec<Cell>,
    before: Option<String>,
    after: Option<String>,
    stay: Stay,
    guests: Vec<Opt>,
    offer: Option<Offer>,
    problem: Option<String>,
    note: String,
    discount: f64,
}

async fn kind(c: &impl GenericClient, id: i32) -> AppResult<Kind> {
    opt(
        c,
        "SELECT t.room_type_id, p.property_name, t.type_name, t.room_area::float8 AS area, t.max_guests, t.bed_type AS bed, t.view_name AS view, t.description FROM hotel.room_type t JOIN resort.property p USING (property_code) WHERE t.room_type_id = $1",
        &[&id],
    )
    .await?
    .ok_or(AppError::NotFound)
}

async fn room_page(state: &AppState, ui: Ui, id: i32, params: &Params, refused: Option<String>) -> AppResult {
    let c = state.pool.get().await?;
    let k = kind(&c, id).await?;
    let (hour, _) = clock(&c).await?;
    let (stay, wrong) = stay_or_default(params, ui.today);
    let first = |d: NaiveDate| d.with_day(1).expect("달의 첫날");
    let (oldest, newest) = (first(ui.today), first(ui.today + Months::new(11)));
    let month = params
        .get("month")
        .and_then(|m| NaiveDate::parse_from_str(&format!("{m}-01"), "%Y-%m-%d").ok())
        .unwrap_or_else(|| first(stay.from))
        .clamp(oldest, newest);
    let nights: Vec<Night> = all(
        &c,
        "SELECT d::date AS date, CASE WHEN r.closed_yn = 'N' AND d >= common.fn_business_date() THEN round(r.rate_amount * 1.1) END::bigint AS rate, \
                ((SELECT count(*) FROM hotel.room x WHERE x.room_type_id = $1 AND x.room_status <> '04') - (SELECT count(*) FROM hotel.reservation v WHERE v.room_type_id = $1 AND v.reservation_status IN ('01','02') AND v.arrival_date <= d AND v.departure_date > d))::bigint AS left_rooms \
           FROM generate_series($2::date, ($2::date + interval '1 month' - interval '1 day')::date, interval '1 day') d LEFT JOIN hotel.rate_calendar r ON r.room_type_id = $1 AND r.stay_date = d::date ORDER BY d",
        &[&id, &month],
    )
    .await?;
    let open = |n: &Night| n.rate.filter(|_| n.left_rooms > 0);
    let cheapest = nights.iter().filter_map(open).min();
    let cells = nights
        .iter()
        .map(|n| Cell {
            day: n.date.day(),
            price: match (open(n), n.date < ui.today) {
                (Some(p), _) => format!("{:.1}만", p as f64 / 10_000.0).replace(".0만", "만"),
                (None, true) => String::new(),
                _ => "마감".into(),
            },
            full: open(n).is_none(),
            low: open(n).is_some() && open(n) == cheapest,
        })
        .collect();
    let discount = discount_of(&c, &ui).await?;
    let mut problem = refused.or(wrong);
    if problem.is_none() && stay.guests > k.max_guests {
        problem = Some(format!("이 객실에는 {}명까지 묵을 수 있습니다.", k.max_guests));
    }
    let offer = hotel::offers(&c, None, Some(id), &stay, discount).await?.pop();
    let link =
        |m: NaiveDate| format!("/rooms/{id}?month={}&from={}&to={}&guests={}#calendar", m.format("%Y-%m"), stay.from, stay.to, stay.guests);
    let page = Room {
        pane: scene::window(&k.view, hour),
        blanks: 0..month.weekday().num_days_from_sunday(),
        before: (month > oldest).then(|| link(month - Months::new(1))),
        after: (month < newest).then(|| link(month + Months::new(1))),
        guests: guests(stay.guests).into_iter().take(k.max_guests as usize).collect(),
        note: params.get("note").cloned().unwrap_or_default(),
        discount: discount * 100.0,
        ui: ui.titled(k.type_name.clone()),
        k,
        month,
        cells,
        stay,
        offer,
        problem,
    };
    if page.problem.is_some() { render_invalid(page) } else { render(page) }
}

async fn room(State(state): State<AppState>, Visit(ui): Visit, Path(id): Path<i32>, Query(params): Query<Params>) -> AppResult {
    room_page(&state, ui, id, &params, None).await
}

/// 예약. 로그인하지 않았으면 로그인하고 같은 날짜로 돌아오게 한다
async fn book(State(state): State<AppState>, Visit(ui): Visit, Path(id): Path<i32>, Form(params): Form<Params>) -> AppResult {
    let Some(me) = ui.customer.clone() else {
        let mut pairs: Vec<_> = params
            .iter()
            .filter(|(k, _)| matches!(k.as_str(), "from" | "to" | "guests" | "note"))
            .map(|(k, v)| format!("{k}={}", encode_query(v)))
            .collect();
        pairs.sort();
        return Err(AppError::Login { staff: false, next: format!("/rooms/{id}?{}", pairs.join("&")) });
    };
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, SELF_SERVICE).await?;
    let made = async {
        let input = Input(&params);
        let stay = hotel::read_stay(&input, ui.today)?;
        if stay.guests > kind(&tx, id).await?.max_guests {
            return rule("이 객실에 묵을 수 있는 인원을 넘었습니다.");
        }
        if !params.contains_key("agree") {
            return rule("취소와 노쇼 규정에 동의해야 예약할 수 있습니다.");
        }
        let note = input.opt("note");
        if note.as_ref().is_some_and(|n| n.chars().count() > 300) {
            return rule("요청사항은 300자까지 적을 수 있습니다.");
        }
        hotel::book(&tx, me.customer_id, id, &stay, "01", note).await
    }
    .await;
    match made {
        Ok(reservation) => {
            tx.commit().await?;
            Ok(Redirect::to(&format!("/my/reservations/{reservation}?done=booked")).into_response())
        }
        Err(AppError::Rule(m)) => {
            drop(tx);
            drop(c);
            room_page(&state, ui, id, &params, Some(m)).await
        }
        Err(e) => Err(e),
    }
}

// ---------------------------------------------------------------------------
// 식음·시설, 멤버십
// ---------------------------------------------------------------------------

struct Spot {
    row: DayRow,
    timed: bool,
    kind: String,
    capacity: Option<i32>,
    description: String,
}

struct Site {
    name: String,
    spots: Vec<Spot>,
}

#[derive(Template)]
#[template(path = "facilities.html")]
struct Facilities {
    ui: Ui,
    sites: Vec<Site>,
    now: String,
}

async fn facilities(State(state): State<AppState>, Visit(ui): Visit) -> AppResult {
    let c = state.pool.get().await?;
    let (hour, minute) = clock(&c).await?;
    let mut sites: Vec<Site> =
        state.codes.properties.iter().filter(|p| p.hotel).map(|p| Site { name: p.full_name.clone(), spots: Vec::new() }).collect();
    let codes: Vec<&str> = state.codes.properties.iter().filter(|p| p.hotel).map(|p| p.code.as_str()).collect();
    for p in places(&c).await? {
        if let Some(i) = codes.iter().position(|c| *c == p.property_code) {
            sites[i].spots.push(Spot {
                row: scene::day_row(&p.name, &p.hours, p.opens_on(ui.today), hour, minute),
                timed: p.hours.contains('~') || p.hours == "24시간",
                kind: p.kind,
                capacity: p.capacity.filter(|_| p.facility_type != "05"),
                description: p.description,
            });
        }
    }
    render(Facilities { ui: ui.titled("식음·시설"), sites, now: format!("{hour:02}:{minute:02}") })
}

row_struct! {
    struct Tier {
        code: String,
        name: String,
        min_point: i32,
        discount: f64,
    }
}

struct TierCard {
    t: Tier,
    svg: String,
    mine: bool,
}

#[derive(Template)]
#[template(path = "membership.html")]
struct Membership {
    ui: Ui,
    tiers: Vec<TierCard>,
}

async fn membership(State(state): State<AppState>, Visit(ui): Visit) -> AppResult {
    let c = state.pool.get().await?;
    let list: Vec<Tier> = all(&c, "SELECT tier_code AS code, tier_name AS name, min_point, (room_discount_rate * 100)::float8 AS discount FROM customer.tier ORDER BY tier_code", &[]).await?;
    let mine = ui.customer.as_ref().and_then(|m| m.tier_name.clone());
    let tiers = list
        .into_iter()
        .map(|t| TierCard { svg: scene::tier(t.code.parse().unwrap_or(1)), mine: Some(&t.name) == mine.as_ref(), t })
        .collect();
    render(Membership { ui: ui.titled("멤버십"), tiers })
}

// ---------------------------------------------------------------------------
// 카지노 이용 안내. 이용을 권하는 말은 넣지 않는다
// ---------------------------------------------------------------------------

row_struct! {
    struct Limit {
        kind: String,
        start_date: NaiveDate,
        end_date: Option<NaiveDate>,
    }
}

#[derive(Template)]
#[template(path = "casino.html")]
struct Casino {
    ui: Ui,
    places: Vec<(String, String)>,
    limit: Option<Limit>,
}

async fn casino(State(state): State<AppState>, Visit(ui): Visit) -> AppResult {
    let c = state.pool.get().await?;
    row_struct! {
        struct Place {
            name: String,
            region: String,
        }
    }
    let places: Vec<Place> =
        all(&c, "SELECT property_name AS name, region_name AS region FROM resort.property ORDER BY sort_order", &[]).await?;
    let limit = match &ui.customer {
        Some(me) => {
            opt(
                &c,
                "SELECT common.fn_code_name('EXCLUSION_TYPE', exclusion_type) AS kind, start_date, end_date FROM customer.exclusion WHERE customer_id = $1 AND exclusion_status = '01' AND COALESCE(end_date, DATE 'infinity') >= common.fn_business_date() ORDER BY end_date DESC NULLS FIRST LIMIT 1",
                &[&me.customer_id],
            )
            .await?
        }
        None => None,
    };
    render(Casino { ui: ui.titled("카지노 이용 안내"), places: places.into_iter().map(|p| (p.name, p.region)).collect(), limit })
}

async fn limit(State(state): State<AppState>, m: Member, Form(params): Form<Params>) -> AppResult {
    if !m.me.casino_member {
        return rule("카지노에 들어갈 수 있는 고객으로 등록되어 있지 않습니다. 등록하지 않은 고객은 신청하지 않아도 들어갈 수 없습니다.");
    }
    let months = Input(&params).count("months", "기간")? as i32;
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, SELF_SERVICE).await?;
    guest::exclude_self(&tx, m.me.customer_id, months).await?;
    tx.commit().await?;
    Ok(Redirect::to("/casino?done=excluded#limit").into_response())
}

// ---------------------------------------------------------------------------
// 고객센터
// ---------------------------------------------------------------------------

row_struct! {
    struct Faq {
        category: String,
        question: String,
        answer: String,
    }
}

struct Topic {
    name: String,
    list: Vec<Faq>,
}

#[derive(Template)]
#[template(path = "support.html")]
struct Support {
    ui: Ui,
    topics: Vec<Topic>,
    notices: Vec<Notice>,
}

async fn support(State(state): State<AppState>, Visit(ui): Visit) -> AppResult {
    let c = state.pool.get().await?;
    let mut topics: Vec<Topic> = Vec::new();
    for f in all::<Faq>(&c, "SELECT common.fn_code_name('FAQ_CATEGORY', faq_category) AS category, question, answer FROM digital.faq ORDER BY faq_category, sort_order", &[]).await? {
        match topics.last_mut() {
            Some(t) if t.name == f.category => t.list.push(f),
            _ => topics.push(Topic { name: f.category.clone(), list: vec![f] }),
        }
    }
    render(Support { ui: ui.titled("고객센터"), topics, notices: notices(&c, 20).await? })
}

#[derive(Template)]
#[template(path = "notice.html")]
struct NoticePage {
    ui: Ui,
    n: Notice,
    body: String,
}

async fn notice(State(state): State<AppState>, Visit(ui): Visit, Path(id): Path<i32>) -> AppResult {
    let c = state.pool.get().await?;
    let n: Notice = opt(&c, "SELECT notice_id, title, published_date AS published, pinned_yn = 'Y' AS pinned FROM digital.notice WHERE notice_id = $1 AND published_date <= common.fn_business_date()", &[&id]).await?.ok_or(AppError::NotFound)?;
    let body: String = value(&c, "SELECT body FROM digital.notice WHERE notice_id = $1", &[&id]).await?;
    render(NoticePage { ui: ui.titled(n.title.clone()), n, body })
}

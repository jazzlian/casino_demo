//! 호텔: 빈 객실과 요금, 예약, 입실, 고객계정, 퇴실, 야간감사

use chrono::{DateTime, Days, NaiveDate, Utc};
use deadpool_postgres::{GenericClient, Transaction};

use super::codes::Codes;
use super::{Input, next_id, param, queue_up, today};
use crate::db::{all, exec, one, opt, value, value_opt};
use crate::error::{AppError, AppResult, rule};
use crate::row_struct;
use crate::view::comma;

/// 한 번에 예약할 수 있는 최대 박수
pub const MAX_NIGHTS: i64 = 14;

row_struct! {
    pub struct Offer {
        pub room_type_id: i32,
        pub property_code: String,
        pub property_name: String,
        pub type_name: String,
        pub room_area: f64,
        pub max_guests: i16,
        pub bed_type: String,
        pub view_name: String,
        pub description: String,
        /// 할인 전 전체 금액(부가세 별도)
        pub gross: i64,
        /// 할인한 전체 금액(부가세 별도)
        pub net: i64,
        /// 기간 내내 비어 있는 객실 수
        pub left_rooms: i64,
        pub nights: i64,
    }
}

impl Offer {
    pub fn vat(&self) -> i64 {
        // 야간감사가 하루씩 올리는 부가세 합과 맞도록 박마다 반올림하지 않고 10% 로 보여 준다
        (self.net as f64 * 0.1).round() as i64
    }
    pub fn total(&self) -> i64 {
        self.net + self.vat()
    }
    pub fn per_night(&self) -> i64 {
        self.net / self.nights.max(1)
    }
}

pub struct Stay {
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub guests: i16,
}

/// 기간과 인원에 맞는 객실유형. 판매를 닫은 날이 하루라도 끼면 나오지 않는다
pub async fn offers(
    c: &impl GenericClient,
    property: Option<&str>,
    room_type: Option<i32>,
    stay: &Stay,
    discount: f64,
) -> anyhow::Result<Vec<Offer>> {
    all(
        c,
        "SELECT t.room_type_id, t.property_code::text AS property_code, p.property_name, t.type_name, t.room_area::float8 AS room_area, t.max_guests, t.bed_type, t.view_name, t.description, \
                r.gross::bigint AS gross, r.net::bigint AS net, ($4::date - $3::date)::bigint AS nights, \
                ((SELECT count(*) FROM hotel.room x WHERE x.room_type_id = t.room_type_id AND x.room_status <> '04') - \
                 (SELECT COALESCE(max(n), 0) FROM (SELECT count(v.reservation_id) AS n FROM generate_series($3::date, $4::date - 1, interval '1 day') d \
                     LEFT JOIN hotel.reservation v ON v.room_type_id = t.room_type_id AND v.reservation_status IN ('01','02') AND v.arrival_date <= d AND v.departure_date > d GROUP BY d) b))::bigint AS left_rooms \
           FROM hotel.room_type t JOIN resort.property p USING (property_code) \
           JOIN LATERAL (SELECT count(*) AS days, sum(rate_amount) AS gross, sum(round(rate_amount * (1 - $6::float8::numeric), -2)) AS net FROM hotel.rate_calendar c \
                          WHERE c.room_type_id = t.room_type_id AND c.stay_date >= $3 AND c.stay_date < $4 AND c.closed_yn = 'N') r ON r.days = $4::date - $3::date \
          WHERE ($1::text IS NULL OR t.property_code = $1) AND ($2::int IS NULL OR t.room_type_id = $2) AND t.max_guests >= $5 ORDER BY p.sort_order, t.sort_order",
        &[&property, &room_type, &stay.from, &stay.to, &stay.guests, &discount],
    )
    .await
}

/// 회원 등급의 객실 할인율
pub async fn member_discount(c: &impl GenericClient, customer_id: i64) -> anyhow::Result<f64> {
    Ok(value_opt::<f64>(
        c,
        "SELECT t.room_discount_rate::float8 FROM customer.membership m JOIN customer.tier t USING (tier_code) WHERE m.customer_id = $1",
        &[&customer_id],
    )
    .await?
    .unwrap_or(0.0))
}

pub fn read_stay(input: &Input<'_>, today: NaiveDate) -> AppResult<Stay> {
    let from = input.date("from", "입실일")?;
    let to = input.date("to", "퇴실일")?;
    let guests = input.count("guests", "인원")?.clamp(1, 10) as i16;
    if from < today {
        return rule("입실일은 오늘이거나 그 뒤여야 합니다.");
    }
    if to <= from {
        return rule("퇴실일은 입실일보다 뒤여야 합니다.");
    }
    if (to - from).num_days() > MAX_NIGHTS {
        return rule(format!("한 번에 {MAX_NIGHTS}박까지 예약할 수 있습니다. 더 오래 묵으시려면 고객센터로 문의해 주세요."));
    }
    if from > today + Days::new(365) {
        return rule("1년 안의 날짜만 예약할 수 있습니다.");
    }
    Ok(Stay { from, to, guests })
}

/// 객실을 예약한다. 같은 객실유형의 예약을 한 줄로 세워 마지막 한 실을 두 사람에게 팔지 않는다
pub async fn book(
    tx: &Transaction<'_>,
    customer_id: i64,
    room_type: i32,
    stay: &Stay,
    channel: &str,
    note: Option<String>,
) -> AppResult<i64> {
    queue_up(tx, &format!("room:{room_type}")).await?;
    let discount = member_discount(tx, customer_id).await?;
    let offer = offers(tx, None, Some(room_type), stay, discount)
        .await?
        .pop()
        .ok_or_else(|| AppError::Rule("고른 기간에는 판매하지 않는 객실입니다. 날짜를 바꿔 주세요.".into()))?;
    if offer.left_rooms <= 0 {
        return rule("방금 마지막 객실이 예약되었습니다. 다른 객실이나 날짜를 골라 주세요.");
    }
    let twice: Option<String> = value_opt(
        tx,
        "SELECT reservation_no FROM hotel.reservation WHERE customer_id = $1 AND property_code = $2 AND arrival_date = $3 AND reservation_status = '01' AND room_type_id = $4",
        &[&customer_id, &offer.property_code, &stay.from, &room_type],
    )
    .await?;
    if let Some(no) = twice {
        return rule(format!("같은 날 같은 객실 예약이 이미 있습니다({no})."));
    }
    let id = next_id(tx, "hotel.reservation", "reservation_id").await?;
    exec(
        tx,
        "INSERT INTO hotel.reservation (reservation_id, reservation_no, property_code, room_type_id, customer_id, arrival_date, departure_date, guest_count, channel_code, room_amount, discount_rate, booked_at, reservation_status, request_note) OVERRIDING SYSTEM VALUE \
         VALUES ($1, 'W' || $2::text || lpad($1::bigint::text, 8, '0'), $2, $3, $4, $5, $6, $7, $8, $9::bigint, $10::float8::numeric, common.fn_business_now(), '01', $11)",
        &[&id, &offer.property_code, &room_type, &customer_id, &stay.from, &stay.to, &stay.guests, &channel, &offer.net, &discount, &note],
    )
    .await?;
    Ok(id)
}

row_struct! {
    pub struct Reservation {
        pub reservation_id: i64,
        pub reservation_no: String,
        pub property_code: String,
        pub property_name: String,
        pub room_type_id: i32,
        pub type_name: String,
        pub view_name: String,
        pub customer_id: i64,
        pub customer_name: String,
        pub customer_no: String,
        pub mobile: Option<String>,
        pub tier_name: Option<String>,
        pub arrival: NaiveDate,
        pub departure: NaiveDate,
        pub guests: i16,
        pub channel_name: String,
        pub amount: i64,
        pub discount: f64,
        pub comp_no: Option<String>,
        pub status: String,
        pub status_name: String,
        pub booked_at: DateTime<Utc>,
        pub cancelled_at: Option<DateTime<Utc>>,
        pub note: Option<String>,
        pub external_no: Option<String>,
        pub stay_id: Option<i64>,
        pub room_no: Option<String>,
    }
}

impl Reservation {
    pub fn nights(&self) -> i64 {
        (self.departure - self.arrival).num_days()
    }
    pub fn tone(&self) -> &'static str {
        match self.status.as_str() {
            "01" => "good",
            "02" => "warn",
            "05" => "bad",
            _ => "off",
        }
    }
    pub fn total(&self) -> i64 {
        self.amount + (self.amount as f64 * 0.1).round() as i64
    }
}

pub async fn reservation(c: &impl GenericClient, id: i64) -> anyhow::Result<Option<Reservation>> {
    opt(
        c,
        "SELECT r.reservation_id, r.reservation_no, r.property_code::text AS property_code, p.property_name, r.room_type_id, t.type_name, t.view_name, r.customer_id, c.customer_name, c.customer_no, c.mobile_no AS mobile, tr.tier_name, \
                r.arrival_date AS arrival, r.departure_date AS departure, r.guest_count AS guests, common.fn_code_name('RESERVATION_CHANNEL', r.channel_code) AS channel_name, r.room_amount::bigint AS amount, r.discount_rate::float8 AS discount, k.comp_no, \
                r.reservation_status AS status, common.fn_code_name('RESERVATION_STATUS', r.reservation_status) AS status_name, r.booked_at, r.cancelled_at, r.request_note AS note, r.external_no, s.stay_id, rm.room_no \
           FROM hotel.reservation r JOIN resort.property p USING (property_code) JOIN hotel.room_type t USING (room_type_id) JOIN customer.customer c USING (customer_id) LEFT JOIN customer.membership m USING (customer_id) LEFT JOIN customer.tier tr USING (tier_code) \
           LEFT JOIN customer.comp k USING (comp_id) LEFT JOIN hotel.stay s ON s.reservation_id = r.reservation_id LEFT JOIN hotel.room rm ON rm.room_id = s.room_id WHERE r.reservation_id = $1",
        &[&id],
    )
    .await
}

/// 예약 취소. 도착 하루 전까지는 무료이고, 그 뒤에는 고객이 스스로 취소할 수 없다
pub async fn cancel(tx: &Transaction<'_>, id: i64, by_guest: bool) -> AppResult<Reservation> {
    exec(tx, "SELECT 1 FROM hotel.reservation WHERE reservation_id = $1 FOR UPDATE", &[&id]).await?;
    let r = reservation(tx, id).await?.ok_or(AppError::NotFound)?;
    if r.status != "01" {
        return rule("이미 투숙했거나 취소한 예약입니다.");
    }
    let day = today(tx).await?;
    let free = param(tx, "CANCEL_FREE_DAYS").await? as i64;
    if by_guest && (r.arrival - day).num_days() < free {
        return rule("도착 하루 전부터는 온라인으로 취소할 수 없습니다. 호텔 프런트로 연락해 주세요.");
    }
    exec(
        tx,
        "UPDATE hotel.reservation SET reservation_status = '04', cancelled_at = common.fn_business_now() WHERE reservation_id = $1",
        &[&id],
    )
    .await?;
    exec(
        tx,
        "UPDATE customer.comp SET comp_status = '03' WHERE comp_id = (SELECT comp_id FROM hotel.reservation WHERE reservation_id = $1)",
        &[&id],
    )
    .await?;
    Ok(r)
}

/// 야간감사를 마친 호텔은 다음 영업일이 열릴 때까지 그날 업무를 더 받지 않는다
pub async fn require_open(tx: &Transaction<'_>, property: &str) -> AppResult<()> {
    let done: Option<String> = value_opt(
        tx,
        "SELECT audit_status::text FROM hotel.night_audit WHERE property_code = $1 AND business_date = common.fn_business_date() FOR SHARE",
        &[&property],
    )
    .await?;
    if done.as_deref() == Some("02") {
        rule("오늘 야간감사를 마친 호텔입니다. 다음 영업일이 열리면 처리해 주세요.")
    } else {
        Ok(())
    }
}

/// 입실. 정비가 끝난 객실만 내준다
pub async fn check_in(tx: &Transaction<'_>, reservation_id: i64, room_id: i32, user_id: &str) -> AppResult<i64> {
    exec(tx, "SELECT 1 FROM hotel.reservation WHERE reservation_id = $1 FOR UPDATE", &[&reservation_id]).await?;
    let r = reservation(tx, reservation_id).await?.ok_or(AppError::NotFound)?;
    require_open(tx, &r.property_code).await?;
    if r.status != "01" {
        return rule("입실을 기다리는 예약이 아닙니다.");
    }
    if r.arrival != today(tx).await? {
        return rule("도착일이 오늘인 예약만 입실할 수 있습니다.");
    }
    let taken = exec(
        tx,
        "UPDATE hotel.room SET room_status = '03', status_changed_at = common.fn_business_now() WHERE room_id = $1 AND property_code = $2 AND room_type_id = $3 AND room_status = '01'",
        &[&room_id, &r.property_code, &r.room_type_id],
    )
    .await?;
    if taken == 0 {
        return rule("방금 다른 손님이 들어갔거나 정비가 끝나지 않은 객실입니다. 다른 객실을 골라 주세요.");
    }
    let stay = next_id(tx, "hotel.stay", "stay_id").await?;
    exec(
        tx,
        "INSERT INTO hotel.stay (stay_id, reservation_id, property_code, room_id, customer_id, check_in_date, planned_departure_date, check_in_at, stay_status, checked_in_by) OVERRIDING SYSTEM VALUE \
         VALUES ($1, $2, $3, $4, $5, $6, $7, common.fn_business_now(), '01', $8)",
        &[&stay, &reservation_id, &r.property_code, &room_id, &r.customer_id, &r.arrival, &r.departure, &user_id],
    )
    .await?;
    exec(
        tx,
        "INSERT INTO hotel.folio (folio_no, reservation_id, stay_id, property_code, customer_id, opened_date, folio_status) VALUES ('F' || $6::text, $1, $2, $3, $4, $5, '01')",
        &[&reservation_id, &stay, &r.property_code, &r.customer_id, &r.arrival, &r.reservation_no],
    )
    .await?;
    exec(tx, "UPDATE hotel.reservation SET reservation_status = '02' WHERE reservation_id = $1", &[&reservation_id]).await?;
    Ok(stay)
}

row_struct! {
    pub struct InHouse {
        pub stay_id: i64,
        pub reservation_id: i64,
        pub reservation_no: String,
        pub property_code: String,
        pub property_name: String,
        pub room_id: i32,
        pub room_no: String,
        pub type_name: String,
        pub customer_id: i64,
        pub customer_name: String,
        pub customer_no: String,
        pub tier_name: Option<String>,
        pub check_in: NaiveDate,
        pub planned: NaiveDate,
        pub check_out: Option<NaiveDate>,
        pub stay_status: String,
        pub folio_id: i64,
        pub folio_no: String,
        pub balance: i64,
        /// 콤프로 정산할 객실료(아직 정산하지 않은 금액)
        pub comp_due: i64,
        pub comp: bool,
        pub points: i64,
        pub tonight: i64,
    }
}

impl InHouse {
    pub fn open(&self) -> bool {
        self.stay_status == "01"
    }
}

pub async fn in_house(c: &impl GenericClient, stay_id: i64) -> anyhow::Result<Option<InHouse>> {
    opt(
        c,
        "SELECT s.stay_id, s.reservation_id, r.reservation_no, s.property_code::text AS property_code, p.property_name, s.room_id, rm.room_no, t.type_name, s.customer_id, c.customer_name, c.customer_no, tr.tier_name, s.check_in_date AS check_in, s.planned_departure_date AS planned, \
                s.check_out_date AS check_out, s.stay_status, f.folio_id, f.folio_no, COALESCE(b.bal, 0)::bigint AS balance, CASE WHEN r.comp_id IS NULL THEN 0 ELSE COALESCE(b.room, 0) END::bigint AS comp_due, r.comp_id IS NOT NULL AS comp, COALESCE(m.point_balance, 0)::bigint AS points, \
                COALESCE(hotel.fn_night_rate(r.room_type_id, common.fn_business_date(), r.discount_rate), 0)::bigint AS tonight \
           FROM hotel.stay s JOIN hotel.reservation r USING (reservation_id) JOIN resort.property p ON p.property_code = s.property_code JOIN hotel.room rm USING (room_id) JOIN hotel.room_type t ON t.room_type_id = r.room_type_id \
           JOIN customer.customer c ON c.customer_id = s.customer_id LEFT JOIN customer.membership m ON m.customer_id = s.customer_id LEFT JOIN customer.tier tr USING (tier_code) JOIN hotel.folio f ON f.stay_id = s.stay_id \
           LEFT JOIN LATERAL (SELECT sum(l.amount) AS bal, sum(l.amount) FILTER (WHERE l.line_type IN ('01','13')) AS room FROM hotel.folio_line l WHERE l.folio_id = f.folio_id AND l.business_date >= f.opened_date) b ON true WHERE s.stay_id = $1",
        &[&stay_id],
    )
    .await
}

async fn lock_stay(tx: &Transaction<'_>, stay_id: i64) -> AppResult<InHouse> {
    exec(tx, "SELECT 1 FROM hotel.stay WHERE stay_id = $1 FOR UPDATE", &[&stay_id]).await?;
    let s = in_house(tx, stay_id).await?.ok_or(AppError::NotFound)?;
    require_open(tx, &s.property_code).await?;
    if !s.open() {
        return rule("이미 퇴실한 손님입니다.");
    }
    Ok(s)
}

/// 미니바처럼 프런트가 직접 올리는 청구. 금액은 부가세를 뺀 값이다
pub async fn charge(tx: &Transaction<'_>, input: &Input<'_>, stay_id: i64, user_id: &str) -> AppResult<()> {
    let s = lock_stay(tx, stay_id).await?;
    let net = input.won("amount", "금액", 10)?;
    let what = input.text("description", "내용", 100)?;
    exec(
        tx,
        "INSERT INTO hotel.folio_line (business_date, folio_id, property_code, line_type, description, net_amount, vat_amount, posted_at, posted_by) VALUES (common.fn_business_date(), $1, $2, '04', $3, $4::bigint, round($4::bigint * 0.1), common.fn_business_now(), $5)",
        &[&s.folio_id, &s.property_code, &what, &net, &user_id],
    )
    .await?;
    Ok(())
}

/// 결제. 카드(11), 현금(12), 포인트(14). 남은 금액보다 많이 받지 않는다
pub async fn pay(tx: &Transaction<'_>, codes: &Codes, input: &Input<'_>, stay_id: i64, user_id: &str) -> AppResult<()> {
    let s = lock_stay(tx, stay_id).await?;
    let method = input.code(codes, "FOLIO_LINE_TYPE", "method", "결제수단")?;
    if !matches!(method.as_str(), "11" | "12" | "14") {
        return rule("결제수단을 골라 주세요.");
    }
    let amount = input.won("amount", "금액", 10)?;
    let payable = s.balance - s.comp_due;
    if amount > payable {
        return rule(format!("받을 금액은 {}원입니다.", comma(payable.max(0))));
    }
    if method == "14" {
        let used = exec(tx, "UPDATE customer.membership SET point_balance = point_balance - $2::bigint WHERE customer_id = $1 AND point_balance >= $2::bigint", &[&s.customer_id, &amount]).await?;
        if used == 0 {
            return rule("포인트가 모자랍니다.");
        }
        exec(
            tx,
            "INSERT INTO customer.point_ledger (business_date, customer_id, property_code, entry_type, point_amount, source_type, source_id, created_at) VALUES (common.fn_business_date(), $1, $2, '03', (-$3::bigint)::int, 'FOLIO', $4, common.fn_business_now())",
            &[&s.customer_id, &s.property_code, &amount, &s.folio_id],
        )
        .await?;
    }
    let label = codes.name("FOLIO_LINE_TYPE", &method);
    exec(
        tx,
        "INSERT INTO hotel.folio_line (business_date, folio_id, property_code, line_type, description, net_amount, posted_at, posted_by) VALUES (common.fn_business_date(), $1, $2, $3, $4, -$5::bigint, common.fn_business_now(), $6)",
        &[&s.folio_id, &s.property_code, &method, &label, &amount, &user_id],
    )
    .await?;
    Ok(())
}

/// 퇴실. 콤프 객실료를 정산하고 잔액이 0 일 때만 내보낸다
pub async fn check_out(tx: &Transaction<'_>, stay_id: i64, user_id: &str) -> AppResult<InHouse> {
    let s = lock_stay(tx, stay_id).await?;
    if s.comp_due > 0 {
        exec(
            tx,
            "INSERT INTO hotel.folio_line (business_date, folio_id, property_code, line_type, description, net_amount, posted_at, posted_by) VALUES (common.fn_business_date(), $1, $2, '13', '콤프 정산', -$3::bigint, common.fn_business_now(), $4)",
            &[&s.folio_id, &s.property_code, &s.comp_due, &user_id],
        )
        .await?;
    }
    let left = s.balance - s.comp_due;
    if left != 0 {
        return rule(format!("받지 않은 금액이 {}원 있습니다. 결제를 받은 뒤 퇴실 처리해 주세요.", comma(left)));
    }
    if s.check_in == today(tx).await? {
        return rule("오늘 들어온 손님입니다. 객실료를 올린 다음 날부터 퇴실할 수 있습니다.");
    }
    exec(tx, "UPDATE hotel.stay SET stay_status = '02', check_out_date = common.fn_business_date(), check_out_at = common.fn_business_now(), checked_out_by = $2 WHERE stay_id = $1", &[&stay_id, &user_id]).await?;
    exec(tx, "UPDATE hotel.folio SET folio_status = '02', closed_date = common.fn_business_date() WHERE folio_id = $1", &[&s.folio_id])
        .await?;
    exec(tx, "UPDATE hotel.reservation SET reservation_status = '03' WHERE reservation_id = $1", &[&s.reservation_id]).await?;
    exec(tx, "UPDATE hotel.room SET room_status = '02', status_changed_at = common.fn_business_now() WHERE room_id = $1", &[&s.room_id])
        .await?;
    exec(tx, "INSERT INTO hotel.housekeeping_task (room_id, business_date, task_type, task_status) VALUES ($1, common.fn_business_date(), '01', '01')", &[&s.room_id]).await?;
    Ok(s)
}

/// 객실 상태를 바꾼다: 정비 완료(ready), 판매 중지(out), 다시 판매(back)
pub async fn set_room(tx: &Transaction<'_>, room_id: i32, action: &str) -> AppResult<String> {
    row_struct! {
        struct Room {
            property_code: String,
            room_status: String,
        }
    }
    let r: Room =
        opt(tx, "SELECT property_code::text AS property_code, room_status FROM hotel.room WHERE room_id = $1 FOR UPDATE", &[&room_id])
            .await?
            .ok_or(AppError::NotFound)?;
    let next = match (action, r.room_status.as_str()) {
        ("ready", "02") => "01",
        ("out", "01" | "02") => "04",
        ("back", "04") => "02",
        _ => return rule("지금 상태에서는 할 수 없는 처리입니다. 현황판을 새로 고쳐 확인해 주세요."),
    };
    if action == "out" {
        // 막으면 오늘 밤 받아 둔 예약보다 객실이 모자라지 않는지 본다
        let short: bool = value(
            tx,
            "SELECT (SELECT count(*) FROM hotel.reservation v WHERE v.room_type_id = r.room_type_id AND v.reservation_status IN ('01','02') AND v.arrival_date <= common.fn_business_date() AND v.departure_date > common.fn_business_date()) \
                    >= (SELECT count(*) FROM hotel.room x WHERE x.room_type_id = r.room_type_id AND x.room_status <> '04') FROM hotel.room r WHERE r.room_id = $1",
            &[&room_id],
        )
        .await?;
        if short {
            return rule("오늘 이 객실유형은 예약이 꽉 찼습니다. 막으려면 예약을 먼저 옮겨 주세요.");
        }
        exec(tx, "INSERT INTO hotel.housekeeping_task (room_id, business_date, task_type, task_status) VALUES ($1, common.fn_business_date(), '02', '01')", &[&room_id]).await?;
    } else {
        let kind = if action == "ready" { "01" } else { "02" };
        exec(tx, "UPDATE hotel.housekeeping_task SET task_status = '02', completed_at = common.fn_business_now() WHERE room_id = $1 AND task_type = $2 AND task_status = '01'", &[&room_id, &kind]).await?;
    }
    exec(tx, "UPDATE hotel.room SET room_status = $2, status_changed_at = common.fn_business_now() WHERE room_id = $1", &[&room_id, &next])
        .await?;
    Ok(r.property_code)
}

// ---------------------------------------------------------------------------
// 야간감사
// ---------------------------------------------------------------------------

row_struct! {
    pub struct Audit {
        pub audit_id: i64,
        pub property_code: String,
        pub property_name: String,
        pub business_date: NaiveDate,
        pub audit_status: String,
        pub auditor: Option<String>,
        pub started_at: Option<DateTime<Utc>>,
        pub completed_at: Option<DateTime<Utc>>,
        pub opening: i64,
        pub charge: i64,
        pub payment: i64,
        pub closing: i64,
    }
}

impl Audit {
    pub fn done(&self) -> bool {
        self.audit_status == "02"
    }
    pub fn started(&self) -> bool {
        self.started_at.is_some()
    }
}

pub async fn audit(c: &impl GenericClient, property: &str, date: NaiveDate) -> anyhow::Result<Option<Audit>> {
    opt(
        c,
        "SELECT a.audit_id, a.property_code::text AS property_code, p.property_name, a.business_date, a.audit_status, u.user_name AS auditor, a.started_at, a.completed_at, a.opening_ledger::bigint AS opening, a.charge_amount::bigint AS charge, a.payment_amount::bigint AS payment, a.closing_ledger::bigint AS closing \
           FROM hotel.night_audit a JOIN resort.property p USING (property_code) LEFT JOIN common.app_user u ON u.user_id = a.auditor_user_id WHERE a.property_code = $1 AND a.business_date = $2",
        &[&property, &date],
    )
    .await
}

row_struct! {
    /// 감사 전에 확인할 것
    pub struct Preflight {
        pub arrivals: i64,
        pub departures: i64,
        pub in_house: i64,
        pub dirty: i64,
        pub open_balance: i64,
        pub wrong_rooms: i64,
        pub pos_gap: i64,
        pub no_rate: i64,
        pub will_post: i64,
        pub will_amount: i64,
    }
}

impl Preflight {
    /// 고치지 않으면 감사를 끝낼 수 없는 것
    pub fn blocked(&self) -> bool {
        self.wrong_rooms > 0 || self.pos_gap != 0 || self.no_rate > 0 || self.departures > 0
    }
}

pub async fn preflight(c: &impl GenericClient, property: &str) -> anyhow::Result<Preflight> {
    one(
        c,
        "WITH d AS (SELECT common.fn_business_date() AS day) SELECT \
            (SELECT count(*) FROM hotel.reservation r, d WHERE r.property_code = $1 AND r.arrival_date = d.day AND r.reservation_status = '01') AS arrivals, \
            (SELECT count(*) FROM hotel.stay s, d WHERE s.property_code = $1 AND s.stay_status = '01' AND s.planned_departure_date <= d.day) AS departures, \
            (SELECT count(*) FROM hotel.stay s WHERE s.property_code = $1 AND s.stay_status = '01') AS in_house, \
            (SELECT count(*) FROM hotel.room r WHERE r.property_code = $1 AND r.room_status = '02') AS dirty, \
            COALESCE((SELECT sum(b.balance) FROM hotel.v_folio_balance b WHERE b.property_code = $1 AND b.folio_status = '01'), 0)::bigint AS open_balance, \
            ((SELECT count(*) FROM hotel.stay s JOIN hotel.room r USING (room_id) WHERE s.property_code = $1 AND s.stay_status = '01' AND r.room_status <> '03') \
             + (SELECT count(*) FROM hotel.room r WHERE r.property_code = $1 AND r.room_status = '03' AND NOT EXISTS (SELECT 1 FROM hotel.stay s WHERE s.room_id = r.room_id AND s.stay_status = '01'))) AS wrong_rooms, \
            (COALESCE((SELECT sum(net_amount + vat_amount) FROM resort.facility_sale f, d WHERE f.property_code = $1 AND f.business_date = d.day AND f.payment_method = '03' AND f.sale_status = '01'), 0) \
             - COALESCE((SELECT sum(l.amount) FROM hotel.folio_line l, d WHERE l.property_code = $1 AND l.business_date = d.day AND l.line_type IN ('02','03')), 0))::bigint AS pos_gap, \
            (SELECT count(*) FROM hotel.stay s JOIN hotel.reservation r USING (reservation_id) CROSS JOIN d WHERE s.property_code = $1 AND s.stay_status = '01' AND hotel.fn_night_rate(r.room_type_id, d.day, r.discount_rate) IS NULL) AS no_rate, \
            (SELECT count(*) FROM hotel.stay s JOIN hotel.folio f ON f.stay_id = s.stay_id CROSS JOIN d WHERE s.property_code = $1 AND s.stay_status = '01' AND NOT EXISTS (SELECT 1 FROM hotel.folio_line l WHERE l.folio_id = f.folio_id AND l.business_date = d.day AND l.line_type = '01')) AS will_post, \
            COALESCE((SELECT sum(hotel.fn_night_rate(r.room_type_id, d.day, r.discount_rate)) FROM hotel.stay s JOIN hotel.reservation r USING (reservation_id) CROSS JOIN d WHERE s.property_code = $1 AND s.stay_status = '01'), 0)::bigint AS will_amount",
        &[&property],
    )
    .await
}

/// 감사를 시작한다. 데모 데이터에서는 아직 오지 않은 저녁 시간의 퇴실, 입실, 부대업장 매출을 여기서 만든다
pub async fn start_audit(tx: &Transaction<'_>, property: &str, user_id: &str) -> AppResult<()> {
    let n = exec(
        tx,
        "UPDATE hotel.night_audit SET started_at = common.fn_after_hours('25 hours'), auditor_user_id = $2 WHERE property_code = $1 AND business_date = common.fn_business_date() AND audit_status = '01' AND started_at IS NULL",
        &[&property, &user_id],
    )
    .await?;
    if n == 0 {
        return rule("이미 시작했거나 끝낸 감사입니다.");
    }
    for call in [
        "CALL sim.hotel_depart(common.fn_business_date(), 1, $1::text)",
        "CALL sim.settle_folios(common.fn_business_date(), common.fn_business_date(), $1::text)",
        "CALL sim.clean_rooms(common.fn_business_date(), 1, $1::text)",
        "CALL sim.hotel_arrive(common.fn_business_date(), 1, $1::text)",
        "CALL sim.facility_sales(common.fn_business_date(), common.fn_business_date(), $1::text)",
        "SELECT hotel.fn_roll_ledger(common.fn_business_date(), common.fn_business_date(), $1::text)",
    ] {
        exec(tx, call, &[&property]).await?;
    }
    Ok(())
}

/// 감사를 끝낸다: 노쇼 → 객실료 전기 → 실적 집계 → 잔액 이월
pub async fn finish_audit(tx: &Transaction<'_>, property: &str, user_id: &str) -> AppResult<()> {
    exec(
        tx,
        "SELECT 1 FROM hotel.night_audit WHERE property_code = $1 AND business_date = common.fn_business_date() FOR UPDATE",
        &[&property],
    )
    .await?;
    let a = audit(tx, property, today(tx).await?).await?.ok_or(AppError::NotFound)?;
    if a.done() {
        return rule("이미 끝낸 감사입니다.");
    }
    if !a.started() {
        return rule("감사를 먼저 시작해 주세요.");
    }
    let p = preflight(tx, property).await?;
    if p.blocked() {
        return rule("고쳐야 할 항목이 남아 있습니다. 점검표에서 '확인 필요' 항목부터 처리해 주세요.");
    }
    exec(tx, "SELECT hotel.fn_process_no_shows(common.fn_business_date(), $1::text)", &[&property]).await?;
    exec(tx, "SELECT hotel.fn_post_room_charges(common.fn_business_date(), common.fn_business_date(), $1::text)", &[&property]).await?;
    exec(
        tx,
        "SELECT hotel.fn_complete_audit(common.fn_business_date(), common.fn_business_date(), $1::text, $2::text)",
        &[&property, &user_id],
    )
    .await?;
    exec(
        tx,
        "INSERT INTO audit.audit_log (logged_at, user_id, action_type, target_schema, target_table, target_key, app_name) VALUES (now(), $2, 'APPROVE', 'hotel', 'night_audit', $1::bigint::text, 'casino-web')",
        &[&a.audit_id, &user_id],
    )
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::Params;

    fn stay(from: &str, to: &str) -> AppResult<Stay> {
        let p: Params = [("from", from), ("to", to), ("guests", "2")].map(|(k, v)| (k.into(), v.into())).into();
        read_stay(&Input(&p), NaiveDate::from_ymd_opt(2026, 12, 27).unwrap())
    }

    #[test]
    fn stay_dates_are_checked() {
        assert!(stay("2026-12-27", "2026-12-28").is_ok());
        assert!(stay("2026-12-26", "2026-12-28").is_err(), "지난 날짜");
        assert!(stay("2026-12-28", "2026-12-28").is_err(), "0박");
        assert!(stay("2027-01-01", "2027-01-16").is_err(), "15박");
        assert!(stay("2028-01-01", "2028-01-02").is_err(), "1년 뒤");
        assert!(stay("", "2026-12-28").is_err());
    }
}

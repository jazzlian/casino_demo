//! 케이지: 환전, 칩스 교환과 판매, 크레딧, 티켓 지급

use chrono::NaiveDate;
use deadpool_postgres::{GenericClient, Transaction};

use super::casino::{refresh, require_open};
use super::codes::Codes;
use super::{Input, next_id, param, today};
use crate::db::{exec, opt, value};
use crate::error::{AppError, AppResult, rule};
use crate::row_struct;

row_struct! {
    /// 케이지 창구에서 보는 고객
    pub struct Patron {
        pub customer_id: i64,
        pub customer_no: String,
        pub customer_name: String,
        pub country_name: String,
        pub currency: String,
        pub tier_name: Option<String>,
        pub risk_name: Option<String>,
        pub next_kyc_date: Option<NaiveDate>,
        /// 오늘 이 사업장에 들어와 있는지
        pub admission_id: Option<i64>,
        pub excluded: bool,
        pub limit: Option<i64>,
        pub used: i64,
        /// 상환기한이 지난 크레딧
        pub overdue: i64,
        pub cash_in_today: i64,
        pub cash_out_today: i64,
    }
}

impl Patron {
    pub fn available(&self) -> i64 {
        (self.limit.unwrap_or(0) - self.used).max(0)
    }
    pub fn kyc_overdue(&self, today: &NaiveDate) -> bool {
        self.next_kyc_date.is_none_or(|d| d < *today)
    }
}

pub async fn patron(c: &impl GenericClient, customer_id: i64, property: &str) -> anyhow::Result<Option<Patron>> {
    opt(
        c,
        "SELECT c.customer_id, c.customer_no, c.customer_name, n.country_name, CASE WHEN n.exchange_yn = 'Y' THEN n.currency_code::text ELSE 'USD' END AS currency, t.tier_name, common.fn_code_name('RISK_GRADE', c.risk_grade) AS risk_name, c.next_kyc_date, \
                (SELECT max(admission_id) FROM casino.admission a WHERE a.customer_id = c.customer_id AND a.property_code = $2 AND a.business_date = common.fn_business_date() AND a.decision = '01') AS admission_id, \
                EXISTS (SELECT 1 FROM customer.exclusion x WHERE x.customer_id = c.customer_id AND x.exclusion_status = '01' AND x.start_date <= common.fn_business_date() AND COALESCE(x.end_date, DATE 'infinity') >= common.fn_business_date() AND (x.property_code IS NULL OR x.property_code = $2)) AS excluded, \
                (SELECT l.limit_amount::bigint FROM cage.credit_line l WHERE l.customer_id = c.customer_id AND l.line_status = '01') AS \"limit\", \
                COALESCE((SELECT sum(amount - settled_amount) FROM cage.marker m WHERE m.customer_id = c.customer_id AND m.marker_status <> '02'), 0)::bigint AS used, \
                COALESCE((SELECT sum(amount - settled_amount) FROM cage.marker m WHERE m.customer_id = c.customer_id AND m.marker_status <> '02' AND m.due_date < common.fn_business_date()), 0)::bigint AS overdue, \
                COALESCE((SELECT sum(amount) FROM compliance.v_customer_cash v WHERE v.customer_id = c.customer_id AND v.business_date = common.fn_business_date() AND v.flow_type = '01'), 0)::bigint AS cash_in_today, \
                COALESCE((SELECT sum(amount) FROM compliance.v_customer_cash v WHERE v.customer_id = c.customer_id AND v.business_date = common.fn_business_date() AND v.flow_type = '02'), 0)::bigint AS cash_out_today \
           FROM customer.customer c JOIN common.country n ON n.country_code = c.nationality_code LEFT JOIN customer.membership b USING (customer_id) LEFT JOIN customer.tier t USING (tier_code) WHERE c.customer_id = $1 AND c.casino_yn = 'Y'",
        &[&customer_id, &property],
    )
    .await
}

/// 거래 전 공통 확인: 마감 전인지, 오늘 입장한 고객인지, 기준 금액 이상이면 고객확인을 마쳤는지
async fn check(tx: &Transaction<'_>, customer_id: i64, property: &str, big: bool, input: &Input<'_>) -> AppResult<Patron> {
    require_open(tx, property).await?;
    // 같은 고객의 거래를 한 줄로 세운다. 크레딧 한도를 동시에 두 번 쓰지 못한다
    exec(tx, "SELECT 1 FROM customer.customer WHERE customer_id = $1 FOR UPDATE", &[&customer_id]).await?;
    let p = patron(tx, customer_id, property).await?.ok_or(AppError::NotFound)?;
    if p.excluded {
        return rule("출입제한자와는 거래할 수 없습니다. 서베일런스에 알려 주세요.");
    }
    if p.admission_id.is_none() {
        return rule("오늘 이 사업장에 입장한 기록이 없는 고객입니다. 입장 확인부터 해 주세요.");
    }
    if big {
        if p.kyc_overdue(&today(tx).await?) {
            return rule("고객확인 기한이 지났습니다. 준법감시팀이 다시 확인한 뒤에 기준 금액 이상을 거래할 수 있습니다.");
        }
        if !input.on("kyc") {
            return rule("기준 금액 이상 거래입니다. 신분증과 실제 소유자를 확인하고 '고객확인을 마쳤습니다'에 표시해 주세요.");
        }
    }
    Ok(p)
}

struct Txn<'a> {
    property: &'a str,
    kind: &'a str,
    patron: &'a Patron,
    cash_in: i64,
    cash_out: i64,
    chip_in: i64,
    chip_out: i64,
    reference: Option<i64>,
    kyc: bool,
    user_id: &'a str,
}

async fn record(tx: &Transaction<'_>, t: Txn<'_>) -> AppResult<i64> {
    if t.cash_out > 0 || t.chip_out > 0 {
        let p = super::casino_close::cage_position(tx, t.property).await?;
        if t.cash_out > p.expected_cash {
            return rule("케이지에 남은 현금보다 많습니다. 은행에서 찾아온 뒤 처리해 주세요.");
        }
        if t.chip_out > p.expected_chip {
            return rule("케이지에 남은 칩스보다 많습니다.");
        }
    }
    let kyc = if t.kyc { "Y" } else { "N" };
    let id: i64 = value(
        tx,
        "INSERT INTO cage.cage_transaction (business_date, property_code, txn_at, txn_type, customer_id, admission_id, cash_in, cash_out, chip_in, chip_out, reference_id, kyc_checked_yn, cashier_user_id) \
         VALUES (common.fn_business_date(), $1, common.fn_business_now(), $2, $3, $4, $5::bigint, $6::bigint, $7::bigint, $8::bigint, $9, $10, $11) RETURNING txn_id",
        &[&t.property, &t.kind, &t.patron.customer_id, &t.patron.admission_id, &t.cash_in, &t.cash_out, &t.chip_in, &t.chip_out, &t.reference, &kyc, &t.user_id],
    )
    .await?;
    refresh(tx, t.property).await?;
    Ok(id)
}

row_struct! {
    pub struct Rate {
        pub currency: String,
        pub base: f64,
        pub buy: f64,
        pub sell: f64,
        pub usd: f64,
    }
}

/// 외화를 산 원화 금액은 1천원 아래를 버리지 않고 반올림한다. 생성 데이터와 같은 규칙이다
pub fn to_won(amount: f64, rate: f64) -> i64 {
    ((amount * rate / 1000.0).round() * 1000.0) as i64
}

/// 외화 매입(01)과 매도(02)
pub async fn exchange(
    tx: &Transaction<'_>,
    codes: &Codes,
    input: &Input<'_>,
    customer_id: i64,
    property: &str,
    user_id: &str,
) -> AppResult<i64> {
    let kind = input.code(codes, "CAGE_TXN_TYPE", "txn_type", "거래 종류")?;
    if !matches!(kind.as_str(), "01" | "02") {
        return rule("환전 종류를 골라 주세요.");
    }
    let currency = input.text("currency", "통화", 3)?;
    let amount = input.won("foreign", "외화 금액", 1)?;
    let rate: Rate = opt(
        tx,
        "SELECT r.currency_code::text AS currency, r.base_rate::float8 AS base, r.buy_rate::float8 AS buy, r.sell_rate::float8 AS sell, u.base_rate::float8 AS usd FROM cage.fx_rate r JOIN cage.fx_rate u ON u.rate_date = r.rate_date AND u.currency_code = 'USD' \
          WHERE r.rate_date = common.fn_business_date() AND r.currency_code = $1",
        &[&currency],
    )
    .await?
    .ok_or_else(|| AppError::Rule("오늘 환율이 없는 통화입니다.".into()))?;
    let usd = (amount as f64 * rate.base / rate.usd * 100.0).round() / 100.0;
    let big = usd >= param(tx, "KYC_FX_USD").await?;
    let p = check(tx, customer_id, property, big, input).await?;
    let used = if kind == "01" { rate.buy } else { rate.sell };
    let won = to_won(amount as f64, used);
    if won == 0 {
        return rule("환전하기에 너무 적은 금액입니다.");
    }
    let (cash_in, cash_out) = if kind == "01" { (0, won) } else { (won, 0) };
    let id = record(
        tx,
        Txn { property, kind: &kind, patron: &p, cash_in, cash_out, chip_in: 0, chip_out: 0, reference: None, kyc: big, user_id },
    )
    .await?;
    exec(
        tx,
        "UPDATE cage.cage_transaction SET currency_code = $2, foreign_amount = $3::bigint, fx_rate = $4::float8::numeric, usd_amount = $5::float8::numeric WHERE txn_id = $1 AND business_date = common.fn_business_date()",
        &[&id, &rate.currency, &amount, &used, &usd],
    )
    .await?;
    Ok(id)
}

/// 칩스를 현금으로(03), 현금을 칩스로(07)
pub async fn chips(
    tx: &Transaction<'_>,
    codes: &Codes,
    input: &Input<'_>,
    customer_id: i64,
    property: &str,
    user_id: &str,
) -> AppResult<i64> {
    let kind = input.code(codes, "CAGE_TXN_TYPE", "txn_type", "거래 종류")?;
    if !matches!(kind.as_str(), "03" | "07") {
        return rule("칩스 거래 종류를 골라 주세요.");
    }
    let amount = input.won("amount", "금액", 10_000)?;
    let big = amount >= param(tx, "KYC_CHIP_AMOUNT").await? as i64;
    let p = check(tx, customer_id, property, big, input).await?;
    let (cash_in, cash_out, chip_in, chip_out) = if kind == "03" { (0, amount, amount, 0) } else { (amount, 0, 0, amount) };
    record(tx, Txn { property, kind: &kind, patron: &p, cash_in, cash_out, chip_in, chip_out, reference: None, kyc: big, user_id }).await
}

/// 크레딧을 발행한다. 심사받은 한도 안에서만, 카지노 총괄의 승인을 받아 칩스로 준다
pub async fn issue_marker(tx: &Transaction<'_>, input: &Input<'_>, customer_id: i64, property: &str, user_id: &str) -> AppResult<i64> {
    let amount = input.won("amount", "금액", 1_000_000)?;
    let approver = input.text("approver", "승인한 총괄", 30)?;
    let p = check(tx, customer_id, property, true, input).await?;
    if p.limit.is_none() {
        return rule("크레딧 심사를 받지 않은 고객입니다.");
    }
    if p.overdue > 0 {
        return rule(format!("상환기한이 지난 크레딧이 {}원 있습니다. 먼저 상환을 받아 주세요.", crate::view::comma(p.overdue)));
    }
    if amount > p.available() {
        return rule(format!("남은 한도({}원)를 넘습니다.", crate::view::comma(p.available())));
    }
    if exec(tx, "SELECT 1 FROM common.app_user WHERE user_id = $1 AND role_code = 'CASINO_MANAGER' AND user_status = '01' AND (property_code = $2 OR property_code IS NULL)", &[&approver, &property]).await? == 0 {
        return rule("승인한 카지노 총괄을 골라 주세요.");
    }
    let id = next_id(tx, "cage.marker", "marker_id").await?;
    exec(
        tx,
        "INSERT INTO cage.marker (marker_id, marker_no, customer_id, property_code, issued_date, amount, due_date, marker_status, issued_by, approved_by) OVERRIDING SYSTEM VALUE \
         VALUES ($1, 'MK' || $3::text || to_char(common.fn_business_date(), 'YYMMDD') || '-' || $1::bigint, $2, $3, common.fn_business_date(), $4::bigint, common.fn_business_date() + common.fn_param('MARKER_DUE_DAYS')::int, '01', $5, $6)",
        &[&id, &customer_id, &property, &amount, &user_id, &approver],
    )
    .await?;
    record(
        tx,
        Txn {
            property,
            kind: "05",
            patron: &p,
            cash_in: 0,
            cash_out: 0,
            chip_in: 0,
            chip_out: amount,
            reference: Some(id),
            kyc: true,
            user_id,
        },
    )
    .await
}

/// 크레딧 상환. 나눠 갚을 수 있다
pub async fn settle_marker(tx: &Transaction<'_>, input: &Input<'_>, customer_id: i64, property: &str, user_id: &str) -> AppResult<i64> {
    row_struct! {
        struct Due {
            left_amount: i64,
        }
    }
    let marker_id = input.id("marker_id")?;
    let amount = input.won("amount", "갚는 금액", 10_000)?;
    let p = check(tx, customer_id, property, true, input).await?;
    let due: Due = opt(
        tx,
        "SELECT (amount - settled_amount)::bigint AS left_amount FROM cage.marker WHERE marker_id = $1 AND customer_id = $2 AND marker_status <> '02' FOR UPDATE",
        &[&marker_id, &customer_id],
    )
    .await?
    .ok_or(AppError::NotFound)?;
    if amount > due.left_amount {
        return rule(format!("남은 금액은 {}원입니다.", crate::view::comma(due.left_amount)));
    }
    exec(
        tx,
        "UPDATE cage.marker SET settled_amount = settled_amount + $2::bigint, settled_date = CASE WHEN settled_amount + $2::bigint = amount THEN common.fn_business_date() END, marker_status = CASE WHEN settled_amount + $2::bigint = amount THEN '02' ELSE marker_status END WHERE marker_id = $1",
        &[&marker_id, &amount],
    )
    .await?;
    record(
        tx,
        Txn {
            property,
            kind: "06",
            patron: &p,
            cash_in: amount,
            cash_out: 0,
            chip_in: 0,
            chip_out: 0,
            reference: Some(marker_id),
            kyc: true,
            user_id,
        },
    )
    .await
}

row_struct! {
    pub struct Ticket {
        pub ticket_id: i64,
        pub validation_no: String,
        pub property_code: String,
        pub property_name: String,
        pub machine_no: String,
        pub issued_at: chrono::DateTime<chrono::Utc>,
        pub amount: i64,
        pub valid_until: NaiveDate,
        pub ticket_status: String,
        pub status_name: String,
        pub redeem_name: Option<String>,
        pub redeemed_at: Option<chrono::DateTime<chrono::Utc>>,
        pub customer_id: Option<i64>,
    }
}

impl Ticket {
    pub fn tone(&self) -> &'static str {
        match self.ticket_status.as_str() {
            "01" => "good",
            "02" => "off",
            _ => "bad",
        }
    }
    /// 네 자리씩 끊어 읽기 쉽게
    pub fn pretty(&self) -> String {
        self.validation_no.as_bytes().chunks(4).map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>().join("-")
    }
}

/// 검증번호에서 숫자만 남긴다. 18자리이고 검사숫자가 맞아야 한다
pub async fn normalize_ticket_no(c: &impl GenericClient, raw: &str) -> AppResult<String> {
    let digits: String = raw.chars().filter(char::is_ascii_digit).collect();
    if digits.len() != 18 || raw.chars().any(|ch| !ch.is_ascii_digit() && !matches!(ch, '-' | ' ')) {
        return rule("검증번호 18자리를 적어 주세요.");
    }
    if !value::<bool>(c, "SELECT right($1::text, 1) = tito.fn_check_digit(left($1::text, 17))", &[&digits]).await? {
        return rule("검사숫자가 맞지 않는 번호입니다. 잘못 적었거나 위조한 티켓일 수 있습니다.");
    }
    Ok(digits)
}

pub async fn ticket(c: &impl GenericClient, no: &str) -> anyhow::Result<Option<Ticket>> {
    opt(
        c,
        "SELECT t.ticket_id, t.validation_no::text AS validation_no, t.property_code::text AS property_code, (SELECT short_name FROM resort.property p WHERE p.property_code = t.property_code) AS property_name, m.machine_no, t.issued_at, t.amount::bigint AS amount, t.valid_until, t.ticket_status, common.fn_code_name('TICKET_STATUS', t.ticket_status) AS status_name, \
                common.fn_code_name('REDEEM_TYPE', t.redeem_type) AS redeem_name, t.redeemed_at, t.customer_id FROM tito.ticket t JOIN casino.gaming_machine m USING (machine_id) WHERE t.validation_no = $1",
        &[&no],
    )
    .await
}

/// 지급을 거절한 시도도 이력에 남긴다. 거절 사유를 돌려주면 화면이 보여 준다
pub enum Paid {
    Yes,
    Refused(String),
}

/// 티켓을 현금으로 지급한다. 미사용 티켓을 바꾸는 UPDATE 가 한 줄을 바꿔야만 돈을 준다
pub async fn pay_ticket(tx: &Transaction<'_>, no: &str, property: &str, user_id: &str) -> AppResult<Paid> {
    require_open(tx, property).await?;
    let t = ticket(tx, no)
        .await?
        .ok_or_else(|| AppError::Rule("발권 기록이 없는 번호입니다. 위조 여부를 서베일런스에 확인해 주세요.".into()))?;
    let changed = exec(
        tx,
        "UPDATE tito.ticket SET ticket_status = '02', redeem_type = '01', redeemed_at = common.fn_business_now(), redeemed_date = common.fn_business_date() \
          WHERE ticket_id = $1 AND ticket_status = '01' AND valid_until >= common.fn_business_date() AND property_code = $2",
        &[&t.ticket_id, &property],
    )
    .await?;
    // 다른 창구가 방금 지급했을 수 있으므로 지금 상태를 다시 읽는다
    let t = if changed == 1 { t } else { ticket(tx, no).await?.ok_or(AppError::NotFound)? };
    let refused = if changed == 1 {
        None
    } else if t.property_code != property {
        Some("다른 사업장에서 발권한 티켓입니다. 그 사업장에서 바꿔야 합니다.".to_string())
    } else if t.ticket_status == "01" {
        Some("유효기간이 지난 티켓입니다.".to_string())
    } else {
        Some(format!("이미 처리한 티켓입니다({}).", t.status_name))
    };
    let (event, message) = if refused.is_some() { ("06", refused.clone()) } else { ("02", None) };
    exec(
        tx,
        "INSERT INTO tito.ticket_event (event_at, ticket_id, validation_no, event_type, device_type, user_id, message) VALUES (common.fn_business_now(), $1, $2, $3, '02', $4, $5)",
        &[&t.ticket_id, &t.validation_no, &event, &user_id, &message],
    )
    .await?;
    if let Some(why) = refused {
        // 이미 쓴 티켓을 다시 내민 일은 서베일런스가 영상으로 확인한다
        if t.ticket_status == "02" {
            exec(
                tx,
                "INSERT INTO surveillance.alert (property_code, business_date, alert_at, alert_type, severity, title, camera_id, customer_id, source_id) \
                 VALUES ($1, common.fn_business_date(), common.fn_business_now(), '08', '02', '이미 쓴 티켓을 다시 내밀었습니다(' || right($2, 6) || ')', (SELECT min(camera_id) FROM surveillance.camera WHERE property_code = $1 AND scene_code = '02'), $3, $4)",
                &[&property, &t.validation_no, &t.customer_id, &t.ticket_id],
            )
            .await?;
        }
        return Ok(Paid::Refused(why));
    }
    exec(
        tx,
        "INSERT INTO cage.cage_transaction (business_date, property_code, txn_at, txn_type, customer_id, admission_id, cash_out, reference_id, kyc_checked_yn, cashier_user_id) \
         SELECT common.fn_business_date(), $1, common.fn_business_now(), '04', t.customer_id, s.admission_id, t.amount, t.ticket_id, 'N', $3 FROM tito.ticket t LEFT JOIN casino.play_session s ON s.session_id = t.session_id AND s.business_date = t.business_date WHERE t.ticket_id = $2",
        &[&property, &t.ticket_id, &user_id],
    )
    .await?;
    refresh(tx, property).await?;
    Ok(Paid::Yes)
}

/// 잘못 나온 티켓을 무효로 돌린다
pub async fn void_ticket(tx: &Transaction<'_>, input: &Input<'_>, no: &str, user_id: &str) -> AppResult<String> {
    let reason = input.text("reason", "무효 사유", 200)?;
    let t = ticket(tx, no).await?.ok_or(AppError::NotFound)?;
    if exec(tx, "UPDATE tito.ticket SET ticket_status = '04' WHERE ticket_id = $1 AND ticket_status = '01'", &[&t.ticket_id]).await? == 0 {
        return rule("미사용 티켓만 무효로 돌릴 수 있습니다.");
    }
    exec(
        tx,
        "INSERT INTO tito.ticket_event (event_at, ticket_id, validation_no, event_type, device_type, user_id, message) VALUES (common.fn_business_now(), $1, $2, '05', '04', $3, $4)",
        &[&t.ticket_id, &t.validation_no, &user_id, &reason],
    )
    .await?;
    Ok(t.property_code)
}

#[cfg(test)]
mod tests {
    use super::to_won;

    #[test]
    fn exchange_rounds_to_a_thousand_won() {
        assert_eq!(to_won(100.0, 1358.2), 136_000);
        assert_eq!(to_won(12_000.0, 1358.24), 16_299_000);
        assert_eq!(to_won(1.0, 9.1), 0);
    }
}

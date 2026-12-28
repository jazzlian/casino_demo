//! 고객: 가입, 출입제한, 콤프, 고객확인, 응대 기록

use chrono::{Days, NaiveDate};
use deadpool_postgres::{GenericClient, Transaction};

use super::codes::Codes;
use super::{Input, next_id, param, today};
use crate::auth::Staff;
use crate::db::{SELF_SERVICE, exec, opt, value, value_opt};
use crate::error::{AppError, AppResult, rule};
use crate::row_struct;
use crate::view::{age_at, comma};

row_struct! {
    pub struct Profile {
        pub customer_id: i64,
        pub customer_no: String,
        pub customer_name: String,
        pub country_name: String,
        pub resident_name: String,
        pub birth_date: Option<NaiveDate>,
        pub gender: Option<String>,
        pub mobile: Option<String>,
        pub email: Option<String>,
        pub casino_member: bool,
        pub status_name: String,
        pub registered: NaiveDate,
        pub occupation: Option<String>,
        pub risk_name: Option<String>,
        pub risk: Option<String>,
        pub next_kyc_date: Option<NaiveDate>,
        pub tier_name: Option<String>,
        pub tier_until: Option<NaiveDate>,
        pub points: i64,
        pub host: Option<String>,
        pub marketing: bool,
        pub visits: i64,
        pub theo: i64,
        pub win: i64,
        pub comp_90: i64,
        pub theo_90: i64,
        pub comp_rate: f64,
        pub stays: i64,
        pub segment: Option<String>,
    }
}

impl Profile {
    /// 최근 90일 이론매출에 등급별 콤프율을 곱한 금액에서 이미 준 콤프를 뺀다
    pub fn comp_room(&self) -> i64 {
        ((self.theo_90 as f64 * self.comp_rate) as i64 - self.comp_90).max(0)
    }
}

pub async fn profile(c: &impl GenericClient, id: i64) -> anyhow::Result<Option<Profile>> {
    opt(
        c,
        "SELECT c.customer_id, c.customer_no, c.customer_name, n.country_name, common.fn_code_name('RESIDENT_TYPE', c.resident_type) AS resident_name, c.birth_date, c.gender::text AS gender, c.mobile_no AS mobile, c.email, c.casino_yn = 'Y' AS casino_member, \
                common.fn_code_name('CUSTOMER_STATUS', c.customer_status) AS status_name, c.registered_date AS registered, c.occupation, common.fn_code_name('RISK_GRADE', c.risk_grade) AS risk_name, c.risk_grade AS risk, c.next_kyc_date, t.tier_name, m.tier_valid_until AS tier_until, \
                COALESCE(m.point_balance, 0)::bigint AS points, h.user_name AS host, c.marketing_yn = 'Y' AS marketing, COALESCE(p.visits, 0)::bigint AS visits, COALESCE(p.theo, 0)::bigint AS theo, COALESCE(p.win, 0)::bigint AS win, \
                COALESCE((SELECT sum(amount) FROM customer.comp k WHERE k.customer_id = c.customer_id AND k.issued_date > common.fn_business_date() - 90 AND k.comp_status <> '03'), 0)::bigint AS comp_90, COALESCE(p.theo_90, 0)::bigint AS theo_90, COALESCE(t.comp_rate, 0)::float8 AS comp_rate, \
                (SELECT count(*) FROM hotel.stay s WHERE s.customer_id = c.customer_id) AS stays, \
                (SELECT common.fn_code_name('VALUE_SEGMENT', v.segment_code) FROM dw.customer_value v WHERE v.customer_id = c.customer_id ORDER BY v.snapshot_month DESC LIMIT 1) AS segment \
           FROM customer.customer c JOIN common.country n ON n.country_code = c.nationality_code LEFT JOIN customer.membership m USING (customer_id) LEFT JOIN customer.tier t USING (tier_code) LEFT JOIN common.app_user h ON h.user_id = m.host_user_id \
           LEFT JOIN LATERAL (SELECT count(DISTINCT business_date) AS visits, sum(theo_win) AS theo, sum(casino_win) AS win, sum(theo_win) FILTER (WHERE business_date > common.fn_business_date() - 90) AS theo_90 \
                                FROM casino.play_session s WHERE s.customer_id = c.customer_id AND s.business_date > common.fn_business_date() - 365) p ON true WHERE c.customer_id = $1",
        &[&id],
    )
    .await
}

/// 출입제한 등록. 본인과 가족 신청은 기간을 정하고, 자금세탁 고위험은 준법감시만 등록한다
pub async fn exclude(tx: &Transaction<'_>, codes: &Codes, input: &Input<'_>, customer_id: i64, staff: &Staff) -> AppResult<()> {
    let kind = input.code(codes, "EXCLUSION_TYPE", "exclusion_type", "제한 사유")?;
    let reason = input.text("reason", "상세 내용", 300)?;
    let months = input.count("months", "기간")?;
    if kind == "04" && !staff.can(crate::auth::Duty::Compliance) {
        return rule("자금세탁 고위험 사유는 준법감시팀만 등록할 수 있습니다.");
    }
    if kind != "04" && !(1..=60).contains(&months) {
        return rule("기간은 1개월에서 60개월 사이로 정해 주세요.");
    }
    if kind == "04" {
        exec(tx, "UPDATE customer.customer SET risk_grade = '03', updated_at = now() WHERE customer_id = $1", &[&customer_id]).await?;
    }
    add_exclusion(tx, customer_id, &kind, (kind != "04").then_some(months as i32), &reason, input.opt("property"), &staff.user_id).await
}

/// 홈페이지에서 고객이 스스로 신청한 제한
pub async fn exclude_self(tx: &Transaction<'_>, customer_id: i64, months: i32) -> AppResult<()> {
    if ![6, 12, 24, 60].contains(&months) {
        return rule("제한 기간을 골라 주세요.");
    }
    add_exclusion(tx, customer_id, "01", Some(months), "홈페이지에서 본인이 신청", None, SELF_SERVICE).await
}

async fn add_exclusion(
    tx: &Transaction<'_>,
    customer_id: i64,
    kind: &str,
    months: Option<i32>,
    reason: &str,
    property: Option<String>,
    by: &str,
) -> AppResult<()> {
    exec(tx, "SELECT 1 FROM customer.customer WHERE customer_id = $1 FOR UPDATE", &[&customer_id]).await?;
    let same: Option<i64> = value_opt(
        tx,
        "SELECT exclusion_id FROM customer.exclusion WHERE customer_id = $1 AND exclusion_status = '01' AND COALESCE(end_date, DATE 'infinity') >= common.fn_business_date() AND (property_code IS NULL OR property_code = $2)",
        &[&customer_id, &property],
    )
    .await?;
    if same.is_some() {
        return rule("이미 출입제한이 걸려 있습니다. 사유나 기간을 바꾸려면 먼저 해제해 주세요.");
    }
    exec(
        tx,
        "INSERT INTO customer.exclusion (customer_id, exclusion_type, property_code, start_date, end_date, reason, exclusion_status, registered_by) \
         VALUES ($1, $2, $3, common.fn_business_date(), (common.fn_business_date() + make_interval(months => $4))::date, $5, '01', $6)",
        &[&customer_id, &kind, &property, &months, &reason, &by],
    )
    .await?;
    Ok(())
}

/// 지금 이 제한을 풀 수 없는 까닭. 본인이 신청한 제한은 6개월이 지나야 하고, 자금세탁 고위험은 준법감시만 푼다
pub fn locked(kind: &str, start: NaiveDate, today: NaiveDate, compliance: bool) -> Option<String> {
    let open_from = start + Days::new(180);
    match kind {
        "04" if !compliance => Some("자금세탁 고위험 제한은 준법감시팀만 해제할 수 있습니다.".into()),
        "01" if today < open_from => {
            Some(format!("본인이 신청한 제한은 6개월 동안 풀 수 없습니다. {}부터 해제할 수 있습니다.", open_from.format("%Y.%m.%d")))
        }
        _ => None,
    }
}

/// 이 사업장에 들어올 수 없는 고객인가
async fn barred(c: &impl GenericClient, customer_id: i64, property: &str) -> anyhow::Result<bool> {
    value(
        c,
        "SELECT EXISTS (SELECT 1 FROM customer.exclusion WHERE customer_id = $1 AND exclusion_status = '01' AND COALESCE(end_date, DATE 'infinity') >= common.fn_business_date() AND (property_code IS NULL OR property_code = $2))",
        &[&customer_id, &property],
    )
    .await
}

/// 출입제한 해제
pub async fn release(tx: &Transaction<'_>, exclusion_id: i64, staff: &Staff) -> AppResult<i64> {
    row_struct! {
        struct Exclusion {
            customer_id: i64,
            exclusion_type: String,
            start_date: NaiveDate,
            exclusion_status: String,
        }
    }
    let e: Exclusion = opt(
        tx,
        "SELECT customer_id, exclusion_type, start_date, exclusion_status FROM customer.exclusion WHERE exclusion_id = $1 FOR UPDATE",
        &[&exclusion_id],
    )
    .await?
    .ok_or(AppError::NotFound)?;
    if e.exclusion_status != "01" {
        return rule("이미 해제한 제한입니다.");
    }
    if let Some(why) = locked(&e.exclusion_type, e.start_date, today(tx).await?, staff.can(crate::auth::Duty::Compliance)) {
        return rule(why);
    }
    exec(tx, "UPDATE customer.exclusion SET exclusion_status = '02', released_by = $2, released_at = common.fn_business_now() WHERE exclusion_id = $1", &[&exclusion_id, &staff.user_id]).await?;
    Ok(e.customer_id)
}

/// 콤프 발급. 등급별 한도를 넘거나 호스트 한도를 넘으면 카지노 총괄만 발급한다
pub async fn issue_comp(tx: &Transaction<'_>, codes: &Codes, input: &Input<'_>, customer_id: i64, staff: &Staff) -> AppResult<()> {
    let kind = input.code(codes, "COMP_TYPE", "comp_type", "콤프 종류")?;
    let amount = input.won("amount", "금액", 1_000)?;
    let property = input.text("property", "사업장", 3)?;
    if codes.property(&property).is_none() || !staff.at(&property) {
        return rule("맡은 사업장에서만 콤프를 발급할 수 있습니다.");
    }
    exec(tx, "SELECT 1 FROM customer.membership WHERE customer_id = $1 FOR UPDATE", &[&customer_id]).await?;
    let p = profile(tx, customer_id).await?.ok_or(AppError::NotFound)?;
    if !p.casino_member {
        return rule("카지노 고객에게만 콤프를 발급합니다.");
    }
    if barred(tx, customer_id, &property).await? {
        return rule("출입제한 중인 고객에게는 콤프를 발급하지 않습니다.");
    }
    let manager = staff.can_confirm();
    let limit = param(tx, "COMP_HOST_LIMIT").await? as i64;
    if !manager && amount > limit {
        return rule(format!("호스트는 한 번에 {}원까지 발급할 수 있습니다. 더 큰 금액은 카지노 총괄에게 요청해 주세요.", comma(limit)));
    }
    if !manager && amount > p.comp_room() {
        return rule(format!(
            "이 고객에게 더 줄 수 있는 콤프는 {}원입니다. 넘기려면 카지노 총괄의 승인이 필요합니다.",
            comma(p.comp_room())
        ));
    }
    let approved = manager.then_some(&staff.user_id);
    let id = next_id(tx, "customer.comp", "comp_id").await?;
    exec(
        tx,
        "INSERT INTO customer.comp (comp_id, comp_no, customer_id, property_code, comp_type, issued_date, amount, theo_basis, issued_by, approved_by) OVERRIDING SYSTEM VALUE \
         VALUES ($1, 'CP' || to_char(common.fn_business_date(), 'YYMMDD') || '-' || $1::bigint, $2, $3, $4, common.fn_business_date(), $5::bigint, $6::bigint, $7, $8)",
        &[&id, &customer_id, &property, &kind, &amount, &p.theo_90, &staff.user_id, &approved],
    )
    .await?;
    Ok(())
}

/// 고객확인(CDD·EDD). 다음 확인일은 위험등급별 주기로 정한다
pub async fn review_kyc(tx: &Transaction<'_>, codes: &Codes, input: &Input<'_>, customer_id: i64, user_id: &str) -> AppResult<()> {
    let grade = input.code(codes, "RISK_GRADE", "risk_grade", "위험등급")?;
    let job = input.text("occupation", "직업", 50)?;
    let fund = input.opt("fund_source");
    if grade == "03" && fund.is_none() {
        return rule("위험등급이 높은 고객은 자금 출처를 확인해 적어야 합니다.");
    }
    let feared = "SELECT exclusion_id FROM customer.exclusion WHERE customer_id = $1 AND exclusion_type = '04' AND exclusion_status = '01'";
    if grade != "03" && value_opt::<i64>(tx, feared, &[&customer_id]).await?.is_some() {
        return rule("자금세탁 위험으로 출입을 막은 고객입니다. 위험등급을 낮추려면 출입제한부터 해제해 주세요.");
    }
    let cycle = param(
        tx,
        match grade.as_str() {
            "03" => "KYC_CYCLE_HIGH",
            "02" => "KYC_CYCLE_MID",
            _ => "KYC_CYCLE_LOW",
        },
    )
    .await? as i32;
    let kind = if grade == "03" { "02" } else { "01" };
    let n = exec(
        tx,
        "UPDATE customer.customer SET occupation = $4, risk_grade = $2, next_kyc_date = (common.fn_business_date() + make_interval(months => $3))::date, updated_at = now() WHERE customer_id = $1 AND casino_yn = 'Y'",
        &[&customer_id, &grade, &cycle, &job],
    )
    .await?;
    if n == 0 {
        return Err(AppError::NotFound);
    }
    exec(
        tx,
        "INSERT INTO compliance.kyc_review (customer_id, review_type, reviewed_date, next_review_date, risk_grade, fund_source, reviewed_by) SELECT customer_id, $2, common.fn_business_date(), next_kyc_date, risk_grade, $3, $4 FROM customer.customer WHERE customer_id = $1",
        &[&customer_id, &kind, &fund, &user_id],
    )
    .await?;
    Ok(())
}

/// 홈페이지 회원가입에 쓰는 값
pub struct NewMember {
    pub name: String,
    pub birth: NaiveDate,
    pub gender: String,
    pub mobile: String,
    pub email: Option<String>,
    pub login_id: String,
    pub password_hash: String,
    pub marketing: bool,
}

/// 호텔 회원으로 가입한다. 카지노 이용은 영업장에서 신분증을 확인한 뒤에만 된다
pub async fn join(tx: &Transaction<'_>, m: &NewMember) -> AppResult<i64> {
    if age_at(m.birth, today(tx).await?) < 19 {
        return rule("19세 이상만 가입할 수 있습니다.");
    }
    super::queue_up(tx, &format!("login:{}", m.login_id)).await?;
    if value_opt::<i64>(tx, "SELECT account_id FROM digital.online_account WHERE login_id = $1", &[&m.login_id]).await?.is_some() {
        return rule("이미 쓰고 있는 아이디입니다. 다른 아이디를 적어 주세요.");
    }
    let id = next_id(tx, "customer.customer", "customer_id").await?;
    let yn = if m.marketing { "Y" } else { "N" };
    exec(
        tx,
        "INSERT INTO customer.customer (customer_id, customer_no, customer_name, nationality_code, resident_type, birth_date, gender, mobile_no, email, casino_yn, channel_code, registered_date, marketing_yn, customer_status) OVERRIDING SYSTEM VALUE \
         VALUES ($1, 'CB' || lpad($1::bigint::text, 8, '0'), $2, 'KOR', '03', $3, $4, $5, $6, 'N', '03', common.fn_business_date(), $7, '01')",
        &[&id, &m.name, &m.birth, &m.gender, &m.mobile, &m.email, &yn],
    )
    .await?;
    exec(tx, "INSERT INTO customer.membership (customer_id, tier_code, joined_date, tier_valid_until) VALUES ($1, '01', common.fn_business_date(), customer.fn_tier_valid_until(common.fn_business_date()))", &[&id]).await?;
    exec(
        tx,
        "INSERT INTO customer.consent (customer_id, consent_type, consent_yn, consent_at, channel_code) SELECT $1, v.t, v.yn, common.fn_business_now(), '02' FROM (VALUES ('01', 'Y'), ('02', $2)) v(t, yn)",
        &[&id, &yn],
    )
    .await?;
    let account: i64 = crate::db::value(
        tx,
        "INSERT INTO digital.online_account (customer_id, login_id, password_hash, joined_at) VALUES ($1, $2, $3, common.fn_business_now()) RETURNING account_id",
        &[&id, &m.login_id, &m.password_hash],
    )
    .await?;
    Ok(account)
}

/// 010-0000-0000 꼴로 맞춘다. 휴대폰 번호가 아니면 `None`
pub fn normalize_mobile(raw: &str) -> Option<String> {
    let d: String = raw.chars().filter(char::is_ascii_digit).collect();
    let valid = d.starts_with("01") && (10..=11).contains(&d.len()) && raw.chars().all(|c| c.is_ascii_digit() || matches!(c, '-' | ' '));
    valid.then(|| format!("{}-{}-{}", &d[..3], &d[3..d.len() - 4], &d[d.len() - 4..]))
}

/// 프런트에서 받는 연락처. 외국 번호는 '+81 9012345678' 처럼 국가번호 뒤를 한 칸 띄운다
fn front_desk_phone(raw: &str) -> Option<String> {
    let Some(rest) = raw.trim().strip_prefix('+') else { return normalize_mobile(raw) };
    let (country, number) = rest.split_once(' ')?;
    let digits: String = number.chars().filter(|c| !matches!(c, '-' | ' ')).collect();
    let numeric = |s: &str| s.chars().all(|c| c.is_ascii_digit());
    ((1..=3).contains(&country.len()) && numeric(country) && (6..=12).contains(&digits.len()) && numeric(&digits))
        .then(|| format!("+{country} {digits}"))
}

/// 전화나 현장에서 처음 예약하는 손님을 등록한다. 회원이나 카지노 고객이 되는 것은 아니다
pub async fn register(tx: &Transaction<'_>, input: &Input<'_>) -> AppResult<String> {
    let name = input.text("name", "이름", 60)?;
    let birth = input.date("birth", "생년월일")?;
    let gender = input.get("gender");
    let country = input.get("country");
    let Some(mobile) = front_desk_phone(input.get("mobile")) else {
        return rule("연락처를 010-1234-5678 이나 +81 9012345678 처럼 적어 주세요.");
    };
    if !matches!(gender, "M" | "F") {
        return rule("성별을 골라 주세요.");
    }
    if age_at(birth, today(tx).await?) < 19 {
        return rule("19세 이상만 예약자가 될 수 있습니다.");
    }
    if !input.on("consent") {
        return rule("개인정보 수집·이용 동의를 받아 주세요.");
    }
    if value_opt::<String>(tx, "SELECT country_name FROM common.country WHERE country_code = $1", &[&country]).await?.is_none() {
        return rule("국적을 골라 주세요.");
    }
    super::queue_up(tx, &format!("mobile:{mobile}")).await?;
    let known: Option<String> = value_opt(
        tx,
        "SELECT customer_no FROM customer.customer WHERE mobile_no = $1 AND customer_name = $2 AND customer_status <> '03' LIMIT 1",
        &[&mobile, &name],
    )
    .await?;
    if let Some(no) = known {
        return Ok(no);
    }
    let resident = if country == "KOR" { "03" } else { "01" };
    let id = next_id(tx, "customer.customer", "customer_id").await?;
    let no: String = crate::db::value(
        tx,
        "INSERT INTO customer.customer (customer_id, customer_no, customer_name, nationality_code, resident_type, birth_date, gender, mobile_no, casino_yn, channel_code, registered_date, marketing_yn, customer_status) OVERRIDING SYSTEM VALUE \
         VALUES ($1, 'CB' || lpad($1::bigint::text, 8, '0'), $2, $3, $4, $5, $6, $7, 'N', '04', common.fn_business_date(), 'N', '01') RETURNING customer_no",
        &[&id, &name, &country, &resident, &birth, &gender, &mobile],
    )
    .await?;
    exec(
        tx,
        "INSERT INTO customer.consent (customer_id, consent_type, consent_yn, consent_at, channel_code) SELECT $1, v.t, v.yn, common.fn_business_now(), '01' FROM (VALUES ('01', 'Y'), ('02', 'N')) v(t, yn)",
        &[&id],
    )
    .await?;
    Ok(no)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ban_the_guest_asked_for_holds_six_months() {
        let d = |m, d| NaiveDate::from_ymd_opt(2026, m, d).unwrap();
        assert!(locked("01", d(1, 1), d(6, 29), true).is_some_and(|w| w.contains("2026.06.30")), "준법감시도 미리 풀 수 없다");
        assert!(locked("01", d(1, 1), d(6, 30), false).is_none());
        assert!(locked("04", d(1, 1), d(12, 31), false).is_some() && locked("04", d(1, 1), d(1, 2), true).is_none());
        assert!(locked("02", d(1, 1), d(1, 1), false).is_none());
    }

    #[test]
    fn contacts_are_normalized() {
        assert_eq!(normalize_mobile("01012345678").as_deref(), Some("010-1234-5678"));
        assert_eq!(normalize_mobile("010-123-4567").as_deref(), Some("010-123-4567"));
        assert!(normalize_mobile("0212345678").is_none() && normalize_mobile("010-1234-567x").is_none());
        assert_eq!(front_desk_phone("+81 90-1234-5678").as_deref(), Some("+81 9012345678"));
        assert_eq!(front_desk_phone("010 1234 5678").as_deref(), Some("010-1234-5678"));
        assert!(front_desk_phone("+819012345678").is_none() && front_desk_phone("+8a 90123456").is_none());
    }
}

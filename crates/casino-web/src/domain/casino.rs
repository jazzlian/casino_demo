//! 카지노: 입장 확인, 고객 등록, 칩스전표

use casino_vault::{Vault, mask};
use chrono::NaiveDate;
use deadpool_postgres::{GenericClient, Transaction};

use super::codes::Codes;
use super::{Input, next_id, param, queue_up, today};
use crate::db::{exec, opt, value, value_opt};
use crate::error::{AppError, AppResult, rule};
use crate::row_struct;
use crate::view::age_at;

row_struct! {
    pub struct Entrant {
        pub customer_id: i64,
        pub customer_no: String,
        pub customer_name: String,
        pub country_name: String,
        pub resident_type: String,
        pub birth_date: Option<NaiveDate>,
        pub customer_status: String,
        pub casino_member: bool,
        pub tier_name: Option<String>,
        pub next_kyc_date: Option<NaiveDate>,
        pub document_type: Option<String>,
        pub document_masked: Option<String>,
        pub document_expiry: Option<NaiveDate>,
        pub exclusion_name: Option<String>,
        pub exclusion_end: Option<NaiveDate>,
        pub inside: bool,
    }
}

/// 입장 판정. 막는 사유가 있으면 DENY_REASON 코드와 설명을 담는다
pub struct Verdict {
    pub deny: Option<(&'static str, String)>,
    pub cautions: Vec<String>,
}

pub async fn entrant(c: &impl GenericClient, customer_id: i64, property: &str) -> anyhow::Result<Option<Entrant>> {
    opt(
        c,
        "SELECT c.customer_id, c.customer_no, c.customer_name, n.country_name, c.resident_type, c.birth_date, c.customer_status, c.casino_yn = 'Y' AS casino_member, t.tier_name, c.next_kyc_date, \
                d.document_type, d.document_no_masked AS document_masked, d.expiry_date AS document_expiry, common.fn_code_name('EXCLUSION_TYPE', e.exclusion_type) AS exclusion_name, e.end_date AS exclusion_end, \
                EXISTS (SELECT 1 FROM casino.admission a WHERE a.customer_id = c.customer_id AND a.property_code = $2 AND a.business_date = common.fn_business_date() AND a.decision = '01' AND a.left_at IS NULL) AS inside \
           FROM customer.customer c JOIN common.country n ON n.country_code = c.nationality_code LEFT JOIN customer.membership m USING (customer_id) LEFT JOIN customer.tier t USING (tier_code) \
           LEFT JOIN LATERAL (SELECT * FROM customer.identity_document x WHERE x.customer_id = c.customer_id ORDER BY x.expiry_date DESC LIMIT 1) d ON true \
           LEFT JOIN LATERAL (SELECT * FROM customer.exclusion x WHERE x.customer_id = c.customer_id AND x.exclusion_status = '01' AND x.start_date <= common.fn_business_date() \
                                AND COALESCE(x.end_date, DATE 'infinity') >= common.fn_business_date() AND (x.property_code IS NULL OR x.property_code = $2) ORDER BY x.start_date LIMIT 1) e ON true \
          WHERE c.customer_id = $1",
        &[&customer_id, &property],
    )
    .await
}

/// 관광진흥법과 영업준칙이 정한 입장 제한을 차례로 본다
pub fn judge(e: &Entrant, today: NaiveDate, min_age: i32) -> Verdict {
    let deny = if e.resident_type == "03" {
        Some(("02", "내국인은 들어갈 수 없습니다. 해외이주자라면 영주권 증명을 확인하고 고객 정보를 고쳐 주세요.".to_string()))
    } else if e.birth_date.is_none_or(|b| age_at(b, today) < min_age) {
        Some(("03", format!("{min_age}세가 되지 않았거나 생년월일을 확인할 수 없습니다.")))
    } else if let Some(name) = &e.exclusion_name {
        let until = e.exclusion_end.map_or("기한 없이".into(), |d| format!("{}까지", d.format("%Y년 %-m월 %-d일")));
        Some(("04", format!("출입제한자입니다. 사유는 {name}, {until} 적용합니다. 정중히 안내하고 돌려보내 주세요.")))
    } else if e.document_type.is_none() {
        Some(("01", "등록된 신분증이 없습니다. 여권이나 외국인등록증을 확인해 등록해 주세요.".into()))
    } else if e.document_expiry.is_some_and(|d| d < today) {
        Some(("01", "등록된 신분증의 유효기간이 지났습니다. 새 신분증을 확인해 주세요.".into()))
    } else {
        None
    };
    let mut cautions = Vec::new();
    if e.inside {
        cautions.push("이미 안에 있는 고객입니다. 다른 사람이 신분증을 내밀었는지 얼굴을 다시 확인해 주세요.".into());
    }
    if e.next_kyc_date.is_some_and(|d| d < today) {
        cautions.push("고객확인 기한이 지났습니다. 들어갈 수는 있지만 300만원 이상 거래는 다시 확인한 뒤에 할 수 있습니다.".into());
    }
    if e.customer_status == "02" {
        cautions.push("오래 오지 않아 휴면으로 바뀐 고객입니다. 연락처와 신분증을 다시 확인해 주세요.".into());
    }
    Verdict { deny, cautions }
}

/// 마감을 확정한 사업장에는 그날의 기록을 더 넣을 수 없다
pub async fn require_open(c: &impl GenericClient, property: &str) -> AppResult<()> {
    let status: Option<String> = value_opt(
        c,
        "SELECT close_status::text FROM casino.casino_day WHERE property_code = $1 AND business_date = common.fn_business_date()",
        &[&property],
    )
    .await?;
    match status.as_deref() {
        Some("03") => rule("오늘 카지노 마감을 확정했습니다. 다음 영업일이 열리면 처리해 주세요."),
        _ => Ok(()),
    }
}

/// 입장을 기록한다. 판정은 화면에서 본 것과 상관없이 저장하는 순간에 다시 한다
pub async fn admit(tx: &Transaction<'_>, customer_id: i64, property: &str, user_id: &str) -> AppResult<bool> {
    require_open(tx, property).await?;
    // 같은 고객을 두 창구에서 동시에 들이지 않게 한다
    exec(tx, "SELECT 1 FROM customer.customer WHERE customer_id = $1 FOR UPDATE", &[&customer_id]).await?;
    let e = entrant(tx, customer_id, property).await?.ok_or(AppError::NotFound)?;
    let day = today(tx).await?;
    let verdict = judge(&e, day, param(tx, "ADMIT_MIN_AGE").await? as i32);
    let (decision, reason) = match &verdict.deny {
        None => ("01", None),
        Some((code, _)) => ("02", Some(*code)),
    };
    let id: i64 = value(
        tx,
        "INSERT INTO casino.admission (business_date, property_code, admitted_at, customer_id, nationality_code, document_type, decision, deny_reason, checked_by) \
         SELECT common.fn_business_date(), $2, common.fn_business_now(), customer_id, nationality_code, $3, $4, $5, $6 FROM customer.customer WHERE customer_id = $1 RETURNING admission_id",
        &[&customer_id, &property, &e.document_type, &decision, &reason, &user_id],
    )
    .await?;
    if reason == Some("04") {
        // 출입제한자의 입장 시도는 서베일런스가 바로 알아야 한다
        exec(
            tx,
            "INSERT INTO surveillance.alert (property_code, business_date, alert_at, alert_type, severity, title, camera_id, customer_id, source_id) \
             VALUES ($1, common.fn_business_date(), common.fn_business_now(), '01', '03', '출입제한자가 입장을 시도했습니다', (SELECT min(camera_id) FROM surveillance.camera WHERE property_code = $1 AND scene_code = '01'), $2, $3)",
            &[&property, &customer_id, &id],
        )
        .await?;
    }
    if reason.is_none() && e.customer_status == "02" {
        exec(tx, "UPDATE customer.customer SET customer_status = '01', updated_at = now() WHERE customer_id = $1", &[&customer_id]).await?;
    }
    Ok(reason.is_none())
}

/// 고객 정보를 만들지 않고 돌려보낸 사람
pub async fn turn_away(tx: &Transaction<'_>, codes: &Codes, input: &Input<'_>, property: &str, user_id: &str) -> AppResult<()> {
    require_open(tx, property).await?;
    let reason = input.code(codes, "DENY_REASON", "reason", "거절 사유")?;
    let country = input.opt("country");
    exec(
        tx,
        "INSERT INTO casino.admission (business_date, property_code, admitted_at, nationality_code, decision, deny_reason, checked_by) \
         VALUES (common.fn_business_date(), $1, common.fn_business_now(), (SELECT country_code FROM common.country WHERE country_code = $2), '02', $3, $4)",
        &[&property, &country, &reason, &user_id],
    )
    .await?;
    Ok(())
}

/// 처음 온 고객을 등록하거나, 호텔 고객에게 카지노 신분 확인을 더한다. 신분증 번호는 암호화해 저장한다
pub async fn register(tx: &Transaction<'_>, codes: &Codes, vault: &Vault, input: &Input<'_>, user_id: &str) -> AppResult<i64> {
    let name = input.text("name", "여권 영문 이름", 60)?.to_uppercase();
    let country = input.text("country", "국적", 3)?;
    let birth = input.date("birth", "생년월일")?;
    let gender = input.get("gender");
    let doc_type = input.code(codes, "DOCUMENT_TYPE", "document_type", "신분증 종류")?;
    let doc_no = input.text("document_no", "신분증 번호", 20)?.to_uppercase();
    let expiry = input.date("expiry", "신분증 유효기간")?;
    let day = today(tx).await?;
    if !matches!(gender, "M" | "F") {
        return rule("성별을 골라 주세요.");
    }
    if !doc_no.chars().all(|c| c.is_ascii_alphanumeric()) || doc_no.len() < 5 {
        return rule("신분증 번호는 영문자와 숫자 5자 이상으로 적어 주세요.");
    }
    if country == "KOR" && doc_type != "03" {
        return rule("내국인은 등록할 수 없습니다. 해외이주자는 신분증 종류에서 영주권 증명을 골라 주세요.");
    }
    if country != "KOR" && doc_type == "03" {
        return rule("영주권 증명은 한국 국적의 해외이주자만 씁니다.");
    }
    if age_at(birth, day) < param(tx, "ADMIT_MIN_AGE").await? as i32 {
        return rule("19세 미만은 등록할 수 없습니다.");
    }
    if expiry < day {
        return rule("유효기간이 지난 신분증입니다.");
    }
    if !input.on("consent") {
        return rule("개인정보 수집·이용 동의를 받아 주세요.");
    }
    if value_opt::<String>(tx, "SELECT country_name FROM common.country WHERE country_code = $1", &[&country]).await?.is_none() {
        return rule("국적을 골라 주세요.");
    }
    let hash = vault.lookup(&doc_no);
    queue_up(tx, &format!("document:{hash}")).await?;
    let known: Option<String> = value_opt(
        tx,
        "SELECT c.customer_no FROM customer.identity_document d JOIN customer.customer c USING (customer_id) WHERE d.document_no_hash = $1 LIMIT 1",
        &[&hash],
    )
    .await?;
    if let Some(no) = known {
        return rule(format!("이미 등록된 신분증입니다(고객번호 {no}). 검색해서 입장 처리해 주세요."));
    }
    let resident = if country == "KOR" { "02" } else { "01" };
    let id = next_id(tx, "customer.customer", "customer_id").await?;
    exec(
        tx,
        "INSERT INTO customer.customer (customer_id, customer_no, customer_name, nationality_code, resident_type, birth_date, gender, casino_yn, channel_code, registered_date, risk_grade, next_kyc_date, marketing_yn, customer_status) OVERRIDING SYSTEM VALUE \
         VALUES ($1, 'CB' || lpad($1::bigint::text, 8, '0'), $2, $3, $4, $5, $6, 'Y', '01', $7::date, '01', ($7::date + make_interval(months => common.fn_param('KYC_CYCLE_LOW')::int))::date, $8, '01')",
        &[&id, &name, &country, &resident, &birth, &gender, &day, &if input.on("marketing") { "Y" } else { "N" }],
    )
    .await?;
    exec(
        tx,
        "INSERT INTO customer.identity_document (customer_id, document_type, issuing_country_code, document_no_enc, document_no_hash, document_no_masked, expiry_date, verified_at, verified_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, common.fn_business_now(), $8)",
        &[&id, &doc_type, &country, &vault.seal(&doc_no)?, &hash, &mask(&doc_no), &expiry, &user_id],
    )
    .await?;
    exec(tx, "INSERT INTO customer.membership (customer_id, tier_code, joined_date, tier_valid_until) VALUES ($1, '01', $2, customer.fn_tier_valid_until($2))", &[&id, &day]).await?;
    exec(
        tx,
        "INSERT INTO customer.consent (customer_id, consent_type, consent_yn, consent_at, channel_code) SELECT $1, v.t, v.yn, common.fn_business_now(), '01' FROM (VALUES ('01', 'Y'), ('02', $2)) v(t, yn)",
        &[&id, &if input.on("marketing") { "Y" } else { "N" }],
    )
    .await?;
    exec(
        tx,
        "INSERT INTO compliance.kyc_review (customer_id, review_type, reviewed_date, next_review_date, risk_grade, reviewed_by) SELECT customer_id, '01', $2, next_kyc_date, '01', $3 FROM customer.customer WHERE customer_id = $1",
        &[&id, &day, &user_id],
    )
    .await?;
    Ok(id)
}

/// 칩스전표를 발행한다. 딜러 이름, 피트 감독(발행자), 케이지 담당이 함께 남는다
pub async fn issue_slip(
    tx: &Transaction<'_>,
    codes: &Codes,
    input: &Input<'_>,
    table_id: i32,
    property: &str,
    user_id: &str,
) -> AppResult<String> {
    let kind = input.code(codes, "SLIP_TYPE", "slip_type", "전표 종류")?;
    let amount = input.won("amount", "금액", 1_000_000)?;
    let dealer = input.text("dealer", "딜러 이름", 30)?;
    let cage_user = input.text("cage_user", "칩스 담당", 30)?;
    require_open(tx, property).await?;
    let found: Option<String> = value_opt(
        tx,
        "SELECT user_name FROM common.app_user WHERE user_id = $1 AND role_code = 'CAGE' AND property_code = $2 AND user_status = '01'",
        &[&cage_user, &property],
    )
    .await?;
    if found.is_none() {
        return rule("칩스를 내주거나 받은 케이지 담당을 골라 주세요.");
    }
    queue_up(tx, &format!("slip:{property}")).await?;
    let status: Option<String> = value_opt(
        tx,
        "SELECT day_status::text FROM casino.table_day WHERE table_id = $1 AND business_date = common.fn_business_date() FOR UPDATE",
        &[&table_id],
    )
    .await?;
    if status.as_deref() != Some("01") {
        return rule("칩스를 이미 마감한 테이블입니다. 전표가 더 있다면 마감칩스를 다시 세어 주세요.");
    }
    if kind == "01" {
        let left: i64 = value(
            tx,
            "SELECT expected_chip::bigint FROM cage.cage_day WHERE property_code = $1 AND business_date = common.fn_business_date()",
            &[&property],
        )
        .await?;
        if amount > left {
            return rule("케이지에 남은 칩스보다 많습니다.");
        }
    }
    let no: String = value(
        tx,
        "INSERT INTO casino.chip_slip (slip_no, business_date, property_code, table_id, slip_type, amount, issued_at, dealer_name, supervisor_user_id, cage_user_id) \
         SELECT CASE $3::text WHEN '01' THEN 'F' ELSE 'R' END || $1::text || to_char(common.fn_business_date(), 'YYMMDD') || '-' || lpad((count(*) + 1)::text, 4, '0'), \
                common.fn_business_date(), $1, $2, $3, $4::bigint, common.fn_business_now(), $5, $6, $7 FROM casino.chip_slip WHERE property_code = $1 AND business_date = common.fn_business_date() RETURNING slip_no",
        &[&property, &table_id, &kind, &amount, &dealer, &user_id, &cage_user],
    )
    .await?;
    refresh(tx, property).await?;
    Ok(no)
}

/// 전표는 고치지 않고 무효로 돌린다. 발행한 사람은 자기 전표를 무효로 돌릴 수 없다
pub async fn void_slip(tx: &Transaction<'_>, input: &Input<'_>, slip_id: i64, property: &str, user_id: &str) -> AppResult<i32> {
    let reason = input.text("reason", "무효 사유", 200)?;
    require_open(tx, property).await?;
    row_struct! {
        struct Slip {
            table_id: i32,
            issuer: String,
            slip_status: String,
            day_status: String,
        }
    }
    let slip: Slip = opt(
        tx,
        "SELECT s.table_id, s.supervisor_user_id AS issuer, s.slip_status, d.day_status FROM casino.chip_slip s JOIN casino.table_day d USING (table_id, business_date) \
          WHERE s.slip_id = $1 AND s.property_code = $2 AND s.business_date = common.fn_business_date() FOR UPDATE OF s",
        &[&slip_id, &property],
    )
    .await?
    .ok_or(AppError::NotFound)?;
    if slip.slip_status != "01" {
        return rule("이미 무효로 돌린 전표입니다.");
    }
    if slip.issuer == user_id {
        return rule("자기가 발행한 전표는 다른 감독자가 무효로 돌려야 합니다.");
    }
    if slip.day_status != "01" {
        return rule("칩스를 이미 마감한 테이블의 전표입니다.");
    }
    exec(
        tx,
        "UPDATE casino.chip_slip SET slip_status = '02', void_reason = $2, voided_by = $3 WHERE slip_id = $1",
        &[&slip_id, &reason, &user_id],
    )
    .await?;
    refresh(tx, property).await?;
    Ok(slip.table_id)
}

/// 전표나 거래가 생기면 테이블과 케이지의 하루 합계를 다시 계산한다
pub async fn refresh(tx: &impl GenericClient, property: &str) -> anyhow::Result<()> {
    exec(tx, "SELECT casino.fn_refresh_table_day(common.fn_business_date(), common.fn_business_date(), $1::text)", &[&property]).await?;
    exec(tx, "SELECT cage.fn_refresh_cage_day(common.fn_business_date(), common.fn_business_date(), $1::text)", &[&property]).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entrant() -> Entrant {
        let d = |y, m, d| NaiveDate::from_ymd_opt(y, m, d);
        Entrant {
            customer_id: 1,
            customer_no: "CB00000001".into(),
            customer_name: "WANG JING".into(),
            country_name: "중국".into(),
            resident_type: "01".into(),
            birth_date: d(1990, 1, 1),
            customer_status: "01".into(),
            casino_member: true,
            tier_name: None,
            next_kyc_date: d(2027, 1, 1),
            document_type: Some("01".into()),
            document_masked: None,
            document_expiry: d(2030, 1, 1),
            exclusion_name: None,
            exclusion_end: None,
            inside: false,
        }
    }

    #[test]
    fn admission_rules() {
        let day = NaiveDate::from_ymd_opt(2026, 12, 27).unwrap();
        let reason = |e: &Entrant| judge(e, day, 19).deny.map(|d| d.0);
        assert_eq!(reason(&entrant()), None);
        assert_eq!(reason(&Entrant { resident_type: "03".into(), ..entrant() }), Some("02"), "내국인");
        assert_eq!(reason(&Entrant { resident_type: "02".into(), ..entrant() }), None, "해외이주자는 들어간다");
        // 생일 하루 전까지는 19세가 아니다
        assert_eq!(reason(&Entrant { birth_date: NaiveDate::from_ymd_opt(2007, 12, 28), ..entrant() }), Some("03"));
        assert_eq!(reason(&Entrant { birth_date: NaiveDate::from_ymd_opt(2007, 12, 27), ..entrant() }), None);
        assert_eq!(reason(&Entrant { birth_date: None, ..entrant() }), Some("03"));
        assert_eq!(reason(&Entrant { exclusion_name: Some("본인 신청".into()), ..entrant() }), Some("04"));
        assert_eq!(reason(&Entrant { document_type: None, ..entrant() }), Some("01"));
        assert_eq!(reason(&Entrant { document_expiry: NaiveDate::from_ymd_opt(2026, 12, 26), ..entrant() }), Some("01"));
        assert_eq!(
            judge(&Entrant { inside: true, next_kyc_date: NaiveDate::from_ymd_opt(2026, 1, 1), ..entrant() }, day, 19).cautions.len(),
            2
        );
    }
}

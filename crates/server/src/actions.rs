//! 업무 처리(쓰기) API. 모든 변경은 감사로그와 한 트랜잭션으로 묶는다.
use crate::{auth::{audit, User}, error::{bad, forbidden, reject, ApiError, ApiResult}, App};
use axum::{extract::State, http::StatusCode, Json};
use cbr_domain::{admission::{self, Applicant}, aml, crypto::mask_id, pricing, tito};
use chrono::{Duration, NaiveDate};
use rand::RngCore;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::{Executor, PgConnection};

async fn biz_date(c: &mut PgConnection) -> Result<NaiveDate, sqlx::Error> {
    sqlx::query_scalar("SELECT param_value::date FROM ir.system_param WHERE param_key = 'BIZ_DATE'").fetch_one(c).await
}
fn nonce() -> [u8; 12] {
    let mut n = [0u8; 12];
    rand::rngs::OsRng.fill_bytes(&mut n);
    n
}
fn won(v: i64) -> String {
    let s = v.abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    format!("{}{out}원", if v < 0 { "-" } else { "" })
}
const MAX_AMOUNT: i64 = 10_000_000_000;

// ───────────── CMS ─────────────
#[derive(Deserialize)]
pub struct AdmissionReq {
    casino_id: String,
    doc_type: String,
    #[serde(default)]
    doc_no: String,
    #[serde(default)]
    nationality: String,
    birth_date: Option<NaiveDate>,
    #[serde(default)]
    name_en: String,
    #[serde(default)]
    gender: String,
    #[serde(default)]
    casino_staff: bool,
}

pub async fn admission(State(app): State<App>, user: User, Json(q): Json<AdmissionReq>) -> ApiResult {
    user.need(&["CASINO"])?;
    if !["PASSPORT", "PR_CARD", "NONE"].contains(&q.doc_type.as_str()) {
        return bad("확인서류 구분이 올바르지 않습니다");
    }
    let mut tx = app.db.begin().await?;
    let day = biz_date(&mut tx).await?;
    let nat = q.nationality.trim().to_uppercase();
    let doc = q.doc_no.trim().to_uppercase();
    let has_doc = q.doc_type != "NONE";
    if has_doc {
        if nat.len() != 3 || !nat.bytes().all(|b| b.is_ascii_uppercase()) {
            return bad("국적은 ISO 3자리 코드로 입력하세요 (예: JPN)");
        }
        if !(6..=15).contains(&doc.len()) || !doc.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return bad("서류번호는 영문·숫자 6~15자리로 입력하세요");
        }
        if q.birth_date.is_none_or(|b| b > day) {
            return bad("생년월일을 확인하세요");
        }
    }
    let known: Option<(i64, String, NaiveDate, String, String)> = if has_doc {
        sqlx::query_as("SELECT customer_id, nationality::text, birth_date, resident_type, name_en FROM ir.customer WHERE id_doc_hash = $1")
            .bind(app.cipher.blind_index(&doc)).fetch_optional(&mut *tx).await?
    } else {
        None
    };
    // 이미 등록된 서류번호인데 국적·생년월일이 다르면 위변조·오입력 가능성이 있어 판정하지 않는다
    if let Some(k) = &known {
        if k.1 != nat || Some(k.2) != q.birth_date {
            audit(&mut tx, &user.login, &user.ip, "ADMISSION_MISMATCH", "cms.admission", Some(k.0), json!({ "casino": q.casino_id })).await?;
            tx.commit().await?;
            return reject("등록된 고객정보와 국적 또는 생년월일이 다릅니다. 서류를 다시 확인하세요");
        }
    }
    let excluded: bool = match &known {
        Some(k) => sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM cmp.exclusion WHERE customer_id = $1 AND start_on <= $2 AND (end_on IS NULL OR end_on >= $2))").bind(k.0).bind(day).fetch_one(&mut *tx).await?,
        None => false,
    };
    let verdict = admission::check(
        &Applicant {
            nationality: &nat,
            overseas_korean: q.doc_type == "PR_CARD",
            birth_date: q.birth_date.unwrap_or(day),
            doc_type: &q.doc_type,
            excluded,
            casino_staff: q.casino_staff,
        },
        day,
    );
    let mut customer = known.as_ref().map(|k| k.0);
    if verdict.is_ok() && customer.is_none() {
        let name = q.name_en.trim().to_uppercase();
        if name.len() < 2 || name.len() > 60 {
            return bad("신규 고객입니다. 영문 성명을 입력하세요");
        }
        if q.gender != "M" && q.gender != "F" {
            return bad("신규 고객입니다. 여권에 적힌 성별을 선택하세요");
        }
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO ir.customer (member_no, name_en, nationality, resident_type, birth_date, gender, id_doc_enc, id_doc_hash, id_doc_mask, tier_code, joined_on)
             VALUES ('CB' || lpad((10000000 + nextval('ir.customer_customer_id_seq'))::text, 8, '0'), $1, $2, $3, $4, $9, $5, $6, $7, 'CLASSIC', $8) RETURNING customer_id",
        )
        .bind(&name).bind(&nat).bind(if nat == "KOR" { "OVERSEAS_KR" } else { "FOREIGN" }).bind(q.birth_date)
        .bind(app.cipher.encrypt(&doc, nonce())).bind(app.cipher.blind_index(&doc)).bind(mask_id(&doc)).bind(day).bind(&q.gender)
        .fetch_one(&mut *tx).await?;
        customer = Some(id);
    }
    let deny = verdict.err();
    let found = sqlx::query("INSERT INTO cms.admission (casino_id, biz_date, requested_at, customer_id, nationality, doc_type, result, deny_reason)
                 SELECT casino_id, $2, now(), $3, nullif($4, ''), $5, $6, $7 FROM cms.casino WHERE casino_id = $1")
        .bind(&q.casino_id).bind(day).bind(customer).bind(if has_doc { nat.as_str() } else { "" }).bind(&q.doc_type)
        .bind(if deny.is_some() { "DENY" } else { "ALLOW" }).bind(deny.map(|d| d.code()))
        .execute(&mut *tx).await?.rows_affected();
    if found == 0 {
        return bad("카지노를 선택하세요");
    }
    audit(&mut tx, &user.login, &user.ip, "ADMISSION", "cms.admission", customer, json!({ "casino": q.casino_id, "result": deny.map_or("ALLOW", |d| d.code()) })).await?;
    tx.commit().await?;
    Ok(Json(json!({ "allowed": deny.is_none(), "customer_id": customer, "message": deny.map_or("입장을 허용했습니다", |d| d.message()) })))
}

#[derive(Deserialize)]
pub struct CageReq {
    casino_id: String,
    customer_id: Option<i64>,
    txn_type: String,
    pay_method: String,
    #[serde(default)]
    currency: String,
    amount: i64,
}

pub async fn cage(State(app): State<App>, user: User, Json(q): Json<CageReq>) -> ApiResult {
    user.need(&["CASINO"])?;
    let Some(emp) = user.emp_id else { return forbidden() };
    let fx = matches!(q.txn_type.as_str(), "FX_BUY" | "FX_SELL");
    if !fx && !matches!(q.txn_type.as_str(), "CHIP_BUY" | "CHIP_CASH") || !matches!(q.pay_method.as_str(), "CASH" | "WIRE") {
        return bad("거래구분을 확인하세요");
    }
    if q.amount <= 0 || q.amount > MAX_AMOUNT {
        return bad("금액은 1원 이상 100억원 이하로 입력하세요");
    }
    let mut tx = app.db.begin().await?;
    let day = biz_date(&mut tx).await?;
    let (rate, krw, base): (Option<f64>, i64, f64) = if fx {
        let r: Option<(f64, f64)> = sqlx::query_as("SELECT (CASE WHEN $2 = 'FX_BUY' THEN buy_rate ELSE sell_rate END)::float8, base_rate::float8 FROM ir.fx_rate WHERE currency = $1 ORDER BY rate_date DESC LIMIT 1")
            .bind(&q.currency).bind(&q.txn_type).fetch_optional(&mut *tx).await?;
        let Some((r, base)) = r else { return bad("취급하지 않는 통화입니다") };
        (Some(r), (q.amount as f64 * r) as i64, base)
    } else {
        (None, q.amount, 1.0)
    };
    if krw <= 0 {
        return bad("원화 환산금액이 1원 미만입니다");
    }
    let usd: f64 = sqlx::query_scalar("SELECT base_rate::float8 FROM ir.fx_rate WHERE currency = 'USD' ORDER BY rate_date DESC LIMIT 1").fetch_one(&mut *tx).await?;
    let need_kyc = if fx { aml::kyc_required_fx(q.amount, base, usd) } else { aml::kyc_required_chip(krw) };
    let mut verified = false;
    if let Some(c) = q.customer_id {
        // 같은 고객의 동시 거래를 직렬화해 일 누계 판단이 어긋나지 않게 한다
        sqlx::query("SELECT pg_advisory_xact_lock(730003, $1)").bind((c % i32::MAX as i64) as i32).execute(&mut *tx).await?;
        let admitted: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM cms.admission WHERE customer_id = $1 AND casino_id = $2 AND biz_date = $3 AND result = 'ALLOW')")
            .bind(c).bind(&q.casino_id).bind(day).fetch_one(&mut *tx).await?;
        if !admitted {
            return reject(format!("고객 {c}번은 영업일 {day}에 입장 기록이 없습니다. 입장 확인을 먼저 처리하세요"));
        }
        verified = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM cmp.kyc_record WHERE customer_id = $1 AND $2 BETWEEN verified_on AND next_due_on)").bind(c).bind(day).fetch_one(&mut *tx).await?;
    }
    if need_kyc && !verified {
        audit(&mut tx, &user.login, &user.ip, "CAGE_BLOCKED", "cms.cage_txn", q.customer_id, json!({ "krw": krw, "reason": "KYC" })).await?;
        tx.commit().await?;
        let msg = format!("{} 거래는 고객확인이 필요합니다. 유효한 고객확인 기록이 없어 처리하지 않았습니다 (특정금융정보법 제5조의2)", won(krw));
        return Err(ApiError::Biz(StatusCode::CONFLICT, "KYC_REQUIRED", msg));
    }
    let id: Option<i64> = sqlx::query_scalar(
        "INSERT INTO cms.cage_txn (casino_id, biz_date, txn_at, customer_id, txn_type, pay_method, currency, fcy_amount, fx_rate, krw_amount, kyc_verified, cashier_id)
         SELECT casino_id, $2, now(), $3, $4, $5, $6, $7, $8::float8::numeric(12,4), $9, $10, $11 FROM cms.casino WHERE casino_id = $1 RETURNING txn_id",
    )
    .bind(&q.casino_id).bind(day).bind(q.customer_id).bind(&q.txn_type).bind(if fx { "CASH" } else { &q.pay_method })
    .bind(if fx { q.currency.as_str() } else { "KRW" }).bind(fx.then_some(q.amount)).bind(rate).bind(krw).bind(verified).bind(emp)
    .fetch_optional(&mut *tx).await?;
    let Some(id) = id else { return bad("카지노를 선택하세요") };
    let (mut cin, mut cout, mut ctr) = (0i64, 0i64, false);
    if let Some(c) = q.customer_id {
        (cin, cout) = sqlx::query_as(
            "SELECT coalesce(sum(t.krw_amount) FILTER (WHERE t.txn_type = 'CHIP_BUY'), 0)::int8, coalesce(sum(t.krw_amount) FILTER (WHERE t.txn_type = 'CHIP_CASH'), 0)::int8
             FROM cms.cage_txn t JOIN ir.property p ON p.property_id = t.casino_id
             WHERE t.customer_id = $1 AND t.biz_date = $2 AND t.pay_method = 'CASH' AND p.company_id = (SELECT company_id FROM ir.property WHERE property_id = $3)",
        ).bind(c).bind(day).bind(&q.casino_id).fetch_one(&mut *tx).await?;
        if aml::ctr_required(cin, cout) {
            ctr = true;
            sqlx::query("INSERT INTO cmp.ctr_report (company_id, customer_id, biz_date, cash_in, cash_out, due_on)
                         SELECT company_id, $2, $3, $4, $5, $6 FROM ir.property WHERE property_id = $1
                         ON CONFLICT (company_id, customer_id, biz_date) DO UPDATE SET cash_in = excluded.cash_in, cash_out = excluded.cash_out, status = 'PENDING', reported_at = NULL")
                .bind(&q.casino_id).bind(c).bind(day).bind(cin).bind(cout).bind(aml::ctr_due(day)).execute(&mut *tx).await?;
        }
    }
    audit(&mut tx, &user.login, &user.ip, "CAGE_TXN", &format!("cms.cage_txn/{id}"), q.customer_id, json!({ "type": q.txn_type, "krw": krw, "ctr": ctr })).await?;
    tx.commit().await?;
    let mut msg = format!("거래번호 {id}번, {} 처리했습니다.", won(krw));
    if ctr {
        msg += &format!(" 당일 현금 누계(영수 {}, 지급 {})가 1천만원 이상이라 고액현금거래보고 대상으로 등록했습니다.", won(cin), won(cout));
    }
    Ok(Json(json!({ "txn_id": id, "ctr": ctr, "message": msg })))
}

// ───────────── 준법 ─────────────
#[derive(Deserialize)]
pub struct KycReq {
    customer_id: i64,
    risk_grade: String,
    #[serde(default)]
    fund_source: String,
}
pub async fn kyc(State(app): State<App>, user: User, Json(q): Json<KycReq>) -> ApiResult {
    user.need(&["AML", "CASINO"])?;
    if !["LOW", "MID", "HIGH"].contains(&q.risk_grade.as_str()) {
        return bad("위험등급을 선택하세요");
    }
    let edd = q.risk_grade == "HIGH";
    let src = q.fund_source.trim();
    if edd && src.is_empty() {
        return bad("고위험 고객은 강화된 고객확인 대상입니다. 자금원천을 입력하세요");
    }
    let mut tx = app.db.begin().await?;
    let day = biz_date(&mut tx).await?;
    let due = aml::next_kyc_due(&q.risk_grade, day);
    let n = sqlx::query("INSERT INTO cmp.kyc_record (customer_id, kyc_level, verified_on, next_due_on, risk_grade, fund_source) SELECT customer_id, $2, $3, $4, $5, nullif($6, '') FROM ir.customer WHERE customer_id = $1")
        .bind(q.customer_id).bind(if edd { "EDD" } else { "CDD" }).bind(day).bind(due).bind(&q.risk_grade).bind(src).execute(&mut *tx).await?.rows_affected();
    if n == 0 {
        return reject("등록되지 않은 고객번호입니다");
    }
    audit(&mut tx, &user.login, &user.ip, "KYC", "cmp.kyc_record", Some(q.customer_id), json!({ "risk": q.risk_grade })).await?;
    tx.commit().await?;
    Ok(Json(json!({ "message": format!("고객확인을 등록했습니다. 다음 확인기한은 {due}입니다") })))
}

#[derive(Deserialize)]
pub struct RevealReq {
    customer_id: i64,
    reason: String,
}
pub async fn reveal_id(State(app): State<App>, user: User, Json(q): Json<RevealReq>) -> ApiResult {
    user.need(&["AML"])?;
    if q.reason.trim().chars().count() < 5 {
        return bad("열람 사유를 5자 이상 입력하세요");
    }
    let mut tx = app.db.begin().await?;
    let enc: Option<Option<Vec<u8>>> = sqlx::query_scalar("SELECT id_doc_enc FROM ir.customer WHERE customer_id = $1").bind(q.customer_id).fetch_optional(&mut *tx).await?;
    let Some(enc) = enc.flatten() else { return reject("저장된 여권번호가 없습니다") };
    let Some(plain) = app.cipher.decrypt(&enc) else { return Err(ApiError::Internal("여권번호 복호화 실패: CBR_ID_SECRET 불일치".into())) };
    audit(&mut tx, &user.login, &user.ip, "ID_DOC_VIEW", "ir.customer.id_doc", Some(q.customer_id), json!({ "reason": q.reason.trim() })).await?;
    tx.commit().await?;
    Ok(Json(json!({ "message": format!("고객 {}번 여권번호: {plain} (열람 기록을 남겼습니다)", q.customer_id) })))
}

#[derive(Deserialize)]
pub struct IdReq {
    id: i64,
}
pub async fn ctr_report(State(app): State<App>, user: User, Json(q): Json<IdReq>) -> ApiResult {
    user.need(&["AML"])?;
    let mut tx = app.db.begin().await?;
    let c: Option<i64> = sqlx::query_scalar("UPDATE cmp.ctr_report SET status = 'REPORTED', reported_at = now() WHERE ctr_id = $1 AND status = 'PENDING' RETURNING customer_id").bind(q.id).fetch_optional(&mut *tx).await?;
    let Some(c) = c else { return reject("이미 보고했거나 없는 건입니다") };
    audit(&mut tx, &user.login, &user.ip, "CTR_REPORT", &format!("cmp.ctr_report/{}", q.id), Some(c), json!({})).await?;
    tx.commit().await?;
    Ok(Json(json!({ "message": "보고 완료로 처리했습니다. 데모이므로 금융정보분석원으로 전송하지는 않습니다" })))
}

#[derive(Deserialize)]
pub struct StrReq {
    id: i64,
    report: bool,
    note: String,
}
pub async fn str_decide(State(app): State<App>, user: User, Json(q): Json<StrReq>) -> ApiResult {
    user.need(&["AML"])?;
    if q.note.trim().chars().count() < 5 {
        return bad("판단 의견을 5자 이상 입력하세요");
    }
    let mut tx = app.db.begin().await?;
    let st = if q.report { "REPORTED" } else { "CLOSED" };
    let c: Option<i64> = sqlx::query_scalar("UPDATE cmp.str_case SET status = $2, decided_by = $3, decided_at = now(), decision_note = $4 WHERE case_id = $1 AND status = 'OPEN' RETURNING customer_id")
        .bind(q.id).bind(st).bind(&user.login).bind(q.note.trim()).fetch_optional(&mut *tx).await?;
    let Some(c) = c else { return reject("이미 처리했거나 없는 건입니다") };
    audit(&mut tx, &user.login, &user.ip, "STR_DECIDE", &format!("cmp.str_case/{}", q.id), Some(c), json!({ "status": st })).await?;
    tx.commit().await?;
    Ok(Json(json!({ "message": if q.report { "의심거래 보고로 처리했습니다" } else { "의심 해소로 종결했습니다" } })))
}

pub async fn aml_scan(State(app): State<App>, user: User) -> ApiResult {
    user.need(&["AML"])?;
    let count = "SELECT (SELECT count(*) FROM cmp.ctr_report) , (SELECT count(*) FROM cmp.str_case)";
    let mut tx = app.db.begin().await?;
    let before: (i64, i64) = sqlx::query_as(count).fetch_one(&mut *tx).await?;
    tx.execute(crate::db::AML_SCAN).await?;
    let after: (i64, i64) = sqlx::query_as(count).fetch_one(&mut *tx).await?;
    let (c, s) = (after.0 - before.0, after.1 - before.1);
    audit(&mut tx, &user.login, &user.ip, "AML_SCAN", "cmp", None, json!({ "ctr": c, "str": s })).await?;
    tx.commit().await?;
    Ok(Json(json!({ "message": format!("탐지를 마쳤습니다. 신규 고액현금거래 {c}건, 의심거래 {s}건") })))
}

// ───────────── TITO ─────────────
#[derive(Deserialize)]
pub struct IssueReq {
    machine_id: i32,
    amount: i64,
}
pub async fn tito_issue(State(app): State<App>, user: User, Json(q): Json<IssueReq>) -> ApiResult {
    user.need(&["CASINO"])?;
    if q.amount < 100 || q.amount > 5_000_000 || q.amount % 100 != 0 {
        return bad("티켓 금액은 100원 단위로 100원 이상 500만원 이하여야 합니다. 초과분은 수기지급 대상입니다");
    }
    let mut tx = app.db.begin().await?;
    let day = biz_date(&mut tx).await?;
    let m: Option<(String, String)> = sqlx::query_as("SELECT casino_id, status FROM cms.machine WHERE machine_id = $1").bind(q.machine_id).fetch_optional(&mut *tx).await?;
    let Some((casino, status)) = m else { return reject("등록되지 않은 머신번호입니다") };
    if status != "ACTIVE" {
        return reject("사용 중지된 머신입니다");
    }
    let no = tito::new_validation_no(&casino, day, &mut rand::rngs::OsRng);
    let id: i64 = sqlx::query_scalar("INSERT INTO tito.ticket (validation_no, casino_id, issue_machine_id, issue_biz_date, issued_at, amount, status, expires_on) VALUES ($1, $2, $3, $4, now(), $5, 'ISSUED', $6) RETURNING ticket_id")
        .bind(&no).bind(&casino).bind(q.machine_id).bind(day).bind(q.amount).bind(day + Duration::days(tito::VALID_DAYS)).fetch_one(&mut *tx).await?;
    ticket_event(&mut tx, id, "ISSUE", &user.login).await?;
    audit(&mut tx, &user.login, &user.ip, "TICKET_ISSUE", &format!("tito.ticket/{id}"), None, json!({ "amount": q.amount })).await?;
    tx.commit().await?;
    Ok(Json(json!({ "validation_no": no, "message": format!("티켓을 발행했습니다. 검증번호 {no}, {}", won(q.amount)) })))
}
async fn ticket_event(c: &mut PgConnection, id: i64, kind: &str, detail: &str) -> Result<(), sqlx::Error> {
    sqlx::query("INSERT INTO tito.ticket_event (ticket_id, event_kind, event_at, detail) VALUES ($1, $2, now(), $3)").bind(id).bind(kind).bind(detail).execute(c).await?;
    Ok(())
}

#[derive(Deserialize)]
pub struct TicketReq {
    validation_no: String,
    casino_id: String,
    #[serde(default)]
    reason: String,
}
/// 창구 회수. 상태를 조건으로 한 UPDATE 한 번으로 처리해 동시에 여러 창구에서 제시해도 한 번만 지급된다.
pub async fn tito_redeem(State(app): State<App>, user: User, Json(q): Json<TicketReq>) -> ApiResult {
    user.need(&["CASINO"])?;
    let no = q.validation_no.replace([' ', '-'], "");
    if !tito::is_well_formed(&no) {
        return bad("검증번호가 올바르지 않습니다. 18자리 숫자를 다시 확인하세요");
    }
    let mut tx = app.db.begin().await?;
    let day = biz_date(&mut tx).await?;
    let hit: Option<(i64, i64)> = sqlx::query_as(
        "UPDATE tito.ticket SET status = 'REDEEMED', redeem_channel = 'CAGE', redeem_biz_date = $3, redeemed_at = now()
         WHERE validation_no = $1 AND casino_id = $2 AND status = 'ISSUED' AND expires_on >= $3 RETURNING ticket_id, amount",
    ).bind(&no).bind(&q.casino_id).bind(day).fetch_optional(&mut *tx).await?;
    if let Some((id, amount)) = hit {
        ticket_event(&mut tx, id, "REDEEM", "CAGE").await?;
        audit(&mut tx, &user.login, &user.ip, "TICKET_REDEEM", &format!("tito.ticket/{id}"), None, json!({ "amount": amount })).await?;
        tx.commit().await?;
        return Ok(Json(json!({ "amount": amount, "message": format!("{} 지급 처리했습니다", won(amount)) })));
    }
    let t: Option<(i64, String, String, NaiveDate)> = sqlx::query_as("SELECT ticket_id, status, casino_id, expires_on FROM tito.ticket WHERE validation_no = $1").bind(&no).fetch_optional(&mut *tx).await?;
    let why = match &t {
        None => "발행 기록이 없는 티켓입니다".to_string(),
        Some((_, _, c, _)) if *c != q.casino_id => "다른 영업장에서 발행한 티켓입니다".to_string(),
        Some((_, s, _, _)) if s == "REDEEMED" => "이미 지급한 티켓입니다".to_string(),
        Some((_, s, _, _)) if s == "VOID" => "무효 처리한 티켓입니다".to_string(),
        Some((_, _, _, e)) => format!("유효기간이 {e}에 끝난 티켓입니다"),
    };
    if let Some((id, ..)) = t {
        ticket_event(&mut tx, id, "REJECT", &why).await?;
    }
    audit(&mut tx, &user.login, &user.ip, "TICKET_REJECT", "tito.ticket", None, json!({ "last4": &no[14..], "reason": why })).await?;
    tx.commit().await?;
    reject(why)
}
pub async fn tito_void(State(app): State<App>, user: User, Json(q): Json<TicketReq>) -> ApiResult {
    user.need(&["CASINO"])?;
    if q.reason.trim().chars().count() < 5 {
        return bad("무효 사유를 5자 이상 입력하세요");
    }
    let no = q.validation_no.replace([' ', '-'], "");
    let mut tx = app.db.begin().await?;
    let hit: Option<i64> = sqlx::query_scalar("UPDATE tito.ticket SET status = 'VOID' WHERE validation_no = $1 AND casino_id = $2 AND status = 'ISSUED' RETURNING ticket_id").bind(&no).bind(&q.casino_id).fetch_optional(&mut *tx).await?;
    let Some(id) = hit else { return reject("미사용 상태의 티켓만 무효 처리할 수 있습니다") };
    ticket_event(&mut tx, id, "VOID", q.reason.trim()).await?;
    audit(&mut tx, &user.login, &user.ip, "TICKET_VOID", &format!("tito.ticket/{id}"), None, json!({ "reason": q.reason.trim() })).await?;
    tx.commit().await?;
    Ok(Json(json!({ "message": "티켓을 무효 처리했습니다" })))
}

// ───────────── PMS ─────────────
#[derive(Deserialize)]
pub struct ReserveReq {
    room_type_id: i32,
    customer_id: i64,
    arrive_on: NaiveDate,
    nights: i64,
    plan_code: String,
    guests: i32,
}
pub async fn reserve(State(app): State<App>, user: User, Json(q): Json<ReserveReq>) -> ApiResult {
    user.need(&["HOTEL"])?;
    if !(1..=30).contains(&q.nights) || q.guests < 1 {
        return bad("숙박일수는 1~30박, 인원은 1명 이상이어야 합니다");
    }
    if q.plan_code == "CMP" {
        return bad("카지노 콤프 예약은 카지노 승인으로만 생성합니다");
    }
    let mut tx = app.db.begin().await?;
    let day = biz_date(&mut tx).await?;
    if q.arrive_on < day {
        return bad(format!("도착일은 영업일({day}) 이후여야 합니다"));
    }
    let depart = q.arrive_on + Duration::days(q.nights);
    // 같은 객실타입의 동시 예약을 직렬화해 초과예약을 막는다
    sqlx::query("SELECT pg_advisory_xact_lock(730004, $1)").bind(q.room_type_id).execute(&mut *tx).await?;
    let info: Option<(String, i32, i64)> = sqlx::query_as("SELECT hotel_id, max_guests, (SELECT count(*) FROM pms.room r WHERE r.room_type_id = t.room_type_id AND status <> 'OOO') FROM pms.room_type t WHERE room_type_id = $1").bind(q.room_type_id).fetch_optional(&mut *tx).await?;
    let Some((hotel, max_guests, rooms)) = info else { return bad("객실타입을 선택하세요") };
    if q.guests > max_guests {
        return bad(format!("이 객실은 최대 {max_guests}명까지 투숙할 수 있습니다"));
    }
    let (full, amount, priced): (Option<NaiveDate>, Option<i64>, i64) = sqlx::query_as(
        "WITH n AS (SELECT d::date AS d FROM generate_series($2::date, $3::date - 1, interval '1 day') d),
              u AS (SELECT n.d, count(r.reservation_id) c FROM n LEFT JOIN pms.reservation r ON r.room_type_id = $1 AND r.status IN ('RESERVED','CHECKED_IN') AND r.arrive_on <= n.d AND r.depart_on > n.d GROUP BY 1)
         SELECT (SELECT min(d) FROM u WHERE c >= $4),
                (SELECT sum(round(b.bar_price * p.price_factor / 100) * 100)::int8 FROM n JOIN prc.room_rate b ON b.room_type_id = $1 AND b.stay_date = n.d JOIN pms.rate_plan p ON p.plan_code = $5),
                (SELECT count(*) FROM n JOIN prc.room_rate b ON b.room_type_id = $1 AND b.stay_date = n.d)",
    ).bind(q.room_type_id).bind(q.arrive_on).bind(depart).bind(rooms).bind(&q.plan_code).fetch_one(&mut *tx).await?;
    if let Some(d) = full {
        return reject(format!("{d}에는 이 타입의 빈 객실이 없습니다"));
    }
    let (Some(amount), true) = (amount, priced == q.nights) else { return reject("숙박 기간의 객실 단가가 아직 등록되지 않았습니다") };
    let id: Option<i64> = sqlx::query_scalar(
        "INSERT INTO pms.reservation (hotel_id, customer_id, room_type_id, plan_code, channel, arrive_on, depart_on, guests, room_amount, status, booked_at)
         SELECT $1, customer_id, $3, $4, 'DESK', $5, $6, $7, $8, 'RESERVED', now() FROM ir.customer WHERE customer_id = $2 RETURNING reservation_id",
    ).bind(&hotel).bind(q.customer_id).bind(q.room_type_id).bind(&q.plan_code).bind(q.arrive_on).bind(depart).bind(q.guests).bind(amount).fetch_optional(&mut *tx).await?;
    let Some(id) = id else { return reject("등록되지 않은 고객번호입니다") };
    audit(&mut tx, &user.login, &user.ip, "RESERVE", &format!("pms.reservation/{id}"), Some(q.customer_id), json!({ "amount": amount })).await?;
    tx.commit().await?;
    Ok(Json(json!({ "reservation_id": id, "message": format!("예약번호 {id}번, 객실료 {}(부가세 별도)로 예약했습니다", won(amount)) })))
}

pub async fn checkin(State(app): State<App>, user: User, Json(q): Json<IdReq>) -> ApiResult {
    user.need(&["HOTEL"])?;
    let mut tx = app.db.begin().await?;
    let day = biz_date(&mut tx).await?;
    let r: Option<(i32, i64)> = sqlx::query_as("SELECT room_type_id, customer_id FROM pms.reservation WHERE reservation_id = $1 AND status = 'RESERVED' AND arrive_on = $2 FOR UPDATE").bind(q.id).bind(day).fetch_optional(&mut *tx).await?;
    let Some((rt, cust)) = r else { return reject("오늘 도착 예정인 예약이 아닙니다") };
    let room: Option<(i32, String)> = sqlx::query_as("SELECT room_id, room_no FROM pms.room WHERE room_type_id = $1 AND status = 'VC' ORDER BY room_no LIMIT 1 FOR UPDATE SKIP LOCKED").bind(rt).fetch_optional(&mut *tx).await?;
    let Some((room_id, room_no)) = room else { return reject("청소를 마친 빈 객실이 없습니다. 객실 상태를 먼저 바꾸세요") };
    sqlx::query("INSERT INTO pms.stay (reservation_id, room_id, period, checkin_at) SELECT reservation_id, $2, daterange(arrive_on, depart_on), now() FROM pms.reservation WHERE reservation_id = $1").bind(q.id).bind(room_id).execute(&mut *tx).await?;
    sqlx::query("UPDATE pms.reservation SET status = 'CHECKED_IN' WHERE reservation_id = $1").bind(q.id).execute(&mut *tx).await?;
    sqlx::query("UPDATE pms.room SET status = 'OC' WHERE room_id = $1").bind(room_id).execute(&mut *tx).await?;
    audit(&mut tx, &user.login, &user.ip, "CHECKIN", &format!("pms.reservation/{}", q.id), Some(cust), json!({ "room": room_no })).await?;
    tx.commit().await?;
    Ok(Json(json!({ "message": format!("{room_no}호에 체크인했습니다") })))
}

pub async fn checkout(State(app): State<App>, user: User, Json(q): Json<IdReq>) -> ApiResult {
    user.need(&["HOTEL"])?;
    let mut tx = app.db.begin().await?;
    let day = biz_date(&mut tx).await?;
    let s: Option<(i64, i32, String, i64, String, bool, NaiveDate)> = sqlx::query_as(
        "SELECT s.reservation_id, s.room_id, m.room_no, r.customer_id, r.plan_code, lower(s.period) = $2, r.depart_on
         FROM pms.stay s JOIN pms.reservation r USING (reservation_id) JOIN pms.room m USING (room_id)
         WHERE s.stay_id = $1 AND s.checkout_at IS NULL FOR UPDATE OF s",
    ).bind(q.id).bind(day).fetch_optional(&mut *tx).await?;
    let Some((rid, room_id, room_no, cust, plan, same_day, depart)) = s else { return reject("투숙 중인 건이 아닙니다") };
    if same_day {
        // 당일 퇴실은 1박 요금을 부과한다
        sqlx::query("INSERT INTO pms.folio_item (stay_id, biz_date, item_kind, net_amount, vat_amount)
                     SELECT $1, $2, 'ROOM', v, round(v / 10.0) FROM (SELECT round(b.bar_price * p.price_factor / 100) * 100 AS v FROM pms.reservation r JOIN prc.room_rate b ON b.room_type_id = r.room_type_id AND b.stay_date = $2 JOIN pms.rate_plan p USING (plan_code) WHERE r.reservation_id = $3) x")
            .bind(q.id).bind(day).bind(rid).execute(&mut *tx).await?;
    }
    let (room_part, extra): (i64, i64) = sqlx::query_as("SELECT coalesce(sum(net_amount + vat_amount) FILTER (WHERE item_kind = 'ROOM'), 0)::int8, coalesce(sum(net_amount + vat_amount) FILTER (WHERE item_kind <> 'ROOM'), 0)::int8 FROM pms.folio_item WHERE stay_id = $1").bind(q.id).fetch_one(&mut *tx).await?;
    let pays: Vec<(&str, i64)> = if plan == "CMP" { vec![("COMP", room_part), ("CARD", extra)] } else { vec![("CARD", room_part + extra)] };
    for (method, amt) in pays.iter().filter(|p| p.1 != 0) {
        sqlx::query("INSERT INTO pms.folio_item (stay_id, biz_date, item_kind, net_amount, pay_method) VALUES ($1, $2, 'PAYMENT', $3, $4)").bind(q.id).bind(day).bind(-amt).bind(method).execute(&mut *tx).await?;
    }
    if plan == "CMP" {
        // 실제 투숙한 만큼만 콤프 비용으로 확정한다
        sqlx::query("UPDATE cms.comp SET amount = $2 WHERE reservation_id = $1 AND amount <> $2 AND $2 > 0").bind(rid).bind(room_part).execute(&mut *tx).await?;
    }
    // 조기 퇴실이면 점유기간을 줄여 남은 날짜를 다시 팔 수 있게 한다
    sqlx::query("UPDATE pms.stay SET checkout_at = now(), period = daterange(lower(period), greatest(lower(period) + 1, least(upper(period), $2))) WHERE stay_id = $1").bind(q.id).bind(day).execute(&mut *tx).await?;
    sqlx::query("UPDATE pms.reservation SET status = 'CHECKED_OUT' WHERE reservation_id = $1").bind(rid).execute(&mut *tx).await?;
    sqlx::query("UPDATE pms.room SET status = 'VD' WHERE room_id = $1").bind(room_id).execute(&mut *tx).await?;
    audit(&mut tx, &user.login, &user.ip, "CHECKOUT", &format!("pms.stay/{}", q.id), Some(cust), json!({ "room": room_no, "total": room_part + extra })).await?;
    tx.commit().await?;
    let early = if depart > day { " 예정보다 일찍 퇴실해 남은 숙박은 해제했습니다." } else { "" };
    let detail = if plan == "CMP" { format!("객실료 {}은 콤프, 추가 이용 {}은 카드로", won(room_part), won(extra)) } else { format!("{}을 카드로", won(room_part + extra)) };
    Ok(Json(json!({ "message": format!("{room_no}호 체크아웃. {detail} 정산했습니다.{early}") })))
}

pub async fn clean(State(app): State<App>, user: User, Json(q): Json<IdReq>) -> ApiResult {
    user.need(&["HOTEL"])?;
    let mut tx = app.db.begin().await?;
    let no: Option<String> = sqlx::query_scalar("UPDATE pms.room SET status = 'VC' WHERE room_id = $1 AND status = 'VD' RETURNING room_no").bind(q.id as i32).fetch_optional(&mut *tx).await?;
    let Some(no) = no else { return reject("청소 대기 상태의 객실만 처리할 수 있습니다") };
    audit(&mut tx, &user.login, &user.ip, "ROOM_CLEAN", &format!("pms.room/{}", q.id), None, json!({})).await?;
    tx.commit().await?;
    Ok(Json(json!({ "message": format!("{no}호 청소를 마쳤습니다. 배정할 수 있습니다") })))
}

// ───────────── 단가관리 ─────────────
#[derive(Deserialize)]
pub struct PriceReq {
    item_id: i32,
    supplier_id: i32,
    new_price: i64,
    apply_from: NaiveDate,
    reason: String,
}
pub async fn price_request(State(app): State<App>, user: User, Json(q): Json<PriceReq>) -> ApiResult {
    user.need(&["PRCSTAFF"])?;
    if q.new_price <= 0 || q.new_price > MAX_AMOUNT || q.reason.trim().chars().count() < 5 {
        return bad("단가는 1원 이상, 변경 사유는 5자 이상 입력하세요");
    }
    let mut tx = app.db.begin().await?;
    let day = biz_date(&mut tx).await?;
    if q.apply_from <= day {
        return bad(format!("적용시작일은 영업일({day}) 다음 날부터 지정할 수 있습니다"));
    }
    let old: Option<i64> = sqlx::query_scalar("SELECT unit_price FROM prc.unit_price WHERE item_id = $1 AND supplier_id = $2 AND valid_period @> $3").bind(q.item_id).bind(q.supplier_id).bind(q.apply_from).fetch_optional(&mut *tx).await?;
    let Some(old) = old else { return reject("이 공급사와 맺은 단가계약이 없는 품목입니다") };
    let id: i32 = sqlx::query_scalar("INSERT INTO prc.price_request (item_id, supplier_id, old_price, new_price, apply_from, reason, requested_by) VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING request_id")
        .bind(q.item_id).bind(q.supplier_id).bind(old).bind(q.new_price).bind(q.apply_from).bind(q.reason.trim()).bind(&user.login).fetch_one(&mut *tx).await?;
    audit(&mut tx, &user.login, &user.ip, "PRICE_REQUEST", &format!("prc.price_request/{id}"), None, json!({ "old": old, "new": q.new_price })).await?;
    tx.commit().await?;
    let who = if pricing::needs_exec_approval(old, q.new_price) { "인상률이 10%를 넘어 경영진" } else { "구매 팀장" };
    Ok(Json(json!({ "message": format!("요청번호 {id}번으로 접수했습니다. {who} 승인이 필요합니다") })))
}

#[derive(Deserialize)]
pub struct DecideReq {
    id: i32,
    approve: bool,
}
pub async fn price_decide(State(app): State<App>, user: User, Json(q): Json<DecideReq>) -> ApiResult {
    user.need(&["PRCMGR", "EXEC"])?;
    let mut tx = app.db.begin().await?;
    let day = biz_date(&mut tx).await?;
    let r: Option<(i32, i32, i64, i64, NaiveDate, String)> = sqlx::query_as("SELECT item_id, supplier_id, old_price, new_price, apply_from, requested_by FROM prc.price_request WHERE request_id = $1 AND status = 'REQUESTED' FOR UPDATE").bind(q.id).fetch_optional(&mut *tx).await?;
    let Some((item, sup, old, new, from, by)) = r else { return reject("이미 처리했거나 없는 요청입니다") };
    if by == user.login {
        return reject("본인이 올린 요청은 승인할 수 없습니다");
    }
    if q.approve {
        if pricing::needs_exec_approval(old, new) && user.role != "EXEC" {
            return reject("인상률이 10%를 넘는 요청은 경영진만 승인할 수 있습니다");
        }
        if from <= day {
            return reject("적용시작일이 지났습니다. 새 날짜로 다시 요청하세요");
        }
        let cur: Option<(i32, i64, bool, Option<NaiveDate>)> = sqlx::query_as("SELECT price_id, unit_price, lower(valid_period) = $3, upper(valid_period) FROM prc.unit_price WHERE item_id = $1 AND supplier_id = $2 AND valid_period @> $3 FOR UPDATE").bind(item).bind(sup).bind(from).fetch_optional(&mut *tx).await?;
        let Some((pid, price, starts_same, upper)) = cur else { return reject("적용할 단가계약을 찾을 수 없습니다") };
        if price != old {
            return reject("요청 이후 단가가 바뀌었습니다. 반려하고 다시 요청하세요");
        }
        if starts_same {
            sqlx::query("UPDATE prc.unit_price SET unit_price = $2 WHERE price_id = $1").bind(pid).bind(new).execute(&mut *tx).await?;
        } else {
            sqlx::query("UPDATE prc.unit_price SET valid_period = daterange(lower(valid_period), $2) WHERE price_id = $1").bind(pid).bind(from).execute(&mut *tx).await?;
            sqlx::query("INSERT INTO prc.unit_price (item_id, supplier_id, unit_price, valid_period) VALUES ($1, $2, $3, daterange($4, $5))").bind(item).bind(sup).bind(new).bind(from).bind(upper).execute(&mut *tx).await?;
        }
    }
    let st = if q.approve { "APPROVED" } else { "REJECTED" };
    sqlx::query("UPDATE prc.price_request SET status = $2, decided_by = $3, decided_at = now() WHERE request_id = $1").bind(q.id).bind(st).bind(&user.login).execute(&mut *tx).await?;
    audit(&mut tx, &user.login, &user.ip, "PRICE_DECIDE", &format!("prc.price_request/{}", q.id), None, json!({ "status": st, "old": old, "new": new })).await?;
    tx.commit().await?;
    Ok(Json(json!({ "message": if q.approve { format!("승인했습니다. {from}부터 {}이 적용됩니다", won(new)) } else { "반려했습니다".to_string() } })))
}

pub async fn run_etl(State(app): State<App>, user: User) -> ApiResult {
    user.need(&["ADMIN"])?;
    let rows = crate::db::etl(&app.db, &user.login).await?;
    let mut c = app.db.acquire().await?;
    audit(&mut c, &user.login, &user.ip, "ETL", "dw", None, json!({ "rows": rows })).await?;
    let v: Value = json!({ "message": format!("DW를 다시 적재하고 정합성을 검증했습니다. {rows}행") });
    Ok(Json(v))
}

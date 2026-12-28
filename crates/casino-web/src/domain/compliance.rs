//! 준법감시: CTR 전송, 의심거래 결정, 감독기관 월별 보고. 보고서는 연동 대기열을 거쳐 나간다

use std::collections::BTreeSet;

use deadpool_postgres::Transaction;
use serde_json::{Value, json};

use super::integration::enqueue;
use super::{Input, next_id};
use crate::db::{all, exec, opt};
use crate::error::{AppError, AppResult, rule};
use crate::row_struct;

row_struct! {
    struct Ctr {
        ctr_id: i64,
        report_no: String,
        company_code: String,
        business_date: chrono::NaiveDate,
        flow: String,
        amount: i64,
        txn_count: i64,
        report_status: String,
        tries: i64,
        customer_id: i64,
        occupation: Option<String>,
    }
}

/// 고액현금거래보고를 보낸다. 직업이 비어 있는 고객은 `job` 을 받아 고객 정보에 채우고, 반려된 보고는 새 차수로 보낸다
pub async fn send_ctr(tx: &Transaction<'_>, ids: &[i64], job: Option<String>) -> AppResult<usize> {
    if ids.is_empty() {
        return rule("보낼 보고를 골라 주세요.");
    }
    let list: Vec<Ctr> = all(
        tx,
        "SELECT r.ctr_id, r.report_no, r.company_code::text AS company_code, r.business_date, CASE r.flow_type WHEN '01' THEN '영수' ELSE '지급' END AS flow, r.amount::bigint AS amount, r.txn_count::bigint AS txn_count, r.report_status, \
                (SELECT count(*) FROM integration.message m WHERE m.interface_code = 'FIU-CTR' AND m.source_id = r.ctr_id) AS tries, \
                r.customer_id, (SELECT c.occupation FROM customer.customer c WHERE c.customer_id = r.customer_id) AS occupation \
           FROM compliance.ctr_report r WHERE r.ctr_id = ANY($1) AND r.report_status IN ('01','04') ORDER BY r.ctr_id FOR UPDATE",
        &[&ids],
    )
    .await?;
    if list.is_empty() {
        return rule("이미 보냈거나 접수된 보고입니다.");
    }
    if let Some(job) = &job {
        let blank: BTreeSet<i64> = list.iter().filter(|r| r.occupation.is_none()).map(|r| r.customer_id).collect();
        if blank.len() > 1 {
            return rule("직업은 고객마다 다릅니다. 직업이 비어 있는 고객은 한 명씩 골라 보내 주세요.");
        }
        for id in blank {
            exec(tx, "UPDATE customer.customer SET occupation = $2, updated_at = now() WHERE customer_id = $1", &[&id, job]).await?;
        }
    }
    for r in &list {
        let job = r.occupation.as_deref().or(job.as_deref());
        if r.report_status == "04" && job.is_none() {
            return rule("반려된 보고는 빠진 항목(고객 직업)을 채워 다시 보내 주세요.");
        }
        let key = if r.tries == 0 { r.report_no.clone() } else { format!("{}-R{}", r.report_no, r.tries) };
        let body = json!({
            "보고번호": r.report_no, "차수": r.tries + 1, "보고기관": r.company_code, "거래일": r.business_date.to_string(),
            "구분": r.flow, "금액": r.amount, "건수": r.txn_count, "고객직업": job.unwrap_or(""),
        });
        enqueue(tx, "FIU-CTR", None, &key, &body, "CTR", r.ctr_id).await?;
        exec(
            tx,
            "UPDATE compliance.ctr_report SET report_status = '02', submitted_at = common.fn_business_now() WHERE ctr_id = $1",
            &[&r.ctr_id],
        )
        .await?;
    }
    Ok(list.len())
}

/// 탐지된 거래를 보고할지 정한다. 보고하기로 정하면 3영업일 안에 내야 하므로 바로 대기열에 넣는다
pub async fn decide_alert(tx: &Transaction<'_>, input: &Input<'_>, alert_id: i64, user_id: &str) -> AppResult<bool> {
    let report = match input.get("decision") {
        "report" => true,
        "skip" => false,
        _ => return rule("보고할지 고르고 저장해 주세요."),
    };
    let note = input.text("note", "판단 근거", 500)?;
    row_struct! {
        struct Alert {
            customer_id: i64,
            company_code: String,
            detail: String,
        }
    }
    let status = if report { "02" } else { "03" };
    let found: Option<Alert> = opt(
        tx,
        "UPDATE compliance.aml_alert a SET alert_status = $2, decided_by = $3, decided_at = common.fn_business_now(), decision_note = $4 FROM resort.property p \
          WHERE a.alert_id = $1 AND a.alert_status = '01' AND p.property_code = a.property_code RETURNING a.customer_id, p.company_code::text AS company_code, a.detail",
        &[&alert_id, &status, &user_id, &note],
    )
    .await?;
    let Some(a) = found else { return rule("이미 결정한 탐지입니다.") };
    if !report {
        return Ok(false);
    }
    let id = next_id(tx, "compliance.str_report", "str_id").await?;
    row_struct! {
        struct Made {
            report_no: String,
            decided: String,
        }
    }
    let made: Made = crate::db::one(
        tx,
        "INSERT INTO compliance.str_report (str_id, report_no, alert_id, company_code, customer_id, decided_date, due_date, summary, report_status, submitted_at) OVERRIDING SYSTEM VALUE \
         VALUES ($1, 'STR' || $3::text || to_char(common.fn_business_date(), 'YYMMDD') || '-' || lpad($1::bigint::text, 5, '0'), $2, $3, $4, common.fn_business_date(), common.fn_add_business_days(common.fn_business_date(), common.fn_param('STR_REPORT_DAYS')::int), $5, '02', common.fn_business_now()) \
         RETURNING report_no, decided_date::text AS decided",
        &[&id, &alert_id, &a.company_code, &a.customer_id, &format!("{} / {note}", a.detail)],
    )
    .await?;
    let body =
        json!({ "보고번호": made.report_no, "보고기관": a.company_code, "결정일": made.decided, "의심사유": a.detail, "판단근거": note });
    enqueue(tx, "FIU-STR", None, &made.report_no, &body, "STR", id).await?;
    Ok(true)
}

/// 감독기관 월별 보고. 사업장마다 받는 기관이 다르다(제주는 제주특별자치도)
pub async fn send_monthly(tx: &Transaction<'_>, ids: &[i64]) -> AppResult<usize> {
    row_struct! {
        struct Monthly {
            report_id: i64,
            property_code: String,
            interface: String,
            base_key: String,
            content: Value,
            tries: i64,
        }
    }
    if ids.is_empty() {
        return rule("보낼 보고를 골라 주세요.");
    }
    let list: Vec<Monthly> = all(
        tx,
        "SELECT r.report_id, r.property_code::text AS property_code, CASE p.supervisor_code WHEN '02' THEN 'REG-JEJU' ELSE 'REG-MONTHLY' END AS interface, 'REG-' || r.property_code || '-' || r.report_type || '-' || to_char(r.report_month, 'YYYYMM') AS base_key, r.content, \
                (SELECT count(*) FROM integration.message m WHERE m.source_type = 'REPORT' AND m.source_id = r.report_id) AS tries \
           FROM compliance.regulatory_report r JOIN resort.property p USING (property_code) WHERE r.report_id = ANY($1) AND r.report_status IN ('01','04') ORDER BY r.report_id FOR UPDATE OF r",
        &[&ids],
    )
    .await?;
    if list.is_empty() {
        return rule("이미 보냈거나 접수된 보고입니다.");
    }
    for r in &list {
        let key = if r.tries == 0 { r.base_key.clone() } else { format!("{}-R{}", r.base_key, r.tries) };
        enqueue(tx, &r.interface, Some(&r.property_code), &key, &r.content, "REPORT", r.report_id).await?;
        exec(
            tx,
            "UPDATE compliance.regulatory_report SET report_status = '02', submitted_at = common.fn_business_now() WHERE report_id = $1",
            &[&r.report_id],
        )
        .await?;
    }
    Ok(list.len())
}

/// 고른 번호들. 화면의 체크상자 이름은 `id_123` 꼴이다
pub fn picked(params: &super::Params) -> Result<Vec<i64>, AppError> {
    params.keys().filter_map(|k| k.strip_prefix("id_")).map(|v| v.parse().map_err(|_| AppError::NotFound)).collect()
}

//! 서베일런스: 감시 알림, 사건과 조치, 영상 보존, 열람 신청, 카메라

use chrono::{DateTime, NaiveDate, Utc};
use deadpool_postgres::Transaction;

use super::codes::Codes;
use super::{Input, next_id, param};
use crate::auth::clip_hash;
use crate::db::{exec, opt, value};
use crate::error::{AppError, AppResult, rule};
use crate::row_struct;

row_struct! {
    pub struct Alert {
        pub alert_id: i64,
        pub property_code: String,
        pub business_date: NaiveDate,
        pub alert_at: DateTime<Utc>,
        pub alert_type: String,
        pub type_name: String,
        pub severity: String,
        pub severity_name: String,
        pub title: String,
        pub table_id: Option<i32>,
        pub table_no: Option<String>,
        pub machine_id: Option<i32>,
        pub machine_no: Option<String>,
        pub camera_id: Option<i32>,
        pub camera_no: Option<String>,
        pub camera_place: Option<String>,
        pub customer_id: Option<i64>,
        pub customer_no: Option<String>,
        pub alert_status: String,
        pub status_name: String,
        pub handled_by: Option<String>,
        pub handled_at: Option<DateTime<Utc>>,
        pub handle_note: Option<String>,
        pub incident_id: Option<i64>,
    }
}

impl Alert {
    pub fn open(&self) -> bool {
        matches!(self.alert_status.as_str(), "01" | "02")
    }
    pub fn tone(&self) -> &'static str {
        match self.severity.as_str() {
            "03" => "bad",
            "02" => "warn",
            _ => "off",
        }
    }
}

pub const ALERT: &str = "SELECT a.alert_id, a.property_code::text AS property_code, a.business_date, a.alert_at, a.alert_type, common.fn_code_name('ALERT_TYPE', a.alert_type) AS type_name, a.severity, common.fn_code_name('SEVERITY', a.severity) AS severity_name, a.title, \
    a.table_id, t.table_no, a.machine_id, m.machine_no, a.camera_id, c.camera_no, c.location_name AS camera_place, a.customer_id, k.customer_no, a.alert_status, common.fn_code_name('ALERT_STATUS', a.alert_status) AS status_name, u.user_name AS handled_by, a.handled_at, a.handle_note, i.incident_id \
  FROM surveillance.alert a LEFT JOIN casino.gaming_table t USING (table_id) LEFT JOIN casino.gaming_machine m USING (machine_id) LEFT JOIN surveillance.camera c USING (camera_id) LEFT JOIN customer.customer k USING (customer_id) \
  LEFT JOIN common.app_user u ON u.user_id = a.handled_by LEFT JOIN surveillance.incident i ON i.alert_id = a.alert_id";

/// 알림을 닫거나 사건으로 넘긴다. 넘기면 앞뒤 30분 영상을 바로 보존한다
pub async fn handle_alert(tx: &Transaction<'_>, codes: &Codes, input: &Input<'_>, alert_id: i64, user_id: &str) -> AppResult<Option<i64>> {
    let note = input.text("note", "확인한 내용", 300)?;
    let open = match input.get("decision") {
        "clear" => false,
        "incident" => true,
        _ => return rule("이상 없음인지 사건으로 넘길지 골라 주세요."),
    };
    exec(tx, "SELECT 1 FROM surveillance.alert WHERE alert_id = $1 FOR UPDATE", &[&alert_id]).await?;
    let a: Alert = opt(tx, &format!("{ALERT} WHERE a.alert_id = $1"), &[&alert_id]).await?.ok_or(AppError::NotFound)?;
    if !a.open() {
        return rule("다른 사람이 먼저 처리한 알림입니다.");
    }
    let status = if open { "03" } else { "04" };
    exec(
        tx,
        "UPDATE surveillance.alert SET alert_status = $2, handled_by = $3, handled_at = GREATEST(common.fn_business_now(), alert_at), handle_note = $4 WHERE alert_id = $1",
        &[&alert_id, &status, &user_id, &note],
    )
    .await?;
    if !open {
        return Ok(None);
    }
    let kind = input.code(codes, "INCIDENT_TYPE", "incident_type", "사건 종류")?;
    let new = NewIncident {
        property: &a.property_code,
        kind: &kind,
        severity: &a.severity,
        occurred_at: a.alert_at,
        summary: &format!("{}. {note}", a.title),
        loss: input.count("loss", "손실 금액")?,
        alert_id: Some(alert_id),
        table_id: a.table_id,
        machine_id: a.machine_id,
        customer_id: a.customer_id,
    };
    let id = open_incident(tx, &new, user_id).await?;
    if let Some(camera) = a.camera_id {
        let half = chrono::TimeDelta::minutes(30);
        hold(tx, id, camera, Some(a.business_date), a.alert_at - half, a.alert_at + half, user_id).await?;
    }
    Ok(Some(id))
}

pub struct NewIncident<'a> {
    pub property: &'a str,
    pub kind: &'a str,
    pub severity: &'a str,
    pub occurred_at: DateTime<Utc>,
    pub summary: &'a str,
    pub loss: i64,
    pub alert_id: Option<i64>,
    pub table_id: Option<i32>,
    pub machine_id: Option<i32>,
    pub customer_id: Option<i64>,
}

pub async fn open_incident(tx: &Transaction<'_>, n: &NewIncident<'_>, user_id: &str) -> AppResult<i64> {
    super::queue_up(tx, &format!("incident:{}", n.property)).await?;
    let id = next_id(tx, "surveillance.incident", "incident_id").await?;
    exec(
        tx,
        "INSERT INTO surveillance.incident (incident_id, incident_no, property_code, business_date, occurred_at, incident_type, severity, alert_id, table_id, machine_id, customer_id, loss_amount, summary, incident_status, assigned_to) OVERRIDING SYSTEM VALUE \
         SELECT $1, 'IC' || $2::text || to_char(common.fn_business_date(), 'YYMMDD') || '-' || lpad((count(*) + 1)::text, 2, '0'), $2, common.fn_business_date(), $3, $4, $5, $6, $7, $8, $9, $10::bigint, $11, '02', $12 \
           FROM surveillance.incident WHERE property_code = $2 AND business_date = common.fn_business_date()",
        &[&id, &n.property, &n.occurred_at, &n.kind, &n.severity, &n.alert_id, &n.table_id, &n.machine_id, &n.customer_id, &n.loss, &n.summary, &user_id],
    )
    .await?;
    act(tx, id, "01", "사건을 접수함", user_id).await?;
    Ok(id)
}

async fn act(tx: &Transaction<'_>, incident_id: i64, kind: &str, note: &str, user_id: &str) -> AppResult<()> {
    exec(
        tx,
        "INSERT INTO surveillance.incident_action (incident_id, action_at, action_type, note, acted_by) VALUES ($1, GREATEST(common.fn_business_now(), (SELECT occurred_at FROM surveillance.incident WHERE incident_id = $1)), $2, $3, $4)",
        &[&incident_id, &kind, &note, &user_id],
    )
    .await?;
    Ok(())
}

/// 영상 구간을 보존한다. 녹화물이 이미 파기되었으면 할 수 없다.
/// `day` 는 녹화물이 묶인 영업일이다. 마감 뒤에 하는 계수처럼 시각만으로 알 수 없을 때 적는다
pub async fn hold(
    tx: &Transaction<'_>,
    incident_id: i64,
    camera_id: i32,
    day: Option<NaiveDate>,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
    user_id: &str,
) -> AppResult<()> {
    if to <= from || (to - from).num_hours() > 12 {
        return rule("보존할 구간은 시작보다 뒤이고 12시간을 넘지 않아야 합니다.");
    }
    row_struct! {
        struct Clip {
            incident_no: String,
            camera_no: String,
            /// 녹화물은 영업일(06시~06시) 단위로 묶인다
            day: NaiveDate,
            today: NaiveDate,
            retention: i32,
        }
    }
    let clip: Clip = opt(
        tx,
        "SELECT i.incident_no, c.camera_no, COALESCE($4::date, ($3::timestamptz - interval '6 hours')::date) AS day, common.fn_business_date() AS today, c.retention_days::int AS retention FROM surveillance.incident i JOIN surveillance.camera c ON c.camera_id = $2 AND c.property_code = i.property_code WHERE i.incident_id = $1 AND i.incident_status <> '03'",
        &[&incident_id, &camera_id, &from, &day],
    )
    .await?
    .ok_or_else(|| AppError::Rule("종결한 사건이거나 다른 사업장의 카메라입니다.".into()))?;
    if clip.day > clip.today {
        return rule("아직 녹화되지 않은 시각입니다.");
    }
    // 오늘 녹화분은 마감 때 목록에 오르므로, 보존 표시를 먼저 만들어 둔다
    if clip.day == clip.today {
        exec(
            tx,
            "INSERT INTO surveillance.recording (camera_id, business_date, control_no, size_gb, expires_on, recording_status) SELECT camera_id, $2, camera_no || '-' || to_char($2::date, 'MMDD') || '0600-' || to_char($2::date, 'YYYY'), 45, $2::date + retention_days::int, '02' FROM surveillance.camera WHERE camera_id = $1 \
             ON CONFLICT (camera_id, business_date) DO UPDATE SET recording_status = '02'",
            &[&camera_id, &clip.day],
        )
        .await?;
    } else if exec(
        tx,
        "UPDATE surveillance.recording SET recording_status = '02' WHERE camera_id = $1 AND business_date = $2",
        &[&camera_id, &clip.day],
    )
    .await?
        == 0
    {
        return rule(format!("보관기간({}일)이 지나 파기한 영상입니다. 파기대장에서 날짜를 확인해 주세요.", clip.retention));
    }
    let days = param(tx, "EVIDENCE_HOLD_DAYS").await? as i32;
    let hash = clip_hash(&format!("{}|{}|{from}|{to}", clip.incident_no, clip.camera_no));
    exec(
        tx,
        "INSERT INTO surveillance.evidence (incident_id, camera_id, business_date, clip_from, clip_to, file_name, file_hash, hold_until, stored_by, stored_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, common.fn_business_date() + $8::int, $9, GREATEST(common.fn_business_now(), $5))",
        &[&incident_id, &camera_id, &clip.day, &from, &to, &format!("{}_{}.mp4", clip.incident_no, clip.camera_no), &hash, &days, &user_id],
    )
    .await?;
    act(tx, incident_id, "04", &format!("{} 카메라 영상 구간을 보존함", clip.camera_no), user_id).await
}

/// 조치를 적는다. 신고(05)와 종결(06)은 사건 상태도 바꾼다
pub async fn add_action(tx: &Transaction<'_>, codes: &Codes, input: &Input<'_>, incident_id: i64, user_id: &str) -> AppResult<()> {
    let kind = input.code(codes, "INCIDENT_ACTION", "action_type", "조치 종류")?;
    let note = input.text("note", "조치 내용", 500)?;
    if matches!(kind.as_str(), "01" | "04") {
        return rule("접수와 영상 보존은 해당 화면에서 자동으로 기록합니다.");
    }
    let open: Option<String> = crate::db::value_opt(
        tx,
        "SELECT incident_status::text FROM surveillance.incident WHERE incident_id = $1 FOR UPDATE",
        &[&incident_id],
    )
    .await?;
    match open.as_deref() {
        None => return Err(AppError::NotFound),
        Some("03") => return rule("이미 종결한 사건입니다."),
        _ => {}
    }
    if kind == "05" {
        exec(tx, "UPDATE surveillance.incident SET police_reported_yn = 'Y' WHERE incident_id = $1", &[&incident_id]).await?;
    }
    if kind == "06" {
        let loss = input.count("loss", "손실 금액")?;
        let recovered = input.count("recovered", "회수 금액")?;
        if recovered > loss {
            return rule("회수 금액이 손실 금액보다 클 수 없습니다.");
        }
        let kept: i64 = value(tx, "SELECT count(*) FROM surveillance.evidence WHERE incident_id = $1", &[&incident_id]).await?;
        if kept == 0 {
            return rule("근거가 될 영상을 하나 이상 보존한 뒤 종결해 주세요.");
        }
        exec(
            tx,
            "UPDATE surveillance.incident SET incident_status = '03', closed_at = GREATEST(common.fn_business_now(), occurred_at), conclusion = $2, loss_amount = $3::bigint, recovered_amount = $4::bigint WHERE incident_id = $1",
            &[&incident_id, &note, &loss, &recovered],
        )
        .await?;
        // 마감 차이에서 시작한 사건이면 차이도 함께 닫는다
        exec(
            tx,
            "UPDATE casino.variance v SET variance_status = '04' FROM surveillance.incident i JOIN surveillance.alert a USING (alert_id) WHERE i.incident_id = $1 AND a.alert_type = '03' AND v.variance_id = a.source_id AND v.variance_status = '03'",
            &[&incident_id],
        )
        .await?;
    } else {
        exec(tx, "UPDATE surveillance.incident SET incident_status = '02' WHERE incident_id = $1", &[&incident_id]).await?;
    }
    act(tx, incident_id, &kind, &note, user_id).await
}

/// 카메라 장애를 적거나 복구한다
pub async fn set_camera(tx: &Transaction<'_>, codes: &Codes, input: &Input<'_>, camera_id: i32, user_id: &str) -> AppResult<()> {
    if input.get("action") == "down" {
        let cause = input.code(codes, "OUTAGE_CAUSE", "cause", "원인")?;
        let status = if cause == "04" { "03" } else { "02" };
        if exec(
            tx,
            "UPDATE surveillance.camera SET camera_status = $2 WHERE camera_id = $1 AND camera_status = '01'",
            &[&camera_id, &status],
        )
        .await?
            == 0
        {
            return rule("이미 꺼져 있는 카메라입니다.");
        }
        exec(
            tx,
            "INSERT INTO surveillance.camera_outage (camera_id, business_date, started_at, cause_code, handled_by, remark) VALUES ($1, common.fn_business_date(), common.fn_business_now(), $2, $3, $4)",
            &[&camera_id, &cause, &user_id, &input.opt("remark").unwrap_or_else(|| "확인 중".into())],
        )
        .await?;
    } else {
        if exec(tx, "UPDATE surveillance.camera SET camera_status = '01' WHERE camera_id = $1 AND camera_status <> '01'", &[&camera_id])
            .await?
            == 0
        {
            return rule("이미 정상인 카메라입니다.");
        }
        exec(
            tx,
            "UPDATE surveillance.camera_outage SET ended_at = GREATEST(common.fn_business_now(), started_at), handled_by = $2, remark = COALESCE($3, remark) WHERE camera_id = $1 AND ended_at IS NULL",
            &[&camera_id, &user_id, &input.opt("remark")],
        )
        .await?;
    }
    Ok(())
}

/// 카메라가 비출 테이블을 정한다. 사각지대를 없앨 때 쓴다
pub async fn aim(tx: &Transaction<'_>, camera_id: i32, table_id: i32) -> AppResult<()> {
    let same: bool = value(
        tx,
        "SELECT EXISTS (SELECT 1 FROM surveillance.camera c JOIN casino.gaming_table t USING (property_code) WHERE c.camera_id = $1 AND t.table_id = $2)",
        &[&camera_id, &table_id],
    )
    .await?;
    if !same {
        return Err(AppError::NotFound);
    }
    exec(
        tx,
        "INSERT INTO surveillance.camera_target (camera_id, table_id, primary_yn) SELECT $1, $2, CASE WHEN EXISTS (SELECT 1 FROM surveillance.camera_target x WHERE x.table_id = $2 AND x.primary_yn = 'Y') THEN 'N' ELSE 'Y' END \
          WHERE NOT EXISTS (SELECT 1 FROM surveillance.camera_target x WHERE x.camera_id = $1 AND x.table_id = $2)",
        &[&camera_id, &table_id],
    )
    .await?;
    Ok(())
}

/// 영상 열람·반출 신청을 받는다. 수사기관은 문서번호가 있어야 한다
pub async fn receive_request(tx: &Transaction<'_>, codes: &Codes, input: &Input<'_>, property: &str) -> AppResult<i64> {
    let kind = input.code(codes, "REQUESTER_TYPE", "requester_type", "신청자 구분")?;
    let name = input.text("requester_name", "신청자", 100)?;
    let purpose = input.text("purpose", "목적", 500)?;
    let doc = input.opt("document_no");
    let camera = input.id32("camera_id")?;
    let from = input.time("from", "시작 시각")?;
    let to = input.time("to", "끝 시각")?;
    if matches!(kind.as_str(), "02" | "03") && doc.is_none() {
        return rule("수사기관과 감독기관의 신청은 공문 번호가 있어야 받을 수 있습니다.");
    }
    if to <= from || (to - from).num_hours() > 24 {
        return rule("구간은 시작보다 뒤이고 24시간을 넘지 않아야 합니다.");
    }
    let id = next_id(tx, "surveillance.footage_request", "request_id").await?;
    let n = exec(
        tx,
        "INSERT INTO surveillance.footage_request (request_id, request_no, property_code, requester_type, requester_name, purpose, document_no, received_date, due_date, camera_id, footage_from, footage_to, masking_yn) OVERRIDING SYSTEM VALUE \
         SELECT $1, 'FR' || to_char(common.fn_business_date(), 'YYMMDD') || '-' || lpad($1::bigint::text, 4, '0'), $2, $3::text, $4, $5, $6, common.fn_business_date(), common.fn_business_date() + common.fn_param('FOOTAGE_REQUEST_DAYS')::int, c.camera_id, $8, $9, CASE $3::text WHEN '01' THEN 'Y' ELSE 'N' END \
           FROM surveillance.camera c WHERE c.camera_id = $7 AND c.property_code = $2",
        &[&id, &property, &kind, &name, &purpose, &doc, &camera, &from, &to],
    )
    .await?;
    if n == 0 { rule("카메라를 골라 주세요.") } else { Ok(id) }
}

/// 신청을 처리한다. 제공하려면 녹화물이 남아 있어야 한다
pub async fn decide_request(tx: &Transaction<'_>, codes: &Codes, input: &Input<'_>, request_id: i64, user_id: &str) -> AppResult<bool> {
    let give = match input.get("decision") {
        "provide" => true,
        "refuse" => false,
        _ => return rule("제공할지 거절할지 골라 주세요."),
    };
    let reason = input.text("reason", "처리 내용", 300)?;
    let how = if give { Some(input.code(codes, "PROVIDED_TYPE", "provided_type", "제공 방법")?) } else { None };
    row_struct! {
        struct Request {
            request_status: String,
            kept: bool,
        }
    }
    let r: Request = opt(
        tx,
        "SELECT r.request_status, EXISTS (SELECT 1 FROM surveillance.recording x WHERE x.camera_id = r.camera_id AND x.business_date = (r.footage_from - interval '6 hours')::date) OR (r.footage_from - interval '6 hours')::date = common.fn_business_date() AS kept FROM surveillance.footage_request r WHERE r.request_id = $1 FOR UPDATE",
        &[&request_id],
    )
    .await?
    .ok_or(AppError::NotFound)?;
    if r.request_status != "01" {
        return rule("이미 처리한 신청입니다.");
    }
    if give && !r.kept {
        return rule("보관기간이 지나 파기한 영상입니다. 거절로 처리하고 파기한 날짜를 알려 주세요.");
    }
    let status = if give { "02" } else { "03" };
    exec(
        tx,
        "UPDATE surveillance.footage_request SET request_status = $2, provided_type = $3, decided_by = $4, decided_at = common.fn_business_now(), decision_reason = $5 WHERE request_id = $1",
        &[&request_id, &status, &how, &user_id, &reason],
    )
    .await?;
    Ok(give)
}

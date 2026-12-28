//! 준법감시: 기한, CTR, 의심거래, 감독기관 보고, 검사

use askama::Template;
use axum::extract::{Path, Query, State};
use axum::{Form, Router, routing};
use chrono::NaiveDate;

use super::done;
use crate::AppState;
use crate::auth::{ClientIp, Duty, Look, log_access};
use crate::db::{all, begin, opt};
use crate::domain::{Input, Params, compliance};
use crate::error::{AppError, AppResult};
use crate::grid::{Grid, grid};
use crate::row_struct;
use crate::view::{Desk, Ui, filters, render};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/staff/compliance", routing::get(home))
        .route("/staff/compliance/ctr", routing::get(ctr).post(send_ctr))
        .route("/staff/compliance/alerts/{id}", routing::get(alert).post(decide))
        .route("/staff/compliance/reports", routing::post(send_reports))
}

row_struct! {
    struct Report {
        report_id: i64,
        property_name: String,
        month: String,
        kind: String,
        due: NaiveDate,
        status: String,
        status_name: String,
        content: serde_json::Value,
        receipt: Option<String>,
    }
}

impl Report {
    fn waiting(&self) -> bool {
        matches!(self.status.as_str(), "01" | "04")
    }
    fn tone(&self) -> &'static str {
        match self.status.as_str() {
            "03" => "good",
            "04" => "bad",
            _ => "warn",
        }
    }
    fn lines(&self) -> Vec<(String, String)> {
        let text = |v: &serde_json::Value| match v {
            serde_json::Value::Number(n) => n.as_i64().map_or_else(|| n.to_string(), crate::view::comma),
            serde_json::Value::Object(m) => m.iter().map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>().join(", "),
            v => v.as_str().unwrap_or_default().to_string(),
        };
        self.content.as_object().map(|m| m.iter().map(|(k, v)| (k.clone(), text(v))).collect()).unwrap_or_default()
    }
}

#[derive(Template)]
#[template(path = "staff/compliance.html")]
struct HomePage {
    ui: Ui,
    deadlines: Grid,
    alerts: Grid,
    str_list: Grid,
    reports: Vec<Report>,
    /// 아직 보내지 않은 월별 보고가 있는지
    unsent: bool,
    inspections: Grid,
    kyc: Grid,
    waiting: i64,
    rejected: i64,
}

async fn home(State(state): State<AppState>, desk: Desk) -> AppResult {
    desk.staff.require(Duty::Compliance)?;
    let c = state.pool.get().await?;
    let deadlines = grid(
        &c,
        "SELECT d.item AS \"할 일\", COALESCE(p.short_name, '법인') AS \"사업장\", count(*) AS \"건수|num\", min(d.due_date) AS \"가장 빠른 기한\", CASE WHEN min(d.due_date) < common.fn_business_date() THEN 'bad ' || (common.fn_business_date() - min(d.due_date)) || '일 지남' WHEN min(d.due_date) = common.fn_business_date() THEN 'warn 오늘까지' WHEN min(d.due_date) <= common.fn_business_date() + 7 THEN 'warn ' || (min(d.due_date) - common.fn_business_date()) || '일 남음' ELSE 'good ' || (min(d.due_date) - common.fn_business_date()) || '일 남음' END AS \"남은 기간|tag\" \
           FROM compliance.v_deadline d LEFT JOIN resort.property p USING (property_code) GROUP BY d.item, p.property_code, p.short_name ORDER BY min(d.due_date)",
        &[],
    )
    .await?
    .titled("기한이 있는 일")
    .or("90일 안에 기한이 돌아오는 일이 없습니다.");
    let alerts = grid(
        &c,
        "SELECT '/staff/compliance/alerts/' || a.alert_id || ' ' || common.fn_code_name('AML_RULE', a.rule_code) AS \"탐지 규칙|link\", c.customer_no AS \"고객번호\", common.fn_code_name('RISK_GRADE', c.risk_grade) AS \"위험등급\", p.short_name AS \"사업장\", a.business_date AS \"탐지일\", a.amount AS \"금액|won\", a.detail AS \"내용\" \
           FROM compliance.aml_alert a JOIN customer.customer c USING (customer_id) JOIN resort.property p ON p.property_code = a.property_code WHERE a.alert_status = '01' ORDER BY a.business_date, a.alert_id",
        &[],
    )
    .await?
    .titled("검토를 기다리는 의심거래")
    .or("검토할 거래가 없습니다.");
    let str_list = grid(
        &c,
        "SELECT s.report_no AS \"보고번호\", c.customer_no AS \"고객번호\", s.decided_date AS \"결정일\", s.due_date AS \"기한(3영업일)\", s.submitted_at AS \"전송\", CASE s.report_status WHEN '03' THEN 'good ' WHEN '04' THEN 'bad ' ELSE 'warn ' END || common.fn_code_name('REPORT_STATUS', s.report_status) AS \"상태|tag\", s.receipt_no AS \"접수번호\" FROM compliance.str_report s JOIN customer.customer c USING (customer_id) ORDER BY s.decided_date DESC, s.str_id DESC LIMIT 8",
        &[],
    )
    .await?
    .titled("의심거래보고(STR)");
    let reports: Vec<Report> = all(
        &c,
        "SELECT r.report_id, p.short_name AS property_name, to_char(r.report_month, 'YYYY-MM') AS month, common.fn_code_name('REG_REPORT_TYPE', r.report_type) AS kind, r.due_date AS due, r.report_status AS status, common.fn_code_name('REPORT_STATUS', r.report_status) AS status_name, r.content, r.receipt_no AS receipt \
           FROM compliance.regulatory_report r JOIN resort.property p USING (property_code) WHERE r.report_month = (SELECT max(report_month) FROM compliance.regulatory_report) ORDER BY p.sort_order, r.report_type",
        &[],
    )
    .await?;
    let inspections = grid(
        &c,
        "SELECT p.short_name AS \"사업장\", common.fn_code_name('INSPECTION_TARGET', x.target_type) AS \"대상\", x.inspected_date AS \"검사일\", x.valid_until AS \"유효일\", CASE x.inspection_result WHEN '01' THEN 'good ' WHEN '03' THEN 'warn ' ELSE 'bad ' END || common.fn_code_name('INSPECTION_RESULT', x.inspection_result) AS \"결과|tag\", x.remark AS \"내용\" \
           FROM (SELECT DISTINCT ON (property_code, target_type) * FROM compliance.inspection WHERE target_type <> '01' ORDER BY property_code, target_type, inspected_date DESC) x JOIN resort.property p USING (property_code) ORDER BY x.valid_until, p.sort_order",
        &[],
    )
    .await?
    .titled("시설 검사");
    let kyc = grid(
        &c,
        "SELECT '/staff/guests/' || c.customer_id || ' ' || c.customer_no AS \"고객번호|link\", common.fn_code_name('RISK_GRADE', c.risk_grade) AS \"위험등급\", c.next_kyc_date AS \"확인 예정일\", common.fn_business_date() - c.next_kyc_date AS \"지난 날|num\" FROM customer.customer c WHERE c.casino_yn = 'Y' AND c.customer_status = '01' AND c.next_kyc_date < common.fn_business_date() ORDER BY c.risk_grade DESC, c.next_kyc_date LIMIT 12",
        &[],
    )
    .await?
    .titled("고객확인 기한이 지난 고객")
    .or("기한이 지난 고객이 없습니다.");
    render(HomePage {
        waiting: crate::db::value(&c, "SELECT count(*) FROM compliance.ctr_report WHERE report_status = '01'", &[]).await?,
        rejected: crate::db::value(&c, "SELECT count(*) FROM compliance.ctr_report WHERE report_status = '04'", &[]).await?,
        ui: desk.ui.titled("준법감시"),
        deadlines,
        alerts,
        str_list,
        unsent: reports.iter().any(Report::waiting),
        reports,
        inspections,
        kyc,
    })
}

row_struct! {
    struct Ctr {
        ctr_id: i64,
        report_no: String,
        company: String,
        customer_id: i64,
        customer_no: String,
        blank_job: bool,
        day: NaiveDate,
        flow: String,
        amount: i64,
        count: i64,
        due: NaiveDate,
        status: String,
        status_name: String,
        why: Option<String>,
    }
}

impl Ctr {
    fn tone(&self) -> &'static str {
        if self.status == "04" { "bad" } else { "warn" }
    }
}

#[derive(Template)]
#[template(path = "staff/ctr.html")]
struct CtrPage {
    ui: Ui,
    list: Vec<Ctr>,
    history: Grid,
    total: i64,
}

async fn ctr(State(state): State<AppState>, desk: Desk) -> AppResult {
    desk.staff.require(Duty::Compliance)?;
    let c = state.pool.get().await?;
    let list: Vec<Ctr> = all(
        &c,
        "SELECT r.ctr_id, r.report_no, o.company_name AS company, r.customer_id, c.customer_no, c.occupation IS NULL AS blank_job, r.business_date AS day, common.fn_code_name('CASH_FLOW', r.flow_type) AS flow, r.amount::bigint AS amount, r.txn_count::bigint AS count, r.due_date AS due, r.report_status AS status, common.fn_code_name('REPORT_STATUS', r.report_status) AS status_name, \
                CASE WHEN r.report_status = '04' THEN (SELECT m.response_message FROM integration.message m WHERE m.source_type = 'CTR' AND m.source_id = r.ctr_id ORDER BY m.created_at DESC LIMIT 1) END AS why \
           FROM compliance.ctr_report r JOIN customer.customer c USING (customer_id) JOIN resort.company o USING (company_code) WHERE r.report_status IN ('01','04') ORDER BY r.report_status DESC, r.due_date, r.ctr_id LIMIT 200",
        &[],
    )
    .await?;
    let history = grid(
        &c,
        "SELECT r.business_date AS \"거래일\", count(*) AS \"건수|num\", sum(r.amount) AS \"금액|won\", count(*) FILTER (WHERE r.report_status = '03') AS \"접수|num\", count(*) FILTER (WHERE r.report_status = '02') AS \"전송중|num\", count(*) FILTER (WHERE r.report_status IN ('01','04')) AS \"남음|num\" FROM compliance.ctr_report r WHERE r.business_date > common.fn_business_date() - 15 GROUP BY r.business_date ORDER BY r.business_date DESC",
        &[],
    )
    .await?
    .titled("거래일별 진행");
    let total = crate::db::value(&c, "SELECT count(*) FROM compliance.ctr_report WHERE report_status IN ('01','04')", &[]).await?;
    render(CtrPage { ui: desk.ui.titled("고액현금거래보고"), list, history, total })
}

async fn send_ctr(State(state): State<AppState>, desk: Desk, Form(params): Form<Params>) -> AppResult {
    desk.staff.require(Duty::Compliance)?;
    let ids = compliance::picked(&params)?;
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    compliance::send_ctr(&tx, &ids, Input(&params).opt("job")).await?;
    tx.commit().await?;
    state.wake.notify_one();
    done("/staff/compliance/ctr", "sent")
}

async fn send_reports(State(state): State<AppState>, desk: Desk, Form(params): Form<Params>) -> AppResult {
    desk.staff.require(Duty::Compliance)?;
    let ids = compliance::picked(&params)?;
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    compliance::send_monthly(&tx, &ids).await?;
    tx.commit().await?;
    state.wake.notify_one();
    done("/staff/compliance#reports", "sent")
}

row_struct! {
    struct Aml {
        alert_id: i64,
        rule_name: String,
        customer_id: i64,
        customer_name: String,
        customer_no: String,
        country: String,
        risk: Option<String>,
        property_name: String,
        day: NaiveDate,
        amount: i64,
        detail: String,
        status: String,
        status_name: String,
        decided_by: Option<String>,
        note: Option<String>,
        report_no: Option<String>,
    }
}

#[derive(Template)]
#[template(path = "staff/aml.html")]
struct AmlPage {
    ui: Ui,
    a: Aml,
    cash: Grid,
    play: Grid,
    history: Grid,
}

async fn alert(
    State(state): State<AppState>,
    desk: Desk,
    Path(id): Path<i64>,
    ClientIp(ip): ClientIp,
    Query(_): Query<Params>,
) -> AppResult {
    desk.staff.require(Duty::Compliance)?;
    let c = state.pool.get().await?;
    let a: Aml = opt(
        &c,
        "SELECT a.alert_id, common.fn_code_name('AML_RULE', a.rule_code) AS rule_name, a.customer_id, c.customer_name, c.customer_no, n.country_name AS country, common.fn_code_name('RISK_GRADE', c.risk_grade) AS risk, p.short_name AS property_name, a.business_date AS day, a.amount::bigint AS amount, a.detail, \
                a.alert_status AS status, common.fn_code_name('AML_STATUS', a.alert_status) AS status_name, u.user_name AS decided_by, a.decision_note AS note, s.report_no \
           FROM compliance.aml_alert a JOIN customer.customer c USING (customer_id) JOIN common.country n ON n.country_code = c.nationality_code JOIN resort.property p ON p.property_code = a.property_code LEFT JOIN common.app_user u ON u.user_id = a.decided_by LEFT JOIN compliance.str_report s ON s.alert_id = a.alert_id WHERE a.alert_id = $1",
        &[&id],
    )
    .await?
    .ok_or(AppError::NotFound)?;
    let args: &[&(dyn tokio_postgres::types::ToSql + Sync)] = &[&a.customer_id, &a.day];
    let cash = grid(&c, "SELECT v.business_date AS \"영업일\", p.short_name AS \"사업장\", common.fn_code_name('CASH_FLOW', v.flow_type) AS \"방향\", count(*) AS \"건수|num\", sum(v.amount) AS \"하루 합계|won\", CASE WHEN sum(v.amount) >= common.fn_param('CTR_AMOUNT') THEN 'good CTR 대상' WHEN sum(v.amount) >= common.fn_param('CTR_AMOUNT') * 0.8 THEN 'bad 기준 바로 아래' ELSE 'off 기준 아래' END AS \"보고 기준|tag\" FROM compliance.v_customer_cash v JOIN resort.property p USING (property_code) WHERE v.customer_id = $1 AND v.business_date BETWEEN $2::date - 14 AND $2::date + 7 GROUP BY v.business_date, p.short_name, v.flow_type ORDER BY v.business_date DESC", args).await?.titled("앞뒤 날짜의 현금 거래");
    let play = grid(&c, "SELECT s.business_date AS \"영업일\", g.game_name AS \"게임\", s.cash_in AS \"낸 현금|won\", s.turnover AS \"총베팅액|won\", s.chips_out AS \"가지고 나온 칩스|won\", s.casino_win AS \"매출|won\" FROM casino.play_session s JOIN casino.game g USING (game_code) WHERE s.customer_id = $1 AND s.business_date BETWEEN $2::date - 14 AND $2::date + 7 ORDER BY s.started_at DESC LIMIT 20", args).await?.titled("게임 기록").or("게임을 한 기록이 없습니다.");
    let history = grid(&c, "SELECT a.business_date AS \"탐지일\", common.fn_code_name('AML_RULE', a.rule_code) AS \"규칙\", a.amount AS \"금액|won\", common.fn_code_name('AML_STATUS', a.alert_status) AS \"결과\", a.decision_note AS \"판단 근거\" FROM compliance.aml_alert a WHERE a.customer_id = $1 AND a.alert_id <> $2 ORDER BY a.business_date DESC", &[&a.customer_id, &id]).await?.titled("이 고객의 다른 탐지").or("다른 탐지가 없습니다.");
    drop(c);
    log_access(&state, &desk.staff, Look { customer_id: Some(a.customer_id), kind: "01", purpose: "04", menu: "compliance" }, ip).await?;
    render(AmlPage { ui: desk.ui.titled("의심거래 검토"), a, cash, play, history })
}

async fn decide(State(state): State<AppState>, desk: Desk, Path(id): Path<i64>, Form(params): Form<Params>) -> AppResult {
    desk.staff.require(Duty::Compliance)?;
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    let reported = compliance::decide_alert(&tx, &Input(&params), id, &desk.staff.user_id).await?;
    tx.commit().await?;
    state.wake.notify_one();
    done(format!("/staff/compliance/alerts/{id}"), if reported { "strdecided" } else { "strskip" })
}

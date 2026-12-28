//! 외부 연동 현황과 전문 처리

use askama::Template;
use axum::extract::{Path, Query, State};
use axum::{Router, routing};
use chrono::{DateTime, NaiveDate, Utc};

use super::{PAGE, done, page_of};
use crate::AppState;
use crate::auth::Duty;
use crate::db::{all, begin, opt};
use crate::domain::{Params, integration};
use crate::error::{AppError, AppResult};
use crate::grid::{Grid, grid};
use crate::row_struct;
use crate::view::{Desk, Opt, Ui, filters, options, render};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/staff/integration", routing::get(home))
        .route("/staff/integration/messages", routing::get(messages))
        .route("/staff/integration/messages/{id}", routing::get(message))
        .route("/staff/integration/messages/{id}/retry", routing::post(retry))
        .route("/staff/integration/interfaces/{code}/{action}", routing::post(switch))
        .route("/staff/integration/machine-events", routing::get(events))
}

row_struct! {
    struct Interface {
        code: String,
        name: String,
        partner: String,
        incoming: bool,
        trigger: String,
        legal_basis: Option<String>,
        on: bool,
        last_ok: Option<DateTime<Utc>>,
        today: i64,
        waiting: i64,
        stopped: i64,
        success: Option<f64>,
        latency: Option<i64>,
    }
}

impl Interface {
    fn tone(&self) -> &'static str {
        match (self.on, self.stopped, self.waiting) {
            (false, ..) => "off",
            (_, 1.., _) => "bad",
            (_, _, 1..) => "warn",
            _ => "good",
        }
    }
    fn word(&self) -> String {
        match (self.on, self.stopped, self.waiting) {
            (false, _, 0) => "멈춤".into(),
            (false, _, n) => format!("멈춤, {n}건 쌓임"),
            (_, n @ 1.., _) => format!("{n}건 중단"),
            (_, _, n @ 1..) => format!("{n}건 대기"),
            _ => "정상".into(),
        }
    }
}

#[derive(Template)]
#[template(path = "staff/integration.html")]
struct HomePage {
    ui: Ui,
    list: Vec<Interface>,
    stopped: Grid,
    machines: Grid,
    recent: Grid,
    remote: bool,
}

async fn home(State(state): State<AppState>, desk: Desk) -> AppResult {
    desk.staff.require(Duty::Integration)?;
    let c = state.pool.get().await?;
    let list = all(
        &c,
        "SELECT interface_code AS code, i.interface_name AS name, p.partner_name AS partner, i.direction = '02' AS incoming, common.fn_code_name('TRIGGER_TYPE', i.trigger_type) AS trigger, i.legal_basis, i.interface_status = '01' AS on, \
                CASE WHEN i.interface_code = 'SLOT-EVENT' THEN e.last_ok ELSE m.last_ok END AS last_ok, CASE WHEN i.interface_code = 'SLOT-EVENT' THEN e.today ELSE COALESCE(m.today, 0) END AS today, COALESCE(w.waiting, 0) AS waiting, COALESCE(w.stopped, 0) AS stopped, a.success, a.latency \
           FROM integration.interface i JOIN integration.partner p USING (partner_code) \
           LEFT JOIN (SELECT interface_code, max(completed_at) AS last_ok, count(*) FILTER (WHERE business_date = common.fn_business_date()) AS today FROM integration.message WHERE created_at > now() - interval '45 days' GROUP BY interface_code) m USING (interface_code) \
           LEFT JOIN (SELECT interface_code, count(*) FILTER (WHERE message_status IN ('01','03')) AS waiting, count(*) FILTER (WHERE message_status = '04') AS stopped FROM integration.message WHERE message_status IN ('01','03','04') GROUP BY interface_code) w USING (interface_code) \
           LEFT JOIN (SELECT x.interface_code, (100.0 * count(*) FILTER (WHERE t.result_code = '0000') / nullif(count(*), 0))::float8 AS success, (percentile_cont(0.95) WITHIN GROUP (ORDER BY t.elapsed_ms))::bigint AS latency FROM integration.message x JOIN integration.message_attempt t USING (message_id) WHERE x.created_at > now() - interval '30 days' AND t.attempted_at > now() - interval '30 days' GROUP BY x.interface_code) a USING (interface_code) \
           LEFT JOIN LATERAL (SELECT max(event_at) AS last_ok, count(*) FILTER (WHERE v.business_date = common.fn_business_date()) AS today FROM integration.machine_event v WHERE i.interface_code = 'SLOT-EVENT' AND v.event_at >= (common.fn_business_date() - 2)::timestamptz) e ON true \
          ORDER BY p.partner_type, interface_code",
        &[],
    )
    .await?;
    let stopped = grid(
        &c,
        "SELECT '/staff/integration/messages/' || m.message_id || ' ' || m.message_key AS \"전문|link\", i.interface_name AS \"연동\", m.created_at AS \"만든 시각\", m.attempt_count AS \"시도|num\", CASE m.message_status WHEN '04' THEN 'bad ' ELSE 'warn ' END || common.fn_code_name('MESSAGE_STATUS', m.message_status) AS \"상태|tag\", m.response_message AS \"마지막 응답\", m.next_attempt_at AS \"다음 시도\" \
           FROM integration.message m JOIN integration.interface i USING (interface_code) WHERE m.message_status <> '02' ORDER BY m.message_status DESC, m.created_at LIMIT 30",
        &[],
    )
    .await?
    .titled("성공하지 못한 전문")
    .or("모든 전문을 보냈습니다.");
    let machines = grid(
        &c,
        "SELECT p.short_name AS \"사업장\", count(*) AS \"이벤트|num\", count(DISTINCT e.machine_id) AS \"머신|num\", count(*) FILTER (WHERE e.event_code IN ('27','28','60','61')) AS \"장애|num\", count(*) FILTER (WHERE e.event_code = '11' AND e.work_order_no IS NULL) AS \"작업번호 없는 문 열림|num\", max(e.event_at) AS \"마지막 수신\" \
           FROM integration.machine_event e JOIN resort.property p USING (property_code) WHERE e.event_at >= (common.fn_business_date() - 6)::timestamptz AND e.business_date > common.fn_business_date() - 7 GROUP BY p.property_code ORDER BY p.sort_order",
        &[],
    )
    .await?
    .titled("머신 이벤트(7일)");
    let recent = grid(
        &c,
        "SELECT '/staff/integration/messages/' || m.message_id || ' ' || m.message_key AS \"전문|link\", i.interface_name AS \"연동\", m.completed_at AS \"완료\", m.receipt_no AS \"접수번호\" FROM integration.message m JOIN integration.interface i USING (interface_code) WHERE m.message_status = '02' AND m.created_at > now() - interval '45 days' ORDER BY m.completed_at DESC NULLS LAST LIMIT 12",
        &[],
    )
    .await?
    .titled("방금 성공한 전문");
    render(HomePage { ui: desk.ui.titled("외부 연동"), list, stopped, machines, recent, remote: state.config.partner_url.is_some() })
}

#[derive(Template)]
#[template(path = "staff/messages.html")]
struct MessagesPage {
    ui: Ui,
    interfaces: Vec<Opt>,
    status: Vec<Opt>,
    grid: Grid,
    page: i64,
    more: bool,
    keep: String,
}

async fn messages(State(state): State<AppState>, desk: Desk, Query(params): Query<Params>) -> AppResult {
    desk.staff.require(Duty::Integration)?;
    row_struct! {
        struct Name {
            code: String,
            name: String,
        }
    }
    let c = state.pool.get().await?;
    let names: Vec<Name> = all(&c, "SELECT interface_code AS code, interface_name AS name FROM integration.interface WHERE interface_code <> 'SLOT-EVENT' ORDER BY interface_code", &[]).await?;
    let code = params.get("interface").filter(|v| names.iter().any(|n| n.code == **v)).cloned().unwrap_or_default();
    let status = params.get("status").filter(|v| state.codes.has("MESSAGE_STATUS", v)).cloned().unwrap_or_default();
    let page = page_of(&params);
    let mut list = grid(
        &c,
        "SELECT '/staff/integration/messages/' || m.message_id || ' ' || m.message_key AS \"전문|link\", i.interface_name AS \"연동\", p.short_name AS \"사업장\", m.business_date AS \"영업일\", m.created_at AS \"만든 시각\", m.attempt_count AS \"시도|num\", \
                CASE m.message_status WHEN '02' THEN 'good ' WHEN '04' THEN 'bad ' ELSE 'warn ' END || common.fn_code_name('MESSAGE_STATUS', m.message_status) AS \"상태|tag\", m.receipt_no AS \"접수번호\" \
           FROM integration.message m JOIN integration.interface i USING (interface_code) LEFT JOIN resort.property p USING (property_code) WHERE ($1 = '' OR m.interface_code = $1) AND ($2 = '' OR m.message_status = $2) ORDER BY m.created_at DESC, m.message_id DESC LIMIT $3 OFFSET $4",
        &[&code, &status, &(PAGE + 1), &((page - 1) * PAGE)],
    )
    .await?;
    let more = list.take_page(PAGE);
    let mut interfaces = options([("", "모든 연동")], &code);
    interfaces.extend(options(names.iter().map(|n| (&n.code, &n.name)), &code));
    let mut statuses = options([("", "모든 상태")], &status);
    statuses.extend(state.codes.options("MESSAGE_STATUS", &status));
    render(MessagesPage {
        ui: desk.ui.titled("전문 조회"),
        keep: format!("interface={code}&status={status}&"),
        interfaces,
        status: statuses,
        grid: list,
        page,
        more,
    })
}

row_struct! {
    struct Message {
        message_id: i64,
        key: String,
        interface_name: String,
        partner_name: String,
        endpoint: String,
        property_name: Option<String>,
        business_date: NaiveDate,
        created_at: DateTime<Utc>,
        payload: serde_json::Value,
        status: String,
        status_name: String,
        attempts: i64,
        max_attempts: i64,
        next_at: Option<DateTime<Utc>>,
        completed_at: Option<DateTime<Utc>>,
        response: Option<String>,
        response_code: Option<String>,
        receipt_no: Option<String>,
        source_type: Option<String>,
        on: bool,
    }
}

impl Message {
    fn refused(&self) -> bool {
        self.open() && integration::refused(self.source_type.as_deref(), self.response_code.as_deref())
    }
    fn body(&self) -> String {
        serde_json::to_string_pretty(&self.payload).unwrap_or_default()
    }
    fn open(&self) -> bool {
        self.status != "02"
    }
    fn tone(&self) -> &'static str {
        match self.status.as_str() {
            "02" => "good",
            "04" => "bad",
            _ => "warn",
        }
    }
}

#[derive(Template)]
#[template(path = "staff/message.html")]
struct MessagePage {
    ui: Ui,
    m: Message,
    attempts: Grid,
    may_fix: bool,
}

async fn message(State(state): State<AppState>, desk: Desk, Path(id): Path<i64>) -> AppResult {
    desk.staff.require(Duty::Integration)?;
    let c = state.pool.get().await?;
    let m: Message = opt(
        &c,
        "SELECT m.message_id, m.message_key AS key, i.interface_name, p.partner_name, i.endpoint_path AS endpoint, r.short_name AS property_name, m.business_date, m.created_at, m.payload, m.message_status AS status, common.fn_code_name('MESSAGE_STATUS', m.message_status) AS status_name, m.attempt_count::bigint AS attempts, i.max_attempts::bigint AS max_attempts, \
                m.next_attempt_at AS next_at, m.completed_at, m.response_message AS response, m.response_code, m.receipt_no, m.source_type, i.interface_status = '01' AS on \
           FROM integration.message m JOIN integration.interface i USING (interface_code) JOIN integration.partner p USING (partner_code) LEFT JOIN resort.property r USING (property_code) WHERE m.message_id = $1",
        &[&id],
    )
    .await?
    .ok_or(AppError::NotFound)?;
    let attempts = grid(
        &c,
        "SELECT attempt_no AS \"회차|num\", attempted_at AS \"시각\", elapsed_ms AS \"응답(ms)|num\", CASE WHEN result_code = '0000' THEN 'good ' WHEN result_code IN ('TIMEOUT','E503') THEN 'warn ' ELSE 'bad ' END || result_code AS \"결과|tag\", result_message AS \"내용\" FROM integration.message_attempt WHERE message_id = $1 ORDER BY attempted_at, attempt_id",
        &[&id],
    )
    .await?
    .titled("시도 이력")
    .or("아직 보내지 않았습니다.");
    render(MessagePage { may_fix: desk.staff.can(Duty::Compliance), ui: desk.ui.titled(m.key.clone()), m, attempts })
}

async fn retry(State(state): State<AppState>, desk: Desk, Path(id): Path<i64>) -> AppResult {
    desk.staff.require(Duty::Integration)?;
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    integration::retry(&tx, id).await?;
    tx.commit().await?;
    state.wake.notify_one();
    done(format!("/staff/integration/messages/{id}"), "retry")
}

async fn switch(State(state): State<AppState>, desk: Desk, Path((code, action)): Path<(String, String)>) -> AppResult {
    desk.staff.require(Duty::Integration)?;
    let on = match action.as_str() {
        "resume" => true,
        "pause" => false,
        _ => return Err(AppError::NotFound),
    };
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    integration::set_interface(&tx, &code, on).await?;
    tx.commit().await?;
    state.wake.notify_one();
    done("/staff/integration", if on { "resumed" } else { "paused" })
}

#[derive(Template)]
#[template(path = "staff/machine_events.html")]
struct EventsPage {
    ui: Ui,
    tabs: Vec<Opt>,
    kind: Vec<Opt>,
    property: String,
    grid: Grid,
    page: i64,
    more: bool,
    keep: String,
}

async fn events(State(state): State<AppState>, desk: Desk, Query(params): Query<Params>) -> AppResult {
    desk.staff.require(Duty::Integration)?;
    let (p, tabs) = super::property(&state, &desk.staff, &params, false);
    let kind = params.get("kind").filter(|k| state.codes.has("MACHINE_EVENT", k)).cloned().unwrap_or_default();
    let page = page_of(&params);
    let c = state.pool.get().await?;
    let mut list = grid(
        &c,
        "SELECT e.event_at AS \"시각\", m.machine_no AS \"머신\", e.event_code AS \"코드\", common.fn_code_name('MACHINE_EVENT', e.event_code) AS \"이벤트\", CASE WHEN e.event_code = '11' AND e.work_order_no IS NULL THEN 'bad 작업번호 없음' ELSE 'off ' || COALESCE(e.work_order_no, '–') END AS \"작업번호|tag\" \
           FROM integration.machine_event e JOIN casino.gaming_machine m USING (machine_id) WHERE e.property_code = $1 AND e.event_at >= (common.fn_business_date() - 30)::timestamptz AND ($2 = '' OR e.event_code = $2) ORDER BY e.event_at DESC, e.event_id DESC LIMIT $3 OFFSET $4",
        &[&p, &kind, &(PAGE + 1), &((page - 1) * PAGE)],
    )
    .await?;
    let more = list.take_page(PAGE);
    let mut kinds = options([("", "모든 이벤트")], &kind);
    kinds.extend(state.codes.options("MACHINE_EVENT", &kind));
    render(EventsPage {
        ui: desk.ui.titled("머신 이벤트"),
        keep: format!("p={p}&kind={kind}&"),
        tabs,
        kind: kinds,
        property: p,
        grid: list,
        page,
        more,
    })
}

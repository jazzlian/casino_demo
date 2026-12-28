//! 서베일런스: 관제 현황, 알림, 사건, 카메라, 녹화물과 파기, 영상 신청

use askama::Template;
use axum::extract::{Path, Query, State};
use axum::{Form, Router, routing};
use chrono::{DateTime, NaiveDate, Utc};

use super::{PAGE, done, page_of, property};
use crate::AppState;
use crate::auth::{ClientIp, Duty, Look, log_access};
use crate::db::{all, begin, opt, value_opt};
use crate::domain::surveillance::{self as sv, Alert};
use crate::domain::{Input, Params};
use crate::error::{AppError, AppResult};
use crate::floor;
use crate::grid::{Grid, grid};
use crate::row_struct;
use crate::view::{Desk, Opt, Ui, filters, options, render, seoul};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/staff/surveillance", routing::get(home))
        .route("/staff/surveillance/alerts", routing::get(alerts))
        .route("/staff/surveillance/alerts/{id}", routing::get(alert).post(handle))
        .route("/staff/surveillance/incidents", routing::get(incidents).post(open))
        .route("/staff/surveillance/incidents/{id}", routing::get(incident))
        .route("/staff/surveillance/incidents/{id}/actions", routing::post(act))
        .route("/staff/surveillance/incidents/{id}/evidence", routing::post(hold))
        .route("/staff/surveillance/cameras/{id}", routing::get(camera).post(set_camera))
        .route("/staff/surveillance/cameras/{id}/aim", routing::post(aim))
        .route("/staff/surveillance/recordings", routing::get(recordings))
        .route("/staff/surveillance/requests", routing::get(requests).post(receive))
        .route("/staff/surveillance/requests/{id}", routing::post(decide))
}

#[derive(Template)]
#[template(path = "staff/surveillance.html")]
struct HomePage {
    ui: Ui,
    property: String,
    tabs: Vec<Opt>,
    open: Vec<Alert>,
    plan: String,
    blind: Grid,
    outages: Grid,
    cases: Grid,
    logs: Grid,
    waiting: i64,
}

async fn home(State(state): State<AppState>, desk: Desk, Query(params): Query<Params>) -> AppResult {
    desk.staff.require(Duty::Surveillance)?;
    let (p, tabs) = property(&state, &desk.staff, &params, false);
    let c = state.pool.get().await?;
    let args: &[&(dyn tokio_postgres::types::ToSql + Sync)] = &[&p];
    let open = all(
        &c,
        &format!(
            "{} WHERE a.property_code = $1 AND a.alert_status IN ('01','02') ORDER BY a.severity DESC, a.alert_at LIMIT 30",
            sv::ALERT
        ),
        args,
    )
    .await?;
    let blind = grid(&c, "SELECT kind AS \"구분\", unit_no AS \"번호\", 'bad ' || problem AS \"문제|tag\" FROM surveillance.v_blind_spot WHERE property_code = $1 ORDER BY kind, unit_no", args).await?.titled("사각지대").or("모든 테이블과 머신을 정상 카메라가 비춥니다.");
    let outages = grid(&c, "SELECT '/staff/surveillance/cameras/' || c.camera_id || ' ' || c.camera_no AS \"카메라|link\", c.location_name AS \"위치\", common.fn_code_name('CAMERA_SCENE', c.scene_code) AS \"장면\", o.started_at AS \"꺼진 시각\", common.fn_code_name('OUTAGE_CAUSE', o.cause_code) AS \"원인\", o.remark AS \"내용\" FROM surveillance.camera_outage o JOIN surveillance.camera c USING (camera_id) WHERE c.property_code = $1 AND o.ended_at IS NULL ORDER BY o.started_at", args).await?.titled("꺼진 카메라").or("꺼진 카메라가 없습니다.");
    let cases = grid(&c, "SELECT '/staff/surveillance/incidents/' || i.incident_id || ' ' || i.incident_no AS \"사건번호|link\", common.fn_code_name('INCIDENT_TYPE', i.incident_type) AS \"종류\", i.occurred_at AS \"발생\", CASE i.severity WHEN '03' THEN 'bad ' WHEN '02' THEN 'warn ' ELSE 'off ' END || common.fn_code_name('SEVERITY', i.severity) AS \"중요도|tag\", common.fn_code_name('INCIDENT_STATUS', i.incident_status) AS \"상태\", u.user_name AS \"담당\" FROM surveillance.incident i LEFT JOIN common.app_user u ON u.user_id = i.assigned_to WHERE i.property_code = $1 AND i.incident_status <> '03' ORDER BY i.severity DESC, i.occurred_at", args).await?.titled("진행 중인 사건").or("진행 중인 사건이 없습니다.");
    let logs = grid(&c, "SELECT w.business_date AS \"영업일\", common.fn_code_name('SHIFT', w.shift_code) AS \"근무조\", u.user_name AS \"근무자\", w.patrol_count AS \"화면 순찰|num\", w.finding_count AS \"발견|num\", w.summary AS \"요약\" FROM surveillance.watch_log w LEFT JOIN common.app_user u ON u.user_id = w.observer_user_id WHERE w.property_code = $1 ORDER BY w.business_date DESC, w.shift_code DESC LIMIT 6", args).await?.titled("모니터링 일지");
    render(HomePage {
        plan: floor::draw(&floor::load(&c, &p).await?, true),
        waiting: crate::db::value(
            &c,
            "SELECT count(*) FROM surveillance.footage_request WHERE property_code = $1 AND request_status = '01'",
            args,
        )
        .await?,
        ui: desk.ui.titled("서베일런스"),
        property: p,
        tabs,
        open,
        blind,
        outages,
        cases,
        logs,
    })
}

#[derive(Template)]
#[template(path = "staff/sv_alerts.html")]
struct AlertsPage {
    ui: Ui,
    property: String,
    tabs: Vec<Opt>,
    kind: Vec<Opt>,
    grid: Grid,
    page: i64,
    more: bool,
    keep: String,
}

async fn alerts(State(state): State<AppState>, desk: Desk, Query(params): Query<Params>) -> AppResult {
    desk.staff.require(Duty::Surveillance)?;
    let (p, tabs) = property(&state, &desk.staff, &params, false);
    let kind = params.get("kind").filter(|k| state.codes.has("ALERT_TYPE", k)).cloned().unwrap_or_default();
    let page = page_of(&params);
    let c = state.pool.get().await?;
    let mut list = grid(
        &c,
        "SELECT '/staff/surveillance/alerts/' || a.alert_id || ' ' || a.title AS \"알림|link\", common.fn_code_name('ALERT_TYPE', a.alert_type) AS \"종류\", a.alert_at AS \"시각\", CASE a.alert_status WHEN '01' THEN 'warn ' WHEN '02' THEN 'warn ' WHEN '03' THEN 'bad ' ELSE 'off ' END || common.fn_code_name('ALERT_STATUS', a.alert_status) AS \"처리|tag\", u.user_name AS \"담당\", a.handle_note AS \"내용\" \
           FROM surveillance.alert a LEFT JOIN common.app_user u ON u.user_id = a.handled_by WHERE a.property_code = $1 AND ($2 = '' OR a.alert_type = $2) ORDER BY a.alert_at DESC, a.alert_id DESC LIMIT $3 OFFSET $4",
        &[&p, &kind, &(PAGE + 1), &((page - 1) * PAGE)],
    )
    .await?;
    let more = list.take_page(PAGE);
    let mut kinds = options([("", "모든 알림")], &kind);
    kinds.extend(state.codes.options("ALERT_TYPE", &kind));
    render(AlertsPage {
        ui: desk.ui.titled("감시 알림"),
        keep: format!("p={p}&kind={kind}&"),
        property: p,
        tabs,
        kind: kinds,
        grid: list,
        page,
        more,
    })
}

#[derive(Template)]
#[template(path = "staff/sv_alert.html")]
struct AlertPage {
    ui: Ui,
    a: Alert,
    context: Grid,
    kinds: Vec<Opt>,
}

async fn load_alert(state: &AppState, desk: &Desk, id: i64) -> AppResult<Alert> {
    desk.staff.require(Duty::Surveillance)?;
    let c = state.pool.get().await?;
    let a: Alert = opt(&c, &format!("{} WHERE a.alert_id = $1", sv::ALERT), &[&id]).await?.ok_or(AppError::NotFound)?;
    desk.staff.require_at(Duty::Surveillance, &a.property_code)?;
    Ok(a)
}

async fn alert(State(state): State<AppState>, desk: Desk, Path(id): Path<i64>, ClientIp(ip): ClientIp) -> AppResult {
    let a = load_alert(&state, &desk, id).await?;
    let c = state.pool.get().await?;
    // 알림마다 판단에 필요한 업무 기록이 다르다
    let context = if let (Some(t), "02" | "07" | "03") = (a.table_id, a.alert_type.as_str()) {
        grid(&c, "SELECT s.started_at AS \"시작|hm\", s.ended_at AS \"끝|hm\", c.customer_no AS \"고객번호\", t.tier_name AS \"등급\", s.avg_bet AS \"평균 베팅|won\", s.cash_in + s.chips_in AS \"가져온 금액|won\", s.chips_out AS \"가지고 나간 칩스|won\", s.casino_win AS \"매출|won\" FROM casino.play_session s JOIN customer.customer c USING (customer_id) LEFT JOIN customer.membership m USING (customer_id) LEFT JOIN customer.tier t USING (tier_code) WHERE s.table_id = $1 AND s.business_date = $2 ORDER BY abs(s.casino_win) DESC LIMIT 12", &[&t, &a.business_date]).await?.titled("그날 그 테이블의 게임. 금액이 큰 순서")
    } else if let Some(m) = a.machine_id {
        grid(&c, "SELECT e.event_at AS \"시각|hm\", common.fn_code_name('MACHINE_EVENT', e.event_code) AS \"이벤트\", COALESCE(e.work_order_no, '작업번호 없음') AS \"작업번호\" FROM integration.machine_event e WHERE e.machine_id = $1 AND e.business_date = $2 AND e.event_at BETWEEN $3::timestamptz - interval '3 hours' AND $3::timestamptz + interval '3 hours' ORDER BY e.event_at", &[&m, &a.business_date, &a.alert_at]).await?.titled("앞뒤 3시간 머신 이벤트")
    } else if let Some(k) = a.customer_id {
        grid(&c, "SELECT x.at AS \"시각\", x.what AS \"일\", x.amount AS \"금액|won\" FROM (SELECT admitted_at AS at, CASE decision WHEN '01' THEN '입장' ELSE '입장 거절: ' || common.fn_code_name('DENY_REASON', deny_reason) END AS what, NULL::numeric AS amount FROM casino.admission WHERE customer_id = $1 AND business_date BETWEEN $2::date - 30 AND $2::date \
              UNION ALL SELECT txn_at, common.fn_code_name('CAGE_TXN_TYPE', txn_type), GREATEST(cash_in, cash_out, chip_in, chip_out) FROM cage.cage_transaction WHERE customer_id = $1 AND business_date BETWEEN $2::date - 7 AND $2::date) x ORDER BY x.at DESC LIMIT 15", &[&k, &a.business_date]).await?.titled("이 고객의 최근 기록")
    } else {
        Grid::default()
    };
    drop(c);
    if a.camera_id.is_some() {
        log_access(&state, &desk.staff, Look { customer_id: a.customer_id, kind: "04", purpose: "05", menu: "surveillance" }, ip).await?;
    }
    render(AlertPage { ui: desk.ui.titled("감시 알림"), kinds: state.codes.options("INCIDENT_TYPE", "01"), a, context })
}

async fn handle(State(state): State<AppState>, desk: Desk, Path(id): Path<i64>, Form(params): Form<Params>) -> AppResult {
    let a = load_alert(&state, &desk, id).await?;
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    let incident = sv::handle_alert(&tx, &state.codes, &Input(&params), id, &desk.staff.user_id).await?;
    tx.commit().await?;
    match incident {
        Some(i) => done(format!("/staff/surveillance/incidents/{i}"), "opened"),
        None => done(format!("/staff/surveillance?p={}", a.property_code), "cleared"),
    }
}

#[derive(Template)]
#[template(path = "staff/sv_incidents.html")]
struct IncidentsPage {
    ui: Ui,
    property: String,
    tabs: Vec<Opt>,
    summary: Grid,
    grid: Grid,
    page: i64,
    more: bool,
    keep: String,
    kinds: Vec<Opt>,
    severities: Vec<Opt>,
    now: String,
}

fn local(t: DateTime<Utc>) -> String {
    seoul(t).format("%Y-%m-%dT%H:%M").to_string()
}

async fn incidents(State(state): State<AppState>, desk: Desk, Query(params): Query<Params>) -> AppResult {
    desk.staff.require(Duty::Surveillance)?;
    let (p, tabs) = property(&state, &desk.staff, &params, false);
    let page = page_of(&params);
    let c = state.pool.get().await?;
    let mut list = grid(
        &c,
        "SELECT '/staff/surveillance/incidents/' || i.incident_id || ' ' || i.incident_no AS \"사건번호|link\", common.fn_code_name('INCIDENT_TYPE', i.incident_type) AS \"종류\", i.occurred_at AS \"발생\", i.summary AS \"내용\", i.loss_amount AS \"손실|won\", i.recovered_amount AS \"회수|won\", \
                CASE i.incident_status WHEN '03' THEN 'off ' ELSE 'warn ' END || common.fn_code_name('INCIDENT_STATUS', i.incident_status) AS \"상태|tag\", u.user_name AS \"담당\" FROM surveillance.incident i LEFT JOIN common.app_user u ON u.user_id = i.assigned_to WHERE i.property_code = $1 ORDER BY (i.incident_status = '03'), i.occurred_at DESC LIMIT $2 OFFSET $3",
        &[&p, &(PAGE + 1), &((page - 1) * PAGE)],
    )
    .await?
    .titled("사건");
    let more = list.take_page(PAGE);
    let summary = grid(
        &c,
        "SELECT common.fn_code_name('INCIDENT_TYPE', incident_type) AS \"종류\", count(*) AS \"사건|num\", sum(loss_amount) AS \"손실|won\", sum(recovered_amount) AS \"회수|won\", round(100 * sum(recovered_amount) / nullif(sum(loss_amount), 0), 1) AS \"회수율|pct\", count(*) FILTER (WHERE police_reported_yn = 'Y') AS \"신고|num\" FROM surveillance.incident WHERE property_code = $1 AND business_date > common.fn_business_date() - 365 GROUP BY incident_type ORDER BY 2 DESC",
        &[&p],
    )
    .await?
    .titled("최근 1년");
    let now: DateTime<Utc> = crate::db::value(&c, "SELECT common.fn_business_now()", &[]).await?;
    render(IncidentsPage {
        ui: desk.ui.titled("사건"),
        keep: format!("p={p}&"),
        property: p,
        tabs,
        summary,
        grid: list,
        page,
        more,
        kinds: state.codes.options("INCIDENT_TYPE", "04"),
        severities: state.codes.options("SEVERITY", "02"),
        now: local(now),
    })
}

async fn open(State(state): State<AppState>, desk: Desk, Form(params): Form<Params>) -> AppResult {
    let input = Input(&params);
    let p = input.text("p", "사업장", 3)?;
    desk.staff.require_at(Duty::Surveillance, &p)?;
    let new = sv::NewIncident {
        property: &p,
        kind: &input.code(&state.codes, "INCIDENT_TYPE", "incident_type", "종류")?,
        severity: &input.code(&state.codes, "SEVERITY", "severity", "중요도")?,
        occurred_at: input.time("occurred_at", "발생 시각")?,
        summary: &input.text("summary", "내용", 1000)?,
        loss: input.count("loss", "손실 금액")?,
        alert_id: None,
        table_id: None,
        machine_id: None,
        customer_id: None,
    };
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    let id = sv::open_incident(&tx, &new, &desk.staff.user_id).await?;
    tx.commit().await?;
    done(format!("/staff/surveillance/incidents/{id}"), "opened")
}

row_struct! {
    struct Incident {
        incident_id: i64,
        incident_no: String,
        property_code: String,
        property_name: String,
        kind: String,
        severity: String,
        occurred_at: DateTime<Utc>,
        alert_id: Option<i64>,
        place: Option<String>,
        customer_id: Option<i64>,
        customer_no: Option<String>,
        loss: i64,
        recovered: i64,
        summary: String,
        status: String,
        status_name: String,
        assignee: Option<String>,
        police: bool,
        closed_at: Option<DateTime<Utc>>,
        conclusion: Option<String>,
    }
}

row_struct! {
    struct Step {
        at: DateTime<Utc>,
        kind: String,
        note: String,
        by: Option<String>,
    }
}

#[derive(Template)]
#[template(path = "staff/sv_incident.html")]
struct IncidentPage {
    ui: Ui,
    i: Incident,
    steps: Vec<Step>,
    evidence: Grid,
    actions: Vec<Opt>,
    cameras: Vec<Opt>,
    from: String,
    to: String,
}

const INCIDENT: &str = "SELECT i.incident_id, i.incident_no, i.property_code::text AS property_code, p.short_name AS property_name, common.fn_code_name('INCIDENT_TYPE', i.incident_type) AS kind, common.fn_code_name('SEVERITY', i.severity) AS severity, i.occurred_at, i.alert_id, COALESCE(t.table_no, m.machine_no) AS place, i.customer_id, c.customer_no, i.loss_amount::bigint AS loss, i.recovered_amount::bigint AS recovered, \
    i.summary, i.incident_status AS status, common.fn_code_name('INCIDENT_STATUS', i.incident_status) AS status_name, u.user_name AS assignee, i.police_reported_yn = 'Y' AS police, i.closed_at, i.conclusion \
  FROM surveillance.incident i JOIN resort.property p USING (property_code) LEFT JOIN casino.gaming_table t USING (table_id) LEFT JOIN casino.gaming_machine m USING (machine_id) LEFT JOIN customer.customer c USING (customer_id) LEFT JOIN common.app_user u ON u.user_id = i.assigned_to WHERE i.incident_id = $1";

async fn cameras(c: &impl deadpool_postgres::GenericClient, property: &str, current: Option<i32>) -> anyhow::Result<Vec<Opt>> {
    row_struct! {
        struct Cam {
            id: i32,
            name: String,
        }
    }
    let list: Vec<Cam> = all(c, "SELECT camera_id AS id, camera_no || ' ' || location_name || CASE WHEN camera_status = '01' THEN '' ELSE ' (장애)' END AS name FROM surveillance.camera WHERE property_code = $1 ORDER BY camera_no", &[&property]).await?;
    Ok(list.into_iter().map(|x| Opt { selected: Some(x.id) == current, value: x.id.to_string(), label: x.name }).collect())
}

async fn incident(State(state): State<AppState>, desk: Desk, Path(id): Path<i64>, ClientIp(ip): ClientIp) -> AppResult {
    desk.staff.require(Duty::Surveillance)?;
    let c = state.pool.get().await?;
    let i: Incident = opt(&c, INCIDENT, &[&id]).await?.ok_or(AppError::NotFound)?;
    desk.staff.require_at(Duty::Surveillance, &i.property_code)?;
    let steps = all(&c, "SELECT a.action_at AS at, common.fn_code_name('INCIDENT_ACTION', a.action_type) AS kind, a.note, u.user_name AS by FROM surveillance.incident_action a LEFT JOIN common.app_user u ON u.user_id = a.acted_by WHERE a.incident_id = $1 ORDER BY a.action_at, a.action_id", &[&id]).await?;
    let evidence = grid(
        &c,
        "SELECT '/staff/surveillance/cameras/' || c.camera_id || ' ' || c.camera_no AS \"카메라|link\", c.location_name AS \"위치\", e.clip_from AS \"시작\", e.clip_to AS \"끝\", e.file_name AS \"파일\", left(e.file_hash, 16) || '…' AS \"SHA-256|muted\", e.hold_until AS \"보존 기한\", CASE e.evidence_status WHEN '01' THEN 'good 보존중' ELSE 'off 기한 끝' END AS \"상태|tag\" \
           FROM surveillance.evidence e JOIN surveillance.camera c USING (camera_id) WHERE e.incident_id = $1 ORDER BY e.clip_from",
        &[&id],
    )
    .await?
    .titled("보존한 영상")
    .or("아직 보존한 영상이 없습니다. 종결하려면 하나 이상 있어야 합니다.");
    let near: Option<i32> = value_opt(&c, "SELECT COALESCE((SELECT camera_id FROM surveillance.alert WHERE alert_id = $1), (SELECT min(camera_id) FROM surveillance.camera_target WHERE table_id = (SELECT table_id FROM surveillance.incident WHERE incident_id = $2)))", &[&i.alert_id, &id]).await?;
    let cameras = cameras(&c, &i.property_code, near).await?;
    drop(c);
    log_access(&state, &desk.staff, Look { customer_id: i.customer_id, kind: "04", purpose: "05", menu: "surveillance" }, ip).await?;
    render(IncidentPage {
        actions: state
            .codes
            .options("INCIDENT_ACTION", "02")
            .into_iter()
            .filter(|o| matches!(o.value.as_str(), "02" | "03" | "05"))
            .collect(),
        from: local(i.occurred_at - chrono::TimeDelta::minutes(30)),
        to: local(i.occurred_at + chrono::TimeDelta::minutes(30)),
        ui: desk.ui.titled(i.incident_no.clone()),
        i,
        steps,
        evidence,
        cameras,
    })
}

async fn incident_property(tx: &impl deadpool_postgres::GenericClient, id: i64) -> AppResult<String> {
    value_opt::<String>(tx, "SELECT property_code::text FROM surveillance.incident WHERE incident_id = $1", &[&id])
        .await?
        .ok_or(AppError::NotFound)
}

async fn act(State(state): State<AppState>, desk: Desk, Path(id): Path<i64>, Form(params): Form<Params>) -> AppResult {
    desk.staff.require(Duty::Surveillance)?;
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    desk.staff.require_at(Duty::Surveillance, &incident_property(&tx, id).await?)?;
    sv::add_action(&tx, &state.codes, &Input(&params), id, &desk.staff.user_id).await?;
    tx.commit().await?;
    done(
        format!("/staff/surveillance/incidents/{id}"),
        if params.get("action_type").is_some_and(|a| a == "06") { "closedcase" } else { "acted" },
    )
}

async fn hold(State(state): State<AppState>, desk: Desk, Path(id): Path<i64>, Form(params): Form<Params>) -> AppResult {
    desk.staff.require(Duty::Surveillance)?;
    let input = Input(&params);
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    desk.staff.require_at(Duty::Surveillance, &incident_property(&tx, id).await?)?;
    sv::hold(&tx, id, input.id32("camera_id")?, None, input.time("from", "시작 시각")?, input.time("to", "끝 시각")?, &desk.staff.user_id)
        .await?;
    tx.commit().await?;
    done(format!("/staff/surveillance/incidents/{id}"), "held")
}

row_struct! {
    struct Camera {
        camera_id: i32,
        camera_no: String,
        property_code: String,
        location: String,
        scene: String,
        kind: String,
        retention: i64,
        installed: NaiveDate,
        up: bool,
        status_name: String,
        watching: Option<String>,
    }
}

#[derive(Template)]
#[template(path = "staff/sv_camera.html")]
struct CameraPage {
    ui: Ui,
    k: Camera,
    outages: Grid,
    recordings: Grid,
    causes: Vec<Opt>,
    unwatched: Vec<Opt>,
}

const CAMERA: &str = "SELECT c.camera_id, c.camera_no, c.property_code::text AS property_code, c.location_name AS location, common.fn_code_name('CAMERA_SCENE', c.scene_code) AS scene, common.fn_code_name('CAMERA_TYPE', c.camera_type) AS kind, c.retention_days::bigint AS retention, c.installed_date AS installed, c.camera_status = '01' AS up, common.fn_code_name('CAMERA_STATUS', c.camera_status) AS status_name, \
    (SELECT string_agg(COALESCE(t.table_no, m.machine_no), ', ' ORDER BY COALESCE(t.table_no, m.machine_no)) FROM surveillance.camera_target x LEFT JOIN casino.gaming_table t USING (table_id) LEFT JOIN casino.gaming_machine m USING (machine_id) WHERE x.camera_id = c.camera_id) AS watching FROM surveillance.camera c WHERE c.camera_id = $1";

async fn camera(State(state): State<AppState>, desk: Desk, Path(id): Path<i32>) -> AppResult {
    desk.staff.require(Duty::Surveillance)?;
    let c = state.pool.get().await?;
    let k: Camera = opt(&c, CAMERA, &[&id]).await?.ok_or(AppError::NotFound)?;
    desk.staff.require_at(Duty::Surveillance, &k.property_code)?;
    let outages = grid(&c, "SELECT o.started_at AS \"꺼짐\", o.ended_at AS \"복구\", round(extract(epoch FROM COALESCE(o.ended_at, common.fn_business_now()) - o.started_at) / 60) AS \"분|num\", common.fn_code_name('OUTAGE_CAUSE', o.cause_code) AS \"원인\", u.user_name AS \"처리\", o.remark AS \"내용\" FROM surveillance.camera_outage o LEFT JOIN common.app_user u ON u.user_id = o.handled_by WHERE o.camera_id = $1 ORDER BY o.started_at DESC LIMIT 12", &[&id]).await?.titled("장애 이력").or("장애 이력이 없습니다.");
    let recordings = grid(&c, "SELECT r.business_date AS \"영업일\", r.control_no AS \"관리번호\", r.size_gb AS \"용량(GB)\", r.gap_minutes AS \"끊긴 분|num\", CASE r.recording_status WHEN '02' THEN 'warn 사건 보존' ELSE 'good 보관' END AS \"상태|tag\", COALESCE((SELECT max(e.hold_until) FROM surveillance.evidence e WHERE r.recording_status = '02' AND e.camera_id = r.camera_id AND e.business_date = r.business_date), r.expires_on) AS \"파기 예정\" FROM surveillance.recording r WHERE r.camera_id = $1 ORDER BY r.business_date DESC LIMIT 35", &[&id]).await?.titled("녹화물");
    row_struct! {
        struct Seat {
            id: i32,
            no: String,
        }
    }
    let seats: Vec<Seat> = all(&c, "SELECT t.table_id AS id, t.table_no AS no FROM surveillance.v_blind_spot b JOIN casino.gaming_table t ON t.property_code = b.property_code AND t.table_no = b.unit_no WHERE b.kind = '테이블' AND b.property_code = $1 ORDER BY 2", &[&k.property_code]).await?;
    render(CameraPage {
        causes: state.codes.options("OUTAGE_CAUSE", "01"),
        unwatched: seats.into_iter().map(|s| Opt { value: s.id.to_string(), label: s.no, selected: false }).collect(),
        ui: desk.ui.titled(k.camera_no.clone()),
        k,
        outages,
        recordings,
    })
}

async fn camera_property(tx: &impl deadpool_postgres::GenericClient, id: i32) -> AppResult<String> {
    value_opt::<String>(tx, "SELECT property_code::text FROM surveillance.camera WHERE camera_id = $1", &[&id])
        .await?
        .ok_or(AppError::NotFound)
}

async fn set_camera(State(state): State<AppState>, desk: Desk, Path(id): Path<i32>, Form(params): Form<Params>) -> AppResult {
    desk.staff.require(Duty::Surveillance)?;
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    desk.staff.require_at(Duty::Surveillance, &camera_property(&tx, id).await?)?;
    sv::set_camera(&tx, &state.codes, &Input(&params), id, &desk.staff.user_id).await?;
    tx.commit().await?;
    done(format!("/staff/surveillance/cameras/{id}"), "camera")
}

async fn aim(State(state): State<AppState>, desk: Desk, Path(id): Path<i32>, Form(params): Form<Params>) -> AppResult {
    desk.staff.require(Duty::Surveillance)?;
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    desk.staff.require_at(Duty::Surveillance, &camera_property(&tx, id).await?)?;
    sv::aim(&tx, id, Input(&params).id32("table_id")?).await?;
    tx.commit().await?;
    done(format!("/staff/surveillance/cameras/{id}"), "camera")
}

#[derive(Template)]
#[template(path = "staff/sv_recordings.html")]
struct RecordingsPage {
    ui: Ui,
    tabs: Vec<Opt>,
    scenes: Grid,
    held: Grid,
    disposals: Grid,
    gaps: Grid,
}

async fn recordings(State(state): State<AppState>, desk: Desk, Query(params): Query<Params>) -> AppResult {
    desk.staff.require(Duty::Surveillance)?;
    let (p, tabs) = property(&state, &desk.staff, &params, false);
    let c = state.pool.get().await?;
    let args: &[&(dyn tokio_postgres::types::ToSql + Sync)] = &[&p];
    let scenes = grid(
        &c,
        "SELECT common.fn_code_name('CAMERA_SCENE', c.scene_code) AS \"장면\", count(DISTINCT c.camera_id) AS \"카메라|num\", min(c.retention_days) AS \"보관 일수|num\", CASE c.scene_code WHEN '04' THEN common.fn_param('CCTV_COUNT_DAYS') WHEN '05' THEN NULL WHEN '06' THEN NULL ELSE common.fn_param('CCTV_OTHER_DAYS') END AS \"법정 최소|num\", min(r.business_date) FILTER (WHERE r.recording_status = '01') AS \"가장 오래된 영상\", round(sum(r.size_gb) / 1024, 1) AS \"용량(TB)\", count(*) FILTER (WHERE r.recording_status = '02') AS \"사건 보존|num\", \
                CASE WHEN min(c.retention_days) >= CASE c.scene_code WHEN '04' THEN common.fn_param('CCTV_COUNT_DAYS') ELSE common.fn_param('CCTV_OTHER_DAYS') END THEN 'good 지킴' ELSE 'bad 모자람' END AS \"보관 기준|tag\" \
           FROM surveillance.camera c JOIN surveillance.recording r USING (camera_id) WHERE c.property_code = $1 GROUP BY c.scene_code ORDER BY c.scene_code",
        args,
    )
    .await?
    .titled("장면별 보관");
    let held = grid(&c, "SELECT '/staff/surveillance/incidents/' || i.incident_id || ' ' || i.incident_no AS \"사건|link\", common.fn_code_name('INCIDENT_STATUS', i.incident_status) AS \"사건 상태\", c.camera_no AS \"카메라\", e.clip_from AS \"시작\", e.clip_to AS \"끝\", e.hold_until AS \"보존 기한\" FROM surveillance.evidence e JOIN surveillance.incident i USING (incident_id) JOIN surveillance.camera c USING (camera_id) WHERE i.property_code = $1 AND e.evidence_status = '01' ORDER BY e.hold_until LIMIT 15", args).await?.titled("보존 기한이 가까운 사건 영상");
    let disposals = grid(&c, "SELECT disposed_date AS \"파기일\", recorded_date AS \"촬영일\", recording_count AS \"건수|num\", size_gb AS \"용량(GB)|num\", disposed_date - recorded_date AS \"보관한 날|num\", disposed_by AS \"처리\" FROM surveillance.recording_disposal WHERE property_code = $1 ORDER BY disposed_date DESC, recorded_date DESC LIMIT 14", args).await?.titled("파기대장");
    let gaps = grid(&c, "SELECT r.business_date AS \"영업일\", '/staff/surveillance/cameras/' || c.camera_id || ' ' || c.camera_no AS \"카메라|link\", common.fn_code_name('CAMERA_SCENE', c.scene_code) AS \"장면\", r.gap_minutes AS \"끊긴 분|num\" FROM surveillance.recording r JOIN surveillance.camera c USING (camera_id) WHERE c.property_code = $1 AND r.gap_minutes >= 20 AND c.scene_code IN ('01','02','03','04') ORDER BY r.business_date DESC, r.gap_minutes DESC LIMIT 14", args).await?.titled("20분 넘게 끊긴 녹화(법정 장면)").or("20분 넘게 끊긴 녹화가 없습니다.");
    render(RecordingsPage { ui: desk.ui.titled("녹화물과 파기"), tabs, scenes, held, disposals, gaps })
}

row_struct! {
    struct Request {
        request_id: i64,
        request_no: String,
        kind: String,
        requester: String,
        purpose: String,
        document_no: Option<String>,
        received: NaiveDate,
        due: NaiveDate,
        camera_no: String,
        from_at: DateTime<Utc>,
        to_at: DateTime<Utc>,
        masking: bool,
        kept: bool,
    }
}

#[derive(Template)]
#[template(path = "staff/sv_requests.html")]
struct RequestsPage {
    ui: Ui,
    property: String,
    tabs: Vec<Opt>,
    open: Vec<Request>,
    history: Grid,
    kinds: Vec<Opt>,
    cameras: Vec<Opt>,
    ways: Vec<Opt>,
}

async fn requests(State(state): State<AppState>, desk: Desk, Query(params): Query<Params>) -> AppResult {
    desk.staff.require(Duty::Surveillance)?;
    let (p, tabs) = property(&state, &desk.staff, &params, false);
    let c = state.pool.get().await?;
    let open = all(
        &c,
        "SELECT r.request_id, r.request_no, common.fn_code_name('REQUESTER_TYPE', r.requester_type) AS kind, r.requester_name AS requester, r.purpose, r.document_no, r.received_date AS received, r.due_date AS due, c.camera_no, r.footage_from AS from_at, r.footage_to AS to_at, r.masking_yn = 'Y' AS masking, \
                EXISTS (SELECT 1 FROM surveillance.recording x WHERE x.camera_id = r.camera_id AND x.business_date = (r.footage_from - interval '6 hours')::date) OR (r.footage_from - interval '6 hours')::date = common.fn_business_date() AS kept FROM surveillance.footage_request r JOIN surveillance.camera c USING (camera_id) WHERE r.property_code = $1 AND r.request_status = '01' ORDER BY r.due_date",
        &[&p],
    )
    .await?;
    let history = grid(&c, "SELECT r.request_no AS \"신청번호\", common.fn_code_name('REQUESTER_TYPE', r.requester_type) AS \"신청자\", r.received_date AS \"접수일\", r.decided_at::date - r.received_date AS \"걸린 날|num\", CASE r.request_status WHEN '02' THEN 'good 제공' ELSE 'off 거절' END AS \"결과|tag\", common.fn_code_name('PROVIDED_TYPE', r.provided_type) AS \"방법\", u.user_name AS \"처리\", r.decision_reason AS \"내용\" FROM surveillance.footage_request r LEFT JOIN common.app_user u ON u.user_id = r.decided_by WHERE r.property_code = $1 AND r.request_status <> '01' ORDER BY r.received_date DESC, r.request_id DESC LIMIT 20", &[&p]).await?.titled("처리한 신청");
    render(RequestsPage {
        cameras: cameras(&c, &p, None).await?,
        kinds: state.codes.options("REQUESTER_TYPE", "01"),
        ways: state.codes.options("PROVIDED_TYPE", "01"),
        ui: desk.ui.titled("영상 신청"),
        property: p,
        tabs,
        open,
        history,
    })
}

async fn receive(State(state): State<AppState>, desk: Desk, Form(params): Form<Params>) -> AppResult {
    let input = Input(&params);
    let p = input.text("p", "사업장", 3)?;
    desk.staff.require_at(Duty::Surveillance, &p)?;
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    sv::receive_request(&tx, &state.codes, &input, &p).await?;
    tx.commit().await?;
    done(format!("/staff/surveillance/requests?p={p}"), "saved")
}

async fn decide(
    State(state): State<AppState>,
    desk: Desk,
    Path(id): Path<i64>,
    ClientIp(ip): ClientIp,
    Form(params): Form<Params>,
) -> AppResult {
    desk.staff.require(Duty::Surveillance)?;
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    let p: String = value_opt::<String>(&tx, "SELECT property_code::text FROM surveillance.footage_request WHERE request_id = $1", &[&id])
        .await?
        .ok_or(AppError::NotFound)?;
    desk.staff.require_at(Duty::Surveillance, &p)?;
    let given = sv::decide_request(&tx, &state.codes, &Input(&params), id, &desk.staff.user_id).await?;
    tx.commit().await?;
    drop(c);
    if given {
        log_access(&state, &desk.staff, Look { customer_id: None, kind: "04", purpose: "05", menu: "surveillance" }, ip).await?;
    }
    done(format!("/staff/surveillance/requests?p={p}"), "footage")
}

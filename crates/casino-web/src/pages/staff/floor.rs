//! 플로어 배치도, 테이블 상세, 칩스전표

use askama::Template;
use axum::extract::{Path, Query, State};
use axum::{Form, Router, routing};

use super::{colleagues, done, property};
use crate::AppState;
use crate::auth::Duty;
use crate::chart::{Chart, signed_columns};
use crate::db::{all, begin, opt};
use crate::domain::{Input, Params, casino};
use crate::error::{AppError, AppResult};
use crate::floor;
use crate::grid::{Grid, grid};
use crate::row_struct;
use crate::view::{Desk, Opt, Ui, filters, render};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/staff/floor", routing::get(show))
        .route("/staff/tables/{id}", routing::get(table))
        .route("/staff/tables/{id}/slips", routing::post(issue))
        .route("/staff/slips/{id}/void", routing::post(void))
}

#[derive(Template)]
#[template(path = "staff/floor.html")]
struct Page {
    ui: Ui,
    tabs: Vec<Opt>,
    plan: String,
    tables: Grid,
    machines: Grid,
}

async fn show(State(state): State<AppState>, desk: Desk, Query(params): Query<Params>) -> AppResult {
    desk.staff.require(Duty::Tables)?;
    let (p, tabs) = property(&state, &desk.staff, &params, false);
    let c = state.pool.get().await?;
    let plan = floor::draw(&floor::load(&c, &p).await?, false);
    let tables = grid(
        &c,
        "SELECT '/staff/tables/' || d.table_id || ' ' || t.table_no AS \"테이블|link\", g.game_name AS \"게임\", common.fn_code_name('TABLE_ZONE', t.zone_code) AS \"구역\", to_char(t.min_bet, 'FM999,999,999') || '~' || to_char(t.max_bet, 'FM999,999,999,999') AS \"베팅 한도(원)|nowrap\", \
                d.opening_amount AS \"개시칩스|won\", d.fill_amount AS \"필|won\", d.credit_amount AS \"회수|won\", COALESCE(s.cash, 0) AS \"기록 드롭|won\", COALESCE(s.players, 0) AS \"고객|num\", \
                CASE d.day_status WHEN '01' THEN 'good ' WHEN '04' THEN 'off ' ELSE 'warn ' END || common.fn_code_name('TABLE_DAY_STATUS', d.day_status) AS \"상태|tag\" \
           FROM casino.table_day d JOIN casino.gaming_table t USING (table_id) JOIN casino.game g USING (game_code) \
           LEFT JOIN (SELECT table_id, sum(cash_in) AS cash, count(DISTINCT customer_id) AS players FROM casino.play_session WHERE business_date = common.fn_business_date() AND table_id IS NOT NULL GROUP BY 1) s USING (table_id) \
          WHERE d.property_code = $1 AND d.business_date = common.fn_business_date() ORDER BY t.zone_code DESC, t.table_no",
        &[&p],
    )
    .await?
    .titled("오늘 테이블");
    let machines = grid(
        &c,
        "SELECT v.machine_no AS \"머신\", v.game_name AS \"게임\", v.model_name AS \"모델\", v.theo_payout_rate AS \"이론배당률|pct\", v.actual_payout_rate AS \"최근 1년 실제|pct\", v.deviation AS \"차이(%p)\", \
                CASE WHEN v.must_report THEN 'bad 5%p 넘게 다름' ELSE 'good 정상' END AS \"판정|tag\", v.inspection_valid_until AS \"검사 유효일\", COALESCE(s.coin_in, 0) AS \"오늘 베팅액|won\" \
           FROM casino.v_machine_payout v LEFT JOIN (SELECT machine_id, sum(turnover) AS coin_in FROM casino.play_session WHERE business_date = common.fn_business_date() AND machine_id IS NOT NULL GROUP BY 1) s USING (machine_id) WHERE v.property_code = $1 ORDER BY v.must_report DESC, v.machine_no LIMIT 60",
        &[&p],
    )
    .await?
    .titled("머신 배당률");
    render(Page { ui: desk.ui.titled("플로어와 전표"), tabs, plan, tables, machines })
}

row_struct! {
    struct Table {
        table_id: i32,
        table_no: String,
        property_code: String,
        property_name: String,
        game_name: String,
        zone_name: String,
        min_bet: i64,
        max_bet: i64,
        standard_float: i64,
        opening: i64,
        fill: i64,
        credit: i64,
        cash: i64,
        day_status: String,
        status_name: String,
        camera: Option<String>,
        expected_hold: f64,
    }
}

#[derive(Template)]
#[template(path = "staff/table.html")]
struct TablePage {
    ui: Ui,
    t: Table,
    slips: Vec<Slip>,
    kinds: Vec<Opt>,
    cages: Vec<Opt>,
    trend: Chart,
    issuer: bool,
    voider: bool,
}

row_struct! {
    struct Slip {
        slip_id: i64,
        slip_no: String,
        kind: String,
        amount: i64,
        issued_at: chrono::DateTime<chrono::Utc>,
        dealer: String,
        supervisor: String,
        cage: String,
        void: bool,
        void_reason: Option<String>,
    }
}

row_struct! {
    struct DayWin {
        day: String,
        win: i64,
    }
}

async fn table(State(state): State<AppState>, desk: Desk, Path(id): Path<i32>) -> AppResult {
    desk.staff.require(Duty::Tables)?;
    let c = state.pool.get().await?;
    let t: Table = opt(
        &c,
        "SELECT t.table_id, t.table_no, t.property_code::text AS property_code, p.short_name AS property_name, g.game_name, common.fn_code_name('TABLE_ZONE', t.zone_code) AS zone_name, t.min_bet::bigint AS min_bet, t.max_bet::bigint AS max_bet, t.standard_float::bigint AS standard_float, \
                COALESCE(d.opening_amount, 0)::bigint AS opening, COALESCE(d.fill_amount, 0)::bigint AS fill, COALESCE(d.credit_amount, 0)::bigint AS credit, \
                COALESCE((SELECT sum(cash_in) FROM casino.play_session s WHERE s.table_id = t.table_id AND s.business_date = common.fn_business_date()), 0)::bigint AS cash, COALESCE(d.day_status, '04') AS day_status, common.fn_code_name('TABLE_DAY_STATUS', COALESCE(d.day_status, '04')) AS status_name, \
                (SELECT string_agg(k.camera_no || CASE WHEN k.camera_status = '01' THEN '' ELSE '(장애)' END, ', ' ORDER BY x.primary_yn DESC, k.camera_no) FROM surveillance.camera_target x JOIN surveillance.camera k USING (camera_id) WHERE x.table_id = t.table_id) AS camera, (100 * g.expected_hold)::float8 AS expected_hold \
           FROM casino.gaming_table t JOIN casino.game g USING (game_code) JOIN resort.property p USING (property_code) LEFT JOIN casino.table_day d ON d.table_id = t.table_id AND d.business_date = common.fn_business_date() WHERE t.table_id = $1",
        &[&id],
    )
    .await?
    .ok_or(AppError::NotFound)?;
    desk.staff.require_at(Duty::Tables, &t.property_code)?;
    let slips: Vec<Slip> = all(
        &c,
        "SELECT s.slip_id, s.slip_no, common.fn_code_name('SLIP_TYPE', s.slip_type) AS kind, s.amount::bigint AS amount, s.issued_at, s.dealer_name AS dealer, a.user_name AS supervisor, b.user_name AS cage, s.slip_status = '02' AS void, s.void_reason \
           FROM casino.chip_slip s JOIN common.app_user a ON a.user_id = s.supervisor_user_id JOIN common.app_user b ON b.user_id = s.cage_user_id WHERE s.table_id = $1 AND s.business_date = common.fn_business_date() ORDER BY s.issued_at DESC, s.slip_id DESC",
        &[&id],
    )
    .await?;
    let days: Vec<DayWin> = all(
        &c,
        "SELECT to_char(business_date, 'FMMM.DD') AS day, round(win_amount / 10000)::bigint AS win FROM casino.table_day WHERE table_id = $1 AND business_date >= common.fn_business_date() - 30 AND day_status = '04' ORDER BY business_date",
        &[&id],
    )
    .await?;
    let trend = signed_columns(
        900.0,
        &days.iter().map(|d| d.day.clone()).collect::<Vec<_>>(),
        &days.iter().map(|d| d.win).collect::<Vec<_>>(),
        "날짜",
        "매출",
        "만원",
    );
    let open = t.day_status == "01";
    render(TablePage {
        cages: colleagues(&c, "CAGE", &t.property_code, "").await?,
        kinds: state.codes.options("SLIP_TYPE", "01"),
        issuer: open && desk.staff.can(Duty::CloseTables),
        voider: open && desk.staff.can(Duty::CloseConfirm),
        ui: desk.ui.titled(t.table_no.clone()),
        t,
        slips,
        trend,
    })
}

async fn issue(State(state): State<AppState>, desk: Desk, Path(id): Path<i32>, Form(params): Form<Params>) -> AppResult {
    desk.staff.require(Duty::CloseTables)?;
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    let p = table_property(&tx, id).await?;
    desk.staff.require_at(Duty::CloseTables, &p)?;
    casino::issue_slip(&tx, &state.codes, &Input(&params), id, &p, &desk.staff.user_id).await?;
    tx.commit().await?;
    done(format!("/staff/tables/{id}"), "slip")
}

pub(super) async fn table_property(c: &impl deadpool_postgres::GenericClient, id: i32) -> AppResult<String> {
    crate::db::value_opt::<String>(c, "SELECT property_code::text FROM casino.gaming_table WHERE table_id = $1", &[&id])
        .await?
        .ok_or(AppError::NotFound)
}

async fn void(State(state): State<AppState>, desk: Desk, Path(id): Path<i64>, Form(params): Form<Params>) -> AppResult {
    desk.staff.require(Duty::CloseConfirm)?;
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    let p = crate::db::value_opt::<String>(
        &tx,
        "SELECT property_code::text FROM casino.chip_slip WHERE slip_id = $1 AND business_date = common.fn_business_date()",
        &[&id],
    )
    .await?
    .ok_or(AppError::NotFound)?;
    desk.staff.require_at(Duty::CloseConfirm, &p)?;
    let table = casino::void_slip(&tx, &Input(&params), id, &p, &desk.staff.user_id).await?;
    tx.commit().await?;
    done(format!("/staff/tables/{table}"), "voided")
}

//! 카지노 마감 입력 화면

use askama::Template;
use axum::extract::{Path, Query, State};
use axum::{Form, Router, routing};
use chrono::NaiveDate;

use super::{colleagues, done, floor::table_property};
use crate::AppState;
use crate::auth::Duty;
use crate::db::{all, begin};
use crate::domain::casino_close::{self as close, Box, CagePosition, Face, Progress, Tray};
use crate::domain::{Input, Params, today};
use crate::error::{AppError, AppResult};
use crate::grid::{Grid, grid};
use crate::row_struct;
use crate::view::{Desk, Opt, Ui, filters, render};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/staff/casino-close", routing::get(list))
        .route("/staff/casino-close/{p}", routing::get(show))
        .route("/staff/casino-close/{p}/end", routing::post(end))
        .route("/staff/casino-close/{p}/fill", routing::post(fill))
        .route("/staff/casino-close/{p}/confirm", routing::post(confirm))
        .route("/staff/casino-close/{p}/tables", routing::get(tables))
        .route("/staff/casino-close/{p}/tables/{id}", routing::get(tray).post(save_tray))
        .route("/staff/casino-close/{p}/count/{kind}", routing::get(count).post(save_count))
        .route("/staff/casino-close/{p}/cage", routing::get(cage).post(save_cage))
        .route("/staff/casino-close/{p}/variances", routing::get(variances))
        .route("/staff/casino-close/{p}/variances/{id}", routing::post(explain))
        .route("/staff/casino-close/{p}/{date}", routing::get(report))
}

/// 마감 화면에 들어올 수 있는지. 단계마다 하는 사람이 달라 보는 권한은 네 업무 가운데 하나면 된다
fn enter(desk: &Desk, property: &str) -> AppResult<()> {
    if !desk.staff.can_close() {
        return Err(AppError::Forbidden);
    }
    if desk.staff.at(property) { Ok(()) } else { Err(AppError::NotFound) }
}

#[derive(Template)]
#[template(path = "staff/casino_close.html")]
struct ListPage {
    ui: Ui,
    list: Vec<Progress>,
    history: Grid,
}

async fn list(State(state): State<AppState>, desk: Desk) -> AppResult {
    if !desk.staff.can_close() {
        return Err(AppError::Forbidden);
    }
    let c = state.pool.get().await?;
    let list: Vec<Progress> = close::today_progress(&c).await?.into_iter().filter(|p| desk.staff.at(&p.property_code)).collect();
    let history = grid(
        &c,
        "SELECT '/staff/casino-close/' || d.property_code || '/' || d.business_date || ' ' || to_char(d.business_date, 'YYYY.MM.DD') AS \"영업일|link\", p.short_name AS \"사업장\", d.visitor_count AS \"입장객|num\", d.table_drop + d.booth_drop AS \"드롭|won\", d.table_win AS \"테이블매출|won\", \
                round(100 * d.table_win / nullif(d.table_drop + d.booth_drop, 0), 1) AS \"홀드율|pct\", d.machine_win AS \"머신매출|won\", d.total_win AS \"총매출액|won\", u.user_name AS \"확정\" \
           FROM casino.casino_day d JOIN resort.property p USING (property_code) LEFT JOIN common.app_user u ON u.user_id = d.confirmed_by \
          WHERE d.close_status = '03' AND d.business_date >= common.fn_business_date() - 14 AND ($1::text IS NULL OR d.property_code = $1) ORDER BY d.business_date DESC, p.sort_order",
        &[&desk.staff.property_code],
    )
    .await?
    .titled("지난 마감");
    render(ListPage { ui: desk.ui.titled("카지노 마감"), list, history })
}

#[derive(Template)]
#[template(path = "staff/casino_close_steps.html")]
struct StepsPage {
    ui: Ui,
    p: Progress,
    counts: Grid,
    may_tables: bool,
    may_count: bool,
    may_cage: bool,
    may_confirm: bool,
    counted_myself: bool,
}

async fn load(state: &AppState, property: &str) -> AppResult<Progress> {
    let c = state.pool.get().await?;
    let day = today(&c).await?;
    close::progress(&c, property, day).await?.ok_or(AppError::NotFound)
}

async fn show(State(state): State<AppState>, desk: Desk, Path(p): Path<String>) -> AppResult {
    enter(&desk, &p)?;
    let progress = load(&state, &p).await?;
    let c = state.pool.get().await?;
    let counts = grid(
        &c,
        "SELECT common.fn_code_name('COUNT_TYPE', s.count_type) AS \"계수\", a.user_name AS \"계산\", b.user_name AS \"집계표\", d.user_name AS \"감독\", k.user_name AS \"분리 열쇠\", s.expected_amount AS \"예상|won\", s.counted_amount AS \"실제|won\", s.counted_amount - s.expected_amount AS \"차이|won\" \
           FROM casino.count_session s JOIN common.app_user a ON a.user_id = s.counter_user_id JOIN common.app_user b ON b.user_id = s.recorder_user_id JOIN common.app_user d ON d.user_id = s.supervisor_user_id JOIN common.app_user k ON k.user_id = s.removal_key_user_id \
          WHERE s.property_code = $1 AND s.business_date = common.fn_business_date() ORDER BY s.count_type",
        &[&p],
    )
    .await?
    .titled("계수 집계표")
    .or("아직 계수하지 않았습니다.");
    let s = &desk.staff;
    let counted_myself = close::counted_by(&c, &p, &s.user_id).await?;
    render(StepsPage {
        counted_myself,
        may_tables: s.can(Duty::CloseTables),
        may_count: s.can(Duty::Count),
        may_cage: s.can(Duty::Cage),
        may_confirm: s.can(Duty::CloseConfirm),
        ui: desk.ui.titled(format!("{} 카지노 마감", progress.property_name)),
        p: progress,
        counts,
    })
}

async fn end(State(state): State<AppState>, desk: Desk, Path(p): Path<String>) -> AppResult {
    desk.staff.require_at(Duty::CloseConfirm, &p)?;
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    close::end_play(&tx, &p).await?;
    tx.commit().await?;
    done(format!("/staff/casino-close/{p}"), "playended")
}

async fn fill(State(state): State<AppState>, desk: Desk, Path(p): Path<String>) -> AppResult {
    desk.staff.require_at(Duty::CloseConfirm, &p)?;
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    close::fill_rest(&tx, &p).await?;
    tx.commit().await?;
    done(format!("/staff/casino-close/{p}"), "filled")
}

async fn confirm(State(state): State<AppState>, desk: Desk, Path(p): Path<String>) -> AppResult {
    desk.staff.require_at(Duty::CloseConfirm, &p)?;
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    close::confirm(&tx, &p, &desk.staff.user_id).await?;
    let day = today(&tx).await?;
    tx.commit().await?;
    *state.stats.lock().await = None;
    done(format!("/staff/casino-close/{p}/{day}"), "confirmed")
}

#[derive(Template)]
#[template(path = "staff/casino_close_tables.html")]
struct TablesPage {
    ui: Ui,
    p: Progress,
    grid: Grid,
}

async fn tables(State(state): State<AppState>, desk: Desk, Path(p): Path<String>) -> AppResult {
    enter(&desk, &p)?;
    let progress = load(&state, &p).await?;
    let c = state.pool.get().await?;
    let link = if desk.staff.can(Duty::CloseTables) && (2..=3).contains(&progress.step()) {
        "'/staff/casino-close/' || d.property_code || '/tables/' || d.table_id"
    } else {
        "'/staff/casino-close/' || d.property_code || '#tables'"
    };
    let list = grid(
        &c,
        &format!(
            "SELECT {link} || ' ' || t.table_no AS \"테이블|link\", g.game_name AS \"게임\", d.opening_amount AS \"개시|won\", d.fill_amount AS \"필|won\", d.credit_amount AS \"회수|won\", d.closing_amount AS \"마감칩스|won\", d.drop_amount AS \"드롭|won\", d.win_amount AS \"매출|won\", \
                    CASE d.day_status WHEN '01' THEN 'warn ' ELSE 'good ' END || common.fn_code_name('TABLE_DAY_STATUS', d.day_status) AS \"상태|tag\", u.user_name AS \"센 사람\" \
               FROM casino.table_day d JOIN casino.gaming_table t USING (table_id) JOIN casino.game g USING (game_code) LEFT JOIN common.app_user u ON u.user_id = d.closed_by WHERE d.property_code = $1 AND d.business_date = common.fn_business_date() ORDER BY d.day_status, t.table_no"
        ),
        &[&p],
    )
    .await?;
    render(TablesPage { ui: desk.ui.titled("테이블 칩스 마감"), p: progress, grid: list })
}

#[derive(Template)]
#[template(path = "staff/casino_close_tray.html")]
struct TrayPage {
    ui: Ui,
    t: Tray,
    faces: Vec<Face>,
    filled: bool,
}

async fn tray(State(state): State<AppState>, desk: Desk, Path((p, id)): Path<(String, i32)>, Query(params): Query<Params>) -> AppResult {
    desk.staff.require_at(Duty::CloseTables, &p)?;
    let c = state.pool.get().await?;
    let t = close::tray(&c, id).await?.filter(|t| t.property_code == p).ok_or(AppError::NotFound)?;
    // 처음에는 빈 칸을 보여 준다. 예상 금액을 알려 주지 않는 것이 규칙이고, 모의 값은 눌렀을 때만 채운다
    let filled = params.contains_key("sample");
    let amount = if filled { Some(t.theory.max(0) / 10_000 * 10_000) } else { t.closing };
    let faces = close::chip_faces(&c, amount).await?;
    render(TrayPage { ui: desk.ui.titled(format!("{} 칩스 마감", t.table_no)), t, faces, filled })
}

async fn save_tray(State(state): State<AppState>, desk: Desk, Path((p, id)): Path<(String, i32)>, Form(params): Form<Params>) -> AppResult {
    desk.staff.require_at(Duty::CloseTables, &p)?;
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    if table_property(&tx, id).await? != p {
        return Err(AppError::NotFound);
    }
    close::close_tray(&tx, &Input(&params), id, &p, &desk.staff.user_id).await?;
    tx.commit().await?;
    done(format!("/staff/casino-close/{p}/tables"), "traycounted")
}

#[derive(Template)]
#[template(path = "staff/casino_close_count.html")]
struct CountPage {
    ui: Ui,
    p: Progress,
    kind: String,
    title: &'static str,
    boxes: Vec<Box>,
    counters: Vec<Opt>,
    recorders: Vec<Opt>,
    supervisors: Vec<Opt>,
    keys: Vec<Opt>,
    filled: bool,
}

impl CountPage {
    fn value(&self, b: &Box) -> String {
        if self.filled { b.expected.to_string() } else { b.counted.map_or_else(String::new, |n| n.to_string()) }
    }
}

/// 주소의 이름과 COUNT_TYPE 코드
fn count_kind(name: &str) -> AppResult<(&'static str, &'static str)> {
    match name {
        "tables" => Ok(("01", "드롭박스 계수")),
        "machines" => Ok(("02", "머신 현금함 계수")),
        _ => Err(AppError::NotFound),
    }
}

async fn count(
    State(state): State<AppState>,
    desk: Desk,
    Path((p, kind)): Path<(String, String)>,
    Query(params): Query<Params>,
) -> AppResult {
    desk.staff.require_at(Duty::Count, &p)?;
    let (code, title) = count_kind(&kind)?;
    let progress = load(&state, &p).await?;
    let c = state.pool.get().await?;
    let mut staff = colleagues(&c, "COUNT", &p, &desk.staff.user_id).await?;
    // 세 사람을 서로 다르게 골라 둔다. 로그인한 사람이 계산을 맡고, 경영진이 들어왔으면 맨 앞 사람이 맡는다
    if !staff.iter().any(|o| o.selected)
        && let Some(first) = staff.first_mut()
    {
        first.selected = true;
    }
    let pick = |skip: usize| {
        let mut others: Vec<Opt> = staff.clone();
        let chosen = staff.iter().filter(|o| !o.selected).nth(skip).map(|o| o.value.clone());
        for o in &mut others {
            o.selected = Some(&o.value) == chosen.as_ref();
        }
        others
    };
    render(CountPage {
        boxes: close::boxes(&c, &p, code).await?,
        recorders: pick(0),
        supervisors: pick(1),
        counters: staff.clone(),
        keys: colleagues(&c, "CASINO_MANAGER", &p, "").await?,
        filled: params.contains_key("sample"),
        ui: desk.ui.titled(title),
        p: progress,
        kind,
        title,
    })
}

async fn save_count(
    State(state): State<AppState>,
    desk: Desk,
    Path((p, kind)): Path<(String, String)>,
    Form(params): Form<Params>,
) -> AppResult {
    desk.staff.require_at(Duty::Count, &p)?;
    let (code, _) = count_kind(&kind)?;
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    close::save_count(&tx, &Input(&params), &p, code).await?;
    tx.commit().await?;
    done(format!("/staff/casino-close/{p}"), "counted")
}

#[derive(Template)]
#[template(path = "staff/casino_close_cage.html")]
struct CagePage {
    ui: Ui,
    p: Progress,
    position: CagePosition,
    cash: Vec<Face>,
    chips: Vec<Face>,
    verifiers: Vec<Opt>,
    filled: bool,
}

async fn cage(State(state): State<AppState>, desk: Desk, Path(p): Path<String>, Query(params): Query<Params>) -> AppResult {
    desk.staff.require_at(Duty::Cage, &p)?;
    let progress = load(&state, &p).await?;
    let c = state.pool.get().await?;
    let position = close::cage_position(&c, &p).await?;
    let filled = params.contains_key("sample");
    let (cash, chips) =
        if filled { (Some(position.expected_cash), Some(position.expected_chip)) } else { (position.counted_cash, position.counted_chip) };
    let mut verifiers = colleagues(&c, "CASINO_MANAGER", &p, "").await?;
    verifiers.extend(colleagues(&c, "CAGE", &p, "").await?.into_iter().filter(|o| o.value != desk.staff.user_id));
    render(CagePage {
        cash: close::cash_faces(&c, cash).await?,
        chips: close::chip_faces(&c, chips).await?,
        ui: desk.ui.titled("케이지 실사"),
        p: progress,
        position,
        verifiers,
        filled,
    })
}

async fn save_cage(State(state): State<AppState>, desk: Desk, Path(p): Path<String>, Form(params): Form<Params>) -> AppResult {
    desk.staff.require_at(Duty::Cage, &p)?;
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    close::save_cage(&tx, &Input(&params), &p, &desk.staff.user_id).await?;
    tx.commit().await?;
    done(format!("/staff/casino-close/{p}"), "cagecounted")
}

row_struct! {
    struct Variance {
        variance_id: i64,
        type_name: String,
        unit: String,
        expected: i64,
        actual: i64,
        diff: i64,
        reason: Option<String>,
        reason_name: Option<String>,
        note: Option<String>,
        status_name: String,
    }
}

#[derive(Template)]
#[template(path = "staff/casino_close_variances.html")]
struct VariancesPage {
    ui: Ui,
    p: Progress,
    list: Vec<Variance>,
    reasons: Vec<Opt>,
    limit: i64,
    may_explain: bool,
}

async fn variances(State(state): State<AppState>, desk: Desk, Path(p): Path<String>) -> AppResult {
    enter(&desk, &p)?;
    let progress = load(&state, &p).await?;
    let c = state.pool.get().await?;
    let list = all(
        &c,
        "SELECT v.variance_id, common.fn_code_name('VARIANCE_TYPE', v.variance_type) AS type_name, COALESCE(t.table_no, m.machine_no, '케이지') AS unit, v.expected_amount::bigint AS expected, v.actual_amount::bigint AS actual, v.diff_amount::bigint AS diff, v.reason_code AS reason, common.fn_code_name('VARIANCE_REASON', v.reason_code) AS reason_name, v.explanation AS note, common.fn_code_name('VARIANCE_STATUS', v.variance_status) AS status_name \
           FROM casino.variance v LEFT JOIN casino.gaming_table t USING (table_id) LEFT JOIN casino.gaming_machine m USING (machine_id) WHERE v.property_code = $1 AND v.business_date = common.fn_business_date() AND v.diff_amount <> 0 ORDER BY v.variance_type, v.variance_id",
        &[&p],
    )
    .await?;
    render(VariancesPage {
        list,
        reasons: state.codes.options("VARIANCE_REASON", ""),
        limit: crate::domain::param(&c, "VARIANCE_ALERT").await? as i64,
        may_explain: desk.staff.can(Duty::CloseConfirm) && progress.step() < 8,
        ui: desk.ui.titled("마감 차이"),
        p: progress,
    })
}

async fn explain(State(state): State<AppState>, desk: Desk, Path((p, id)): Path<(String, i64)>, Form(params): Form<Params>) -> AppResult {
    desk.staff.require_at(Duty::CloseConfirm, &p)?;
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    close::explain(&tx, &state.codes, &Input(&params), id, &p, &desk.staff.user_id).await?;
    tx.commit().await?;
    done(format!("/staff/casino-close/{p}/variances"), "explained")
}

#[derive(Template)]
#[template(path = "staff/casino_close_report.html")]
struct ReportPage {
    ui: Ui,
    p: Progress,
    date: NaiveDate,
    summary: Grid,
    chips: Grid,
    tables: Grid,
    machines: Grid,
    counts: Grid,
    cage: Grid,
    variances: Grid,
}

/// 확정한 하루의 마감 보고서. 영업준칙의 일일 매출 집계와 같은 내용을 담는다
async fn report(State(state): State<AppState>, desk: Desk, Path((p, date)): Path<(String, NaiveDate)>) -> AppResult {
    enter(&desk, &p)?;
    let c = state.pool.get().await?;
    let progress = close::progress(&c, &p, date).await?.filter(|x| x.step() == 8).ok_or(AppError::NotFound)?;
    let args: &[&(dyn tokio_postgres::types::ToSql + Sync)] = &[&p, &date];
    let summary = grid(&c, "SELECT visitor_count AS \"입장객|num\", denied_count AS \"거절|num\", table_count AS \"가동 테이블|num\", machine_count AS \"가동 머신|num\", table_drop AS \"테이블 드롭|won\", booth_drop AS \"칩스 판매|won\", table_win AS \"테이블매출|won\", machine_win AS \"머신매출|won\", total_win AS \"총매출액|won\" FROM casino.casino_day WHERE property_code = $1 AND business_date = $2", args).await?.titled("매출");
    let chips = grid(&c, "SELECT chip_stock AS \"회사 보유 총액|won\", cage_chip AS \"케이지|won\", table_chip AS \"테이블|won\", outstanding_chip AS \"고객 보유|won\" FROM casino.v_chip_position WHERE property_code = $1 AND business_date = $2", args).await?.titled("칩스 총량");
    let tables = grid(&c, "SELECT table_no AS \"테이블\", game_name AS \"게임\", opening_amount AS \"개시|won\", fill_amount AS \"필|won\", credit_amount AS \"회수|won\", closing_amount AS \"마감|won\", drop_amount AS \"드롭|won\", win_amount AS \"매출|won\", hold_rate AS \"홀드율|pct\" FROM casino.v_table_day WHERE property_code = $1 AND business_date = $2 AND (drop_amount > 0 OR win_amount <> 0) ORDER BY table_no", args).await?.titled("테이블별");
    let machines = grid(&c, "SELECT g.game_name AS \"게임\", count(*) AS \"대수|num\", sum(d.coin_in) AS \"총베팅액|won\", sum(d.coin_out) AS \"총당첨액|won\", sum(d.bill_in) AS \"투입 지폐|won\", sum(d.ticket_out - d.ticket_in) AS \"순발권|won\", sum(d.handpay) AS \"잭팟|won\", sum(d.win_amount) AS \"매출|won\" FROM casino.machine_day d JOIN casino.gaming_machine m USING (machine_id) JOIN casino.game g USING (game_code) WHERE d.property_code = $1 AND d.business_date = $2 GROUP BY g.game_code, g.game_name ORDER BY g.game_code", args).await?.titled("머신");
    let counts = grid(&c, "SELECT common.fn_code_name('COUNT_TYPE', s.count_type) AS \"계수\", s.started_at AS \"시작\", s.ended_at AS \"끝\", a.user_name AS \"계산\", b.user_name AS \"집계표\", d.user_name AS \"감독\", k.user_name AS \"분리 열쇠\", s.expected_amount AS \"예상|won\", s.counted_amount AS \"실제|won\" FROM casino.count_session s JOIN common.app_user a ON a.user_id = s.counter_user_id JOIN common.app_user b ON b.user_id = s.recorder_user_id JOIN common.app_user d ON d.user_id = s.supervisor_user_id JOIN common.app_user k ON k.user_id = s.removal_key_user_id WHERE s.property_code = $1 AND s.business_date = $2 ORDER BY s.count_type", args).await?.titled("계수 집계표");
    let cage = grid(&c, "SELECT opening_cash AS \"개시현금|won\", cash_in AS \"입금|won\", cash_out AS \"출금|won\", count_in AS \"계수실 인계|won\", bank_in - bank_out AS \"은행|won\", expected_cash AS \"예상|won\", counted_cash AS \"실사|won\", counted_cash - expected_cash AS \"과부족|won\", a.user_name AS \"센 사람\", b.user_name AS \"확인\" FROM cage.cage_day d LEFT JOIN common.app_user a ON a.user_id = d.counted_by LEFT JOIN common.app_user b ON b.user_id = d.verified_by WHERE d.property_code = $1 AND d.business_date = $2", args).await?.titled("케이지");
    let variances = grid(&c, "SELECT common.fn_code_name('VARIANCE_TYPE', v.variance_type) AS \"구분\", COALESCE(t.table_no, m.machine_no, '케이지') AS \"자리\", v.diff_amount AS \"차이|won\", common.fn_code_name('VARIANCE_REASON', v.reason_code) AS \"사유\", v.explanation AS \"설명\", common.fn_code_name('VARIANCE_STATUS', v.variance_status) AS \"상태\" FROM casino.variance v LEFT JOIN casino.gaming_table t USING (table_id) LEFT JOIN casino.gaming_machine m USING (machine_id) WHERE v.property_code = $1 AND v.business_date = $2 AND v.diff_amount <> 0 ORDER BY v.variance_id", args).await?.titled("마감 차이").or("예상과 실제가 모두 같았습니다.");
    render(ReportPage {
        ui: desk.ui.titled(format!("{} 카지노 마감 보고서", progress.property_name)),
        p: progress,
        date,
        summary,
        chips,
        tables,
        machines,
        counts,
        cage,
        variances,
    })
}

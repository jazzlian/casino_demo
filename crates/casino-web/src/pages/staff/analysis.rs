//! DW 분석과 데이터 품질

use askama::Template;
use axum::extract::{Query, State};
use axum::{Router, routing};

use super::property;
use crate::AppState;
use crate::auth::Duty;
use crate::chart::{Bar, Chart, Series, bars, signed_columns, stacked_columns};
use crate::db::all;
use crate::domain::Params;
use crate::error::AppResult;
use crate::grid::{Grid, grid};
use crate::row_struct;
use crate::view::{Desk, Opt, Ui, filters, render};

pub fn routes() -> Router<AppState> {
    Router::new().route("/staff/analysis", routing::get(show))
}

row_struct! {
    struct Month {
        label: String,
        casino: i64,
        room: i64,
        rest: i64,
    }
}

row_struct! {
    struct Point {
        label: String,
        value: i64,
        note: String,
    }
}

#[derive(Template)]
#[template(path = "staff/analysis.html")]
struct Page {
    ui: Ui,
    tabs: Vec<Opt>,
    monthly: Chart,
    daily: Chart,
    nations: Chart,
    hours: Chart,
    games: Grid,
    luck: Grid,
    targets: Grid,
    quality: Grid,
}

fn names(list: &[Point]) -> Vec<String> {
    list.iter().map(|p| p.label.clone()).collect()
}

async fn show(State(state): State<AppState>, desk: Desk, Query(params): Query<Params>) -> AppResult {
    desk.staff.require(Duty::Analysis)?;
    let (p, tabs) = property(&state, &desk.staff, &params, false);
    let c = state.pool.get().await?;
    let args: &[&(dyn tokio_postgres::types::ToSql + Sync)] = &[&p];
    let months: Vec<Month> = all(
        &c,
        "SELECT to_char(month_start, 'YY.MM') AS label, COALESCE(round(sum(gross_amount) FILTER (WHERE revenue_type IN ('01','02')) / 1e6), 0)::bigint AS casino, COALESCE(round(sum(gross_amount) FILTER (WHERE revenue_type = '03') / 1e6), 0)::bigint AS room, COALESCE(round(sum(gross_amount) FILTER (WHERE revenue_type IN ('04','05')) / 1e6), 0)::bigint AS rest \
           FROM dw.mv_revenue_month WHERE property_code = $1 AND month_start >= date_trunc('month', common.fn_business_date()) - interval '12 months' GROUP BY month_start ORDER BY month_start",
        args,
    )
    .await?;
    let labels: Vec<String> = months.iter().map(|m| m.label.clone()).collect();
    let pick = |f: fn(&Month) -> i64| months.iter().map(|m| f(m).max(0)).collect::<Vec<_>>();
    let monthly = stacked_columns(
        1100.0,
        &labels,
        &[
            Series { name: "카지노", class: "s1", values: pick(|m| m.casino) },
            Series { name: "객실", class: "s2", values: pick(|m| m.room) },
            Series { name: "식음·부대", class: "s3", values: pick(|m| m.rest) },
        ],
        "백만원",
    );
    let wins: Vec<Point> = all(&c, "SELECT to_char(business_date, 'FMMM.DD') AS label, round(total_win / 10000)::bigint AS value, '' AS note FROM casino.casino_day WHERE property_code = $1 AND close_status = '03' AND business_date >= common.fn_business_date() - 45 ORDER BY business_date", args).await?;
    let daily = signed_columns(1100.0, &names(&wins), &wins.iter().map(|w| w.value).collect::<Vec<_>>(), "날짜", "카지노 매출", "만원");
    let nations: Vec<Point> = all(
        &c,
        "SELECT c.country_name AS label, sum(f.visit_count)::bigint AS value, '방문당 매출 ' || to_char(round(sum(f.win_amount) / sum(f.visit_count)), 'FM999,999,999') || '원' AS note FROM dw.fact_visit_day f JOIN common.country c ON c.country_code = f.nationality_code WHERE f.property_code = $1 AND f.date_key > common.fn_business_date() - 90 GROUP BY c.country_name ORDER BY 2 DESC LIMIT 8",
        args,
    )
    .await?;
    let hours: Vec<Point> = all(
        &c,
        "SELECT h || '시' AS label, count(a.admission_id)::bigint AS value, '' AS note FROM generate_series(0, 23) h LEFT JOIN casino.admission a ON extract(hour FROM a.admitted_at) = h AND a.property_code = $1 AND a.business_date BETWEEN common.fn_business_date() - 30 AND common.fn_business_date() - 1 AND a.decision = '01' GROUP BY h ORDER BY (h + 18) % 24",
        args,
    )
    .await?;
    let games = grid(&c, "SELECT g.game_name AS \"게임\", sum(f.drop_amount) AS \"드롭|won\", sum(f.win_amount) AS \"매출|won\", round(100 * sum(f.win_amount) / nullif(sum(f.drop_amount), 0), 1) AS \"실제 홀드율|pct\", round(100 * g.expected_hold, 1) AS \"기준|pct\", sum(f.session_count) AS \"게임 수|num\" FROM dw.fact_casino_day f JOIN dw.dim_game g USING (game_code) WHERE f.property_code = $1 AND f.date_key > common.fn_business_date() - 90 GROUP BY g.game_code, g.game_name, g.expected_hold ORDER BY 2 DESC", args).await?.titled("게임별 90일");
    let luck = grid(&c, "SELECT to_char(date_trunc('month', date_key), 'YYYY-MM') AS \"월\", sum(theo_win) AS \"이론매출|won\", sum(win_amount) AS \"실제매출|won\", round(100 * sum(win_amount) / nullif(sum(theo_win), 0), 1) AS \"실제/이론|pct\" FROM dw.fact_casino_day WHERE property_code = $1 GROUP BY 1 ORDER BY 1 DESC LIMIT 6", args).await?.titled("이론매출과 실제매출");
    let targets = grid(
        &c,
        "WITH a AS (SELECT CASE WHEN revenue_type IN ('01','02') THEN 'CASINO_WIN' WHEN revenue_type = '03' THEN 'ROOM_REVENUE' ELSE 'FACILITY_SALES' END AS kpi, sum(gross_amount) AS amt FROM dw.mv_revenue_month WHERE property_code = $1 AND month_start = date_trunc('month', common.fn_business_date()) - interval '1 month' GROUP BY 1 \
                    UNION ALL SELECT 'VISITS', sum(visit_count) FROM dw.fact_visit_day WHERE property_code = $1 AND date_key >= date_trunc('month', common.fn_business_date()) - interval '1 month' AND date_key < date_trunc('month', common.fn_business_date())) \
         SELECT CASE t.kpi_code WHEN 'CASINO_WIN' THEN '카지노 매출' WHEN 'ROOM_REVENUE' THEN '객실 매출' WHEN 'FACILITY_SALES' THEN '식음·부대 매출' ELSE '카지노 입장객' END AS \"지표\", t.target_value AS \"목표|num\", a.amt AS \"실적|num\", round(100 * a.amt / nullif(t.target_value, 0), 1) AS \"달성률|pct\", CASE WHEN a.amt >= t.target_value THEN 'good 달성' WHEN a.amt >= t.target_value * 0.9 THEN 'warn 90% 넘음' ELSE 'bad 미달' END AS \"판정|tag\" \
           FROM resort.kpi_target t JOIN a ON a.kpi = t.kpi_code WHERE t.property_code = $1 AND t.target_month = date_trunc('month', common.fn_business_date()) - interval '1 month' ORDER BY t.kpi_code",
        args,
    )
    .await?
    .titled("지난달 목표 달성");
    let quality = grid(&c, "SELECT check_code AS \"번호\", check_name AS \"점검\", error_count AS \"건수|num\", CASE error_count WHEN 0 THEN 'good 정상' ELSE 'bad 확인' END AS \"결과|tag\" FROM dw.dq_result WHERE check_date = (SELECT max(check_date) FROM dw.dq_result) ORDER BY check_code", &[]).await?.titled("가장 최근 데이터 품질 점검(전 사업장)");
    let to_bars =
        |list: Vec<Point>| list.into_iter().map(|p| Bar { label: p.label, value: p.value, note: p.note, class: "s1" }).collect::<Vec<_>>();
    render(Page {
        ui: desk.ui.titled("분석"),
        tabs,
        monthly,
        daily,
        nations: bars(540.0, &to_bars(nations), ["국적", "입장", "방문당 매출"], "명", None),
        hours: signed_columns(540.0, &names(&hours), &hours.iter().map(|h| h.value).collect::<Vec<_>>(), "시각", "입장", "명"),
        games,
        luck,
        targets,
        quality,
    })
}

//! 회계와 기금

use askama::Template;
use axum::extract::{Query, State};
use axum::{Router, routing};
use chrono::NaiveDate;

use super::property;
use crate::AppState;
use crate::auth::Duty;
use crate::db::value;
use crate::domain::Params;
use crate::error::AppResult;
use crate::grid::{Grid, grid};
use crate::view::{Desk, Opt, Ui, filters, options, render};

pub fn routes() -> Router<AppState> {
    Router::new().route("/staff/finance", routing::get(show)).route("/staff/finance/journal", routing::get(journal))
}

#[derive(Template)]
#[template(path = "staff/finance.html")]
struct Page {
    ui: Ui,
    months: Vec<Opt>,
    pnl: Grid,
    balance: Grid,
    levy: Grid,
    check: Grid,
}

async fn show(State(state): State<AppState>, desk: Desk, Query(params): Query<Params>) -> AppResult {
    desk.staff.require(Duty::Finance)?;
    let c = state.pool.get().await?;
    let list: Vec<String> = value(&c, "SELECT array_agg(to_char(m, 'YYYY-MM') ORDER BY m DESC) FROM generate_series(date_trunc('month', common.fn_business_date() - 1), date_trunc('month', common.fn_business_date() - 1) - interval '17 months', interval '-1 month') m", &[]).await?;
    let month = params.get("month").filter(|m| list.contains(m)).cloned().unwrap_or_else(|| list[0].clone());
    let first = NaiveDate::parse_from_str(&format!("{month}-01"), "%Y-%m-%d")?;
    let pnl = grid(
        &c,
        "SELECT COALESCE(x.name, '합계') AS \"계정\", COALESCE(sum(x.v) FILTER (WHERE x.p = 'ICN'), 0) AS \"인천|won\", COALESCE(sum(x.v) FILTER (WHERE x.p = 'SEL'), 0) AS \"서울|won\", COALESCE(sum(x.v) FILTER (WHERE x.p = 'PUS'), 0) AS \"부산|won\", COALESCE(sum(x.v) FILTER (WHERE x.p = 'CJU'), 0) AS \"제주|won\", sum(x.v) AS \"전체|won\" \
           FROM (SELECT a.account_code AS code, a.account_code || ' ' || a.account_name AS name, j.property_code AS p, j.credit_amount - j.debit_amount AS v FROM accounting.journal_entry j JOIN accounting.gl_account a USING (account_code) WHERE a.account_code >= '4000' AND j.entry_date >= $1 AND j.entry_date < $1::date + interval '1 month') x GROUP BY ROLLUP ((x.code, x.name)) ORDER BY x.code NULLS LAST",
        &[&first],
    )
    .await?
    .titled("손익(수익은 +, 비용은 -)");
    let balance = grid(
        &c,
        "SELECT a.account_code || ' ' || a.account_name AS \"계정\", sum(j.debit_amount - j.credit_amount) AS \"잔액(차변 +)|won\", CASE a.account_code WHEN '1110' THEN '갚지 않은 크레딧' WHEN '1120' THEN '투숙객 미결잔액' WHEN '1130' THEN '입금되지 않은 카드대금' WHEN '2010' THEN '고객이 가진 칩스' WHEN '2020' THEN '쓰지 않은 티켓' WHEN '2050' THEN '쓰지 않은 포인트' ELSE '' END AS \"근거|muted\" \
           FROM accounting.journal_entry j JOIN accounting.gl_account a USING (account_code) WHERE a.account_code < '4000' AND j.entry_date < $1::date + interval '1 month' GROUP BY a.account_code, a.account_name HAVING sum(j.debit_amount - j.credit_amount) <> 0 ORDER BY a.account_code",
        &[&first],
    )
    .await?
    .titled("월말 자산과 부채(2025년 1월부터의 누계)");
    let levy = grid(
        &c,
        "SELECT p.short_name AS \"사업장\", common.fn_code_name('LEVY_TYPE', l.levy_type) AS \"구분\", l.year_revenue AS \"연 누계 매출|won\", l.month_amount AS \"이달 적립|won\", l.year_amount AS \"연 누계 적립|won\", round(100 * l.year_amount / nullif(l.year_revenue, 0), 2) AS \"매출 대비|pct\", \
                (SELECT string_agg(b.legal_basis, ' ') FROM (SELECT DISTINCT legal_basis FROM compliance.levy_bracket b WHERE b.levy_type = l.levy_type) b) AS \"근거|muted\" \
           FROM compliance.levy l JOIN resort.property p USING (property_code) WHERE l.base_month = $1 ORDER BY p.sort_order, l.levy_type",
        &[&first],
    )
    .await?
    .titled("관광진흥개발기금과 개별소비세")
    .or("이 달에는 아직 적립한 금액이 없습니다.");
    let check = grid(
        &c,
        "SELECT to_char(entry_date, 'YYYY.MM.DD') || ' 전표 ' || count(DISTINCT journal_no) || '장' AS \"가장 최근 마감\", sum(debit_amount) AS \"차변|won\", sum(credit_amount) AS \"대변|won\", CASE WHEN sum(debit_amount) = sum(credit_amount) THEN 'good 같음' ELSE 'bad 다름' END AS \"대차|tag\" FROM accounting.journal_entry WHERE entry_date = (SELECT max(entry_date) FROM accounting.journal_entry) GROUP BY entry_date",
        &[],
    )
    .await?;
    render(Page {
        months: options(list.iter().map(|m| (m, m.replace('-', "년 ") + "월")), &month),
        ui: desk.ui.titled("회계와 기금"),
        pnl,
        balance,
        levy,
        check,
    })
}

#[derive(Template)]
#[template(path = "staff/journal.html")]
struct JournalPage {
    ui: Ui,
    tabs: Vec<Opt>,
    property: String,
    date: NaiveDate,
    grid: Grid,
}

async fn journal(State(state): State<AppState>, desk: Desk, Query(params): Query<Params>) -> AppResult {
    desk.staff.require(Duty::Finance)?;
    let (p, tabs) = property(&state, &desk.staff, &params, false);
    let date = params.get("date").and_then(|d| d.parse().ok()).unwrap_or(desk.ui.today - chrono::Days::new(1));
    let c = state.pool.get().await?;
    let list = grid(
        &c,
        "SELECT j.journal_no AS \"전표번호\", j.account_code || ' ' || a.account_name AS \"계정\", j.debit_amount AS \"차변|won\", j.credit_amount AS \"대변|won\", j.description AS \"적요\" FROM accounting.journal_entry j JOIN accounting.gl_account a USING (account_code) WHERE j.entry_date = $1 AND j.property_code = $2 \
         UNION ALL SELECT '합계', NULL, sum(debit_amount), sum(credit_amount), NULL FROM accounting.journal_entry WHERE entry_date = $1 AND property_code = $2 HAVING count(*) > 0 ORDER BY 1, 2",
        &[&date, &p],
    )
    .await?
    .or("전표가 없는 날입니다. 영업일을 마감하면 전표가 생깁니다.");
    render(JournalPage { ui: desk.ui.titled("일계 전표"), tabs, property: p, date, grid: list })
}

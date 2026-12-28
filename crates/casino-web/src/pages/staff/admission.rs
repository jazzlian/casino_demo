//! 카지노 입장 확인과 고객 등록

use askama::Template;
use axum::extract::{Path, Query, State};
use axum::{Form, Router, routing};

use super::{done, property};
use crate::AppState;
use crate::auth::{ClientIp, Duty, Look, log_access};
use crate::db::{all, begin, value};
use crate::domain::casino::{self, Entrant, Verdict};
use crate::domain::{Input, Params, param};
use crate::error::{AppError, AppResult};
use crate::grid::{Grid, grid};
use crate::row_struct;
use crate::view::{Desk, Opt, Ui, filters, render};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/staff/admission", routing::get(list))
        .route("/staff/admission/turn-away", routing::post(turn_away))
        .route("/staff/admission/new", routing::get(form).post(register))
        .route("/staff/admission/{id}", routing::get(show).post(admit))
}

#[derive(Template)]
#[template(path = "staff/admission.html")]
struct ListPage {
    ui: Ui,
    property: String,
    tabs: Vec<Opt>,
    query: String,
    found: Option<Grid>,
    recent: Grid,
    inside: i64,
    admitted: i64,
    denied: i64,
    reasons: Vec<Opt>,
    countries: Vec<Opt>,
}

pub(super) async fn countries(c: &impl deadpool_postgres::GenericClient, foreign_first: bool) -> anyhow::Result<Vec<Opt>> {
    row_struct! {
        struct Country {
            code: String,
            name: String,
        }
    }
    let list: Vec<Country> = all(
        c,
        "SELECT country_code::text AS code, country_name AS name FROM common.country ORDER BY (country_code = 'KOR') = $1, sort_order",
        &[&foreign_first],
    )
    .await?;
    Ok(list.into_iter().map(|x| Opt { value: x.code, label: x.name, selected: false }).collect())
}

/// 고객번호, 이름, 신분증 번호로 찾는다. 신분증 번호는 암호화한 값을 풀지 않고 검색값으로 비교한다
pub(super) const SEARCH: &str = "FROM customer.customer c JOIN common.country n ON n.country_code = c.nationality_code LEFT JOIN customer.membership m USING (customer_id) LEFT JOIN customer.tier t USING (tier_code) \
    WHERE c.customer_id IN (SELECT customer_id FROM customer.customer WHERE customer_no = upper($1) UNION SELECT customer_id FROM customer.identity_document WHERE document_no_hash = $2 \
                            UNION (SELECT customer_id FROM customer.customer WHERE customer_name LIKE upper($1) || '%' AND length($1) >= 2 ORDER BY customer_name, customer_id LIMIT 30)) ORDER BY c.casino_yn DESC, c.customer_name, c.customer_id LIMIT 30";

async fn list(State(state): State<AppState>, desk: Desk, Query(params): Query<Params>) -> AppResult {
    desk.staff.require(Duty::Admission)?;
    let (p, tabs) = property(&state, &desk.staff, &params, false);
    let query = params.get("q").map_or("", |q| q.trim()).to_string();
    let c = state.pool.get().await?;
    let found = if query.is_empty() {
        None
    } else {
        let sql = format!(
            "SELECT '/staff/admission/' || c.customer_id || '?p={p} ' || c.customer_no AS \"고객번호|link\", CASE WHEN c.customer_name ~ '^[ -~]+$' THEN split_part(c.customer_name, ' ', 1) || ' ' || left(split_part(c.customer_name, ' ', 2), 1) || '***' ELSE left(c.customer_name, 1) || '**' END AS \"성명\", \
                    n.country_name AS \"국적\", c.birth_date AS \"생년월일\", COALESCE(t.tier_name, '') AS \"등급\", CASE WHEN c.casino_yn = 'Y' THEN 'good 카지노 고객' ELSE 'off 호텔 고객' END AS \"구분|tag\" {SEARCH}"
        );
        Some(grid(&c, &sql, &[&query, &state.vault.lookup(&query)]).await?.or("찾는 고객이 없습니다. 처음 온 고객이면 새로 등록해 주세요."))
    };
    let recent = grid(
        &c,
        "SELECT a.admitted_at AS \"시각|hm\", COALESCE(c.customer_no, '–') AS \"고객번호\", COALESCE(n.country_name, '–') AS \"국적\", common.fn_code_name('DOCUMENT_TYPE', a.document_type) AS \"신분증\", \
                CASE a.decision WHEN '01' THEN 'good 입장' ELSE 'bad ' || common.fn_code_name('DENY_REASON', a.deny_reason) END AS \"판정|tag\", u.user_name AS \"확인\" \
           FROM casino.admission a LEFT JOIN customer.customer c USING (customer_id) LEFT JOIN common.country n ON n.country_code = a.nationality_code LEFT JOIN common.app_user u ON u.user_id = a.checked_by \
          WHERE a.property_code = $1 AND a.business_date = common.fn_business_date() ORDER BY a.admitted_at DESC, a.admission_id DESC LIMIT 30",
        &[&p],
    )
    .await?
    .or("오늘 입장 기록이 아직 없습니다.");
    let count = |cond: &str| {
        format!("SELECT count(*) FROM casino.admission WHERE property_code = $1 AND business_date = common.fn_business_date() AND {cond}")
    };
    render(ListPage {
        inside: value(&c, &count("decision = '01' AND left_at IS NULL"), &[&p]).await?,
        admitted: value(&c, &count("decision = '01'"), &[&p]).await?,
        denied: value(&c, &count("decision = '02'"), &[&p]).await?,
        reasons: state.codes.options("DENY_REASON", "").into_iter().filter(|o| o.value != "04").collect(),
        countries: countries(&c, false).await?,
        ui: desk.ui.titled("입장 확인"),
        property: p,
        tabs,
        query,
        found,
        recent,
    })
}

#[derive(Template)]
#[template(path = "staff/entrant.html")]
struct ShowPage {
    ui: Ui,
    property: String,
    property_name: String,
    e: Entrant,
    verdict: Verdict,
    /// 거절하면 서베일런스에 알리는 고객인지
    watched: bool,
}

async fn show(
    State(state): State<AppState>,
    desk: Desk,
    Path(id): Path<i64>,
    Query(params): Query<Params>,
    ClientIp(ip): ClientIp,
) -> AppResult {
    desk.staff.require(Duty::Admission)?;
    let (p, _) = property(&state, &desk.staff, &params, false);
    let c = state.pool.get().await?;
    let e = casino::entrant(&c, id, &p).await?.ok_or(AppError::NotFound)?;
    let verdict = casino::judge(&e, desk.ui.today, param(&c, "ADMIT_MIN_AGE").await? as i32);
    drop(c);
    log_access(&state, &desk.staff, Look { customer_id: Some(id), kind: "01", purpose: "01", menu: "admission" }, ip).await?;
    render(ShowPage {
        property_name: state.codes.property(&p).map_or_else(String::new, |x| x.name.clone()),
        ui: desk.ui.titled("입장 확인"),
        property: p,
        watched: verdict.deny.as_ref().is_some_and(|d| d.0 == "04"),
        e,
        verdict,
    })
}

async fn admit(State(state): State<AppState>, desk: Desk, Path(id): Path<i64>, Form(params): Form<Params>) -> AppResult {
    let p = Input(&params).text("p", "사업장", 3)?;
    desk.staff.require_at(Duty::Admission, &p)?;
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    let entered = casino::admit(&tx, id, &p, &desk.staff.user_id).await?;
    tx.commit().await?;
    done(format!("/staff/admission?p={p}"), if entered { "admitted" } else { "denied" })
}

async fn turn_away(State(state): State<AppState>, desk: Desk, Form(params): Form<Params>) -> AppResult {
    let input = Input(&params);
    let p = input.text("p", "사업장", 3)?;
    desk.staff.require_at(Duty::Admission, &p)?;
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    casino::turn_away(&tx, &state.codes, &input, &p, &desk.staff.user_id).await?;
    tx.commit().await?;
    done(format!("/staff/admission?p={p}"), "denied")
}

#[derive(Template)]
#[template(path = "staff/entrant_new.html")]
struct NewPage {
    ui: Ui,
    property: String,
    countries: Vec<Opt>,
    documents: Vec<Opt>,
}

async fn form(State(state): State<AppState>, desk: Desk, Query(params): Query<Params>) -> AppResult {
    desk.staff.require(Duty::Admission)?;
    let (property, _) = property(&state, &desk.staff, &params, false);
    let c = state.pool.get().await?;
    render(NewPage {
        countries: countries(&c, true).await?,
        documents: state.codes.options("DOCUMENT_TYPE", "01"),
        ui: desk.ui.titled("카지노 고객 등록"),
        property,
    })
}

async fn register(State(state): State<AppState>, desk: Desk, Form(params): Form<Params>) -> AppResult {
    let input = Input(&params);
    let p = input.text("p", "사업장", 3)?;
    desk.staff.require_at(Duty::Admission, &p)?;
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    let id = casino::register(&tx, &state.codes, &state.vault, &input, &desk.staff.user_id).await?;
    tx.commit().await?;
    done(format!("/staff/admission/{id}?p={p}"), "registered")
}

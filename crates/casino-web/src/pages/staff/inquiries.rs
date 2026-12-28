//! 1:1 문의 답변

use askama::Template;
use axum::extract::{Path, Query, State};
use axum::{Form, Router, routing};
use chrono::{DateTime, Utc};

use super::{PAGE, done, page_of};
use crate::AppState;
use crate::auth::{ClientIp, Duty, Look, log_access};
use crate::db::{begin, exec, opt};
use crate::domain::{Input, Params};
use crate::error::{AppError, AppResult, rule};
use crate::grid::{Grid, grid};
use crate::row_struct;
use crate::view::{Desk, Opt, Ui, filters, render};

pub fn routes() -> Router<AppState> {
    Router::new().route("/staff/inquiries", routing::get(list)).route("/staff/inquiries/{id}", routing::get(show).post(answer))
}

#[derive(Template)]
#[template(path = "staff/inquiries.html")]
struct ListPage {
    ui: Ui,
    status: Vec<Opt>,
    grid: Grid,
    page: i64,
    more: bool,
    keep: String,
}

async fn list(State(state): State<AppState>, desk: Desk, Query(params): Query<Params>) -> AppResult {
    desk.staff.require(Duty::Inquiries)?;
    let status = params.get("status").filter(|s| state.codes.has("INQUIRY_STATUS", s)).cloned().unwrap_or_else(|| "01".into());
    let page = page_of(&params);
    let c = state.pool.get().await?;
    let mut list = grid(
        &c,
        "SELECT '/staff/inquiries/' || q.inquiry_id || ' ' || q.title AS \"제목|link\", common.fn_code_name('FAQ_CATEGORY', q.inquiry_category) AS \"분류\", c.customer_no AS \"고객번호\", q.asked_at AS \"접수\", q.answered_at AS \"답변\", u.user_name AS \"담당\" \
           FROM digital.inquiry q JOIN customer.customer c USING (customer_id) LEFT JOIN common.app_user u ON u.user_id = q.answered_by WHERE q.inquiry_status = $1 ORDER BY CASE WHEN $1 = '01' THEN q.asked_at END, q.asked_at DESC LIMIT $2 OFFSET $3",
        &[&status, &(PAGE + 1), &((page - 1) * PAGE)],
    )
    .await?
    .or("답변을 기다리는 문의가 없습니다.");
    let more = list.take_page(PAGE);
    render(ListPage {
        keep: format!("status={status}&"),
        status: state.codes.options("INQUIRY_STATUS", &status),
        ui: desk.ui.titled("1:1 문의"),
        grid: list,
        page,
        more,
    })
}

row_struct! {
    struct Inquiry {
        inquiry_id: i64,
        customer_id: i64,
        customer_name: String,
        customer_no: String,
        category: String,
        title: String,
        body: String,
        asked_at: DateTime<Utc>,
        answer: Option<String>,
        answered_at: Option<DateTime<Utc>>,
        answered_by: Option<String>,
    }
}

#[derive(Template)]
#[template(path = "staff/inquiry.html")]
struct ShowPage {
    ui: Ui,
    q: Inquiry,
}

async fn show(State(state): State<AppState>, desk: Desk, Path(id): Path<i64>, ClientIp(ip): ClientIp) -> AppResult {
    desk.staff.require(Duty::Inquiries)?;
    let c = state.pool.get().await?;
    let q: Inquiry = opt(
        &c,
        "SELECT q.inquiry_id, q.customer_id, c.customer_name, c.customer_no, common.fn_code_name('FAQ_CATEGORY', q.inquiry_category) AS category, q.title, q.body, q.asked_at, q.answer, q.answered_at, u.user_name AS answered_by FROM digital.inquiry q JOIN customer.customer c USING (customer_id) LEFT JOIN common.app_user u ON u.user_id = q.answered_by WHERE q.inquiry_id = $1",
        &[&id],
    )
    .await?
    .ok_or(AppError::NotFound)?;
    drop(c);
    log_access(&state, &desk.staff, Look { customer_id: Some(q.customer_id), kind: "01", purpose: "06", menu: "inquiries" }, ip).await?;
    render(ShowPage { ui: desk.ui.titled("문의 답변"), q })
}

async fn answer(State(state): State<AppState>, desk: Desk, Path(id): Path<i64>, Form(params): Form<Params>) -> AppResult {
    desk.staff.require(Duty::Inquiries)?;
    let text = Input(&params).text("answer", "답변", 2000)?;
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    let n = exec(
        &tx,
        "UPDATE digital.inquiry SET answer = $2, answered_at = common.fn_business_now(), answered_by = $3, inquiry_status = '02' WHERE inquiry_id = $1 AND inquiry_status = '01'",
        &[&id, &text, &desk.staff.user_id],
    )
    .await?;
    if n == 0 {
        return rule("다른 사람이 먼저 답변한 문의입니다.");
    }
    tx.commit().await?;
    done("/staff/inquiries", "answered")
}

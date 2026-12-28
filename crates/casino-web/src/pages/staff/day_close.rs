//! 영업일 마감과 단계별 결과

use askama::Template;
use axum::extract::State;
use axum::{Form, Router, routing};
use chrono::NaiveDate;

use super::done;
use crate::AppState;
use crate::auth::Duty;
use crate::db::{all, begin};
use crate::domain::closing::{self, Job};
use crate::domain::{Params, casino_close};
use crate::error::AppResult;
use crate::grid::{Grid, grid};
use crate::row_struct;
use crate::view::{Desk, Ui, filters, render};

pub fn routes() -> Router<AppState> {
    Router::new().route("/staff/day-close", routing::get(show).post(close))
}

row_struct! {
    struct Audit {
        property_code: String,
        started: bool,
        finished: bool,
    }
}

struct House {
    name: String,
    /// 카지노 마감 단계. 8 이면 확정
    step: i32,
    /// 야간감사 상태의 색과 글자
    audit: (&'static str, &'static str),
}

/// 하루 마감 한 번의 단계들
struct Day {
    date: NaiveDate,
    jobs: Vec<Job>,
}

impl Day {
    fn seconds(&self) -> f64 {
        self.jobs.iter().map(|j| j.seconds).sum()
    }
}

#[derive(Template)]
#[template(path = "staff/day_close.html")]
struct Page {
    ui: Ui,
    houses: Vec<House>,
    days: Vec<Day>,
    quality: Grid,
    last_day: NaiveDate,
}

async fn show(State(state): State<AppState>, desk: Desk) -> AppResult {
    desk.staff.require(Duty::DayClose)?;
    let c = state.pool.get().await?;
    let audits: Vec<Audit> = all(
        &c,
        "SELECT p.property_code::text AS property_code, a.started_at IS NOT NULL AS started, COALESCE(a.audit_status = '02', false) AS finished FROM resort.property p LEFT JOIN hotel.night_audit a ON a.property_code = p.property_code AND a.business_date = common.fn_business_date() WHERE p.hotel_yn = 'Y' ORDER BY p.sort_order",
        &[],
    )
    .await?;
    let houses = casino_close::today_progress(&c)
        .await?
        .iter()
        .map(|p| House {
            name: state.codes.property(&p.property_code).map_or_else(|| p.property_code.clone(), |x| x.name.clone()),
            step: p.step(),
            audit: match audits.iter().find(|a| a.property_code == p.property_code) {
                None => ("off", "호텔 없음"),
                Some(a) if a.finished => ("good", "완료"),
                Some(a) if a.started => ("warn", "진행 중"),
                Some(_) => ("warn", "시작 전"),
            },
        })
        .collect();
    let mut days: Vec<Day> = Vec::new();
    for job in closing::recent_jobs(&c, 70).await? {
        match days.last_mut() {
            Some(d) if d.date == job.business_date => d.jobs.push(job),
            _ => days.push(Day { date: job.business_date, jobs: vec![job] }),
        }
    }
    // 마지막 날은 조회 개수 때문에 잘렸을 수 있다
    if days.len() > 1 {
        days.pop();
    }
    days.truncate(5);
    for d in &mut days {
        d.jobs.reverse();
    }
    let quality = grid(
        &c,
        "SELECT check_code AS \"번호\", check_name AS \"점검\", error_count AS \"건수|num\", CASE error_count WHEN 0 THEN 'good 정상' ELSE 'bad 확인' END AS \"결과|tag\" FROM dw.dq_result WHERE check_date = (SELECT max(check_date) FROM dw.dq_result) ORDER BY check_code",
        &[],
    )
    .await?
    .titled("가장 최근 데이터 품질 점검");
    let last_day: NaiveDate = crate::db::value(&c, "SELECT max(calendar_date) - 76 FROM common.calendar", &[]).await?;
    render(Page { ui: desk.ui.titled("영업일 마감"), houses, days, quality, last_day })
}

async fn close(State(state): State<AppState>, desk: Desk, Form(params): Form<Params>) -> AppResult {
    desk.staff.require(Duty::DayClose)?;
    let days: u32 = params.get("days").and_then(|d| d.parse().ok()).filter(|d| [1, 7, 30].contains(d)).unwrap_or(1);
    let mut c = state.pool.get().await?;
    for n in 0..days {
        let tx = begin(&mut c, &desk.staff.user_id).await?;
        // 하루 마감은 화면 하나를 여는 것보다 오래 걸린다
        tx.batch_execute("SET LOCAL statement_timeout = '10min'").await?;
        match closing::close_day(&tx, &desk.staff.user_id).await {
            Ok(report) => {
                tx.commit().await?;
                tracing::info!("{} 마감, 영업일 {}", report.date, report.next);
            }
            // 여러 날을 돌리다 달력 끝에 닿으면 앞서 끝낸 날은 그대로 둔다
            Err(crate::error::AppError::Rule(m)) if n > 0 => {
                tracing::warn!("{n}일 마감한 뒤 멈춤: {m}");
                break;
            }
            Err(e) => return Err(e),
        }
        state.wake.notify_one();
    }
    *state.stats.lock().await = None;
    done("/staff/day-close", "closed")
}

//! 인사: 인원, 근무시간, 휴가, 교육, 급여

use askama::Template;
use axum::extract::{Path, Query, State};
use axum::{Form, Router, routing};

use super::{done, property};
use crate::AppState;
use crate::auth::Duty;
use crate::db::{all, begin, exec};
use crate::domain::Params;
use crate::error::{AppResult, rule};
use crate::grid::{Grid, grid};
use crate::row_struct;
use crate::view::{Desk, Opt, Ui, filters, render};

pub fn routes() -> Router<AppState> {
    Router::new().route("/staff/hr", routing::get(show)).route("/staff/hr/leaves/{id}", routing::post(decide))
}

row_struct! {
    struct Leave {
        leave_id: i64,
        name: String,
        dept: String,
        kind: String,
        start: chrono::NaiveDate,
        end: chrono::NaiveDate,
        same_day: i64,
    }
}

#[derive(Template)]
#[template(path = "staff/hr.html")]
struct Page {
    ui: Ui,
    tabs: Vec<Opt>,
    people: Grid,
    shifts: Grid,
    over: Grid,
    wage: Grid,
    training: Grid,
    payroll: Grid,
    leaves: Vec<Leave>,
}

async fn show(State(state): State<AppState>, desk: Desk, Query(params): Query<Params>) -> AppResult {
    desk.staff.require(Duty::Hr)?;
    let (p, tabs) = property(&state, &desk.staff, &params, false);
    let c = state.pool.get().await?;
    let args: &[&(dyn tokio_postgres::types::ToSql + Sync)] = &[&p];
    let people = grid(&c, "SELECT d.department_name AS \"부서\", common.fn_code_name('SEGMENT', d.segment_code) AS \"부문\", count(*) AS \"인원|num\", count(*) FILTER (WHERE e.employment_type = '02') AS \"계약직|num\", count(*) FILTER (WHERE e.casino_staff_yn = 'Y') AS \"카지노종사원|num\", round(avg(e.base_salary)) AS \"평균 기본급|won\" FROM hr.employee e JOIN hr.department d USING (department_id) WHERE e.property_code = $1 AND e.employee_status = '01' GROUP BY d.department_id ORDER BY d.department_id", args).await?.titled("부서별 인원");
    let shifts = grid(&c, "SELECT common.fn_code_name('SHIFT', w.shift_code) AS \"근무조\", count(*) FILTER (WHERE w.attendance_status IN ('01','02')) AS \"출근|num\", count(*) FILTER (WHERE w.attendance_status = '02') AS \"지각|num\", count(*) FILTER (WHERE w.attendance_status = '03') AS \"결근|num\", count(*) FILTER (WHERE w.attendance_status = '04') AS \"휴가|num\", round(sum(w.overtime_minutes) / 60.0, 1) AS \"연장(시간)\" FROM hr.work_schedule w WHERE w.property_code = $1 AND w.work_date = common.fn_business_date() - 1 GROUP BY w.shift_code ORDER BY w.shift_code", args).await?.titled("어제 근무조");
    let over = grid(&c, "SELECT w.week_start AS \"주(월요일)\", e.employee_no AS \"사번\", e.employee_name AS \"이름\", e.job_title AS \"직무\", w.worked_hours AS \"근로시간\", w.overtime_hours AS \"연장\", 'bad 한도 넘음' AS \"판정|tag\" FROM hr.fn_weekly_hours(common.fn_business_date() - 77) w JOIN hr.employee e USING (employee_id) WHERE w.property_code = $1 AND w.worked_hours > common.fn_param('WEEKLY_HOURS') ORDER BY w.week_start DESC, w.worked_hours DESC", args).await?.titled("주 52시간을 넘긴 직원(12주)").or("한도를 넘긴 직원이 없습니다.");
    let wage = grid(&c, "SELECT job_title AS \"직무\", count(*) AS \"대상|num\", min(round(base_salary / common.fn_param('MONTHLY_HOURS'))) AS \"지금 시급|won\", common.fn_param('MIN_WAGE', DATE '2027-01-01') AS \"2027년 최저시급|won\", sum(ceil(common.fn_param('MIN_WAGE', DATE '2027-01-01') * common.fn_param('MONTHLY_HOURS')) - base_salary) AS \"월 증가액|won\" FROM hr.employee WHERE property_code = $1 AND employee_status = '01' AND base_salary < common.fn_param('MIN_WAGE', DATE '2027-01-01') * common.fn_param('MONTHLY_HOURS') GROUP BY job_title ORDER BY 2 DESC", args).await?.titled("내년 최저임금에 못 미치는 기본급").or("모두 내년 최저임금을 넘습니다.");
    let training = grid(&c, "SELECT common.fn_code_name('COURSE', x.course_code) AS \"과정\", count(*) AS \"대상|num\", count(*) FILTER (WHERE last_valid < common.fn_business_date()) AS \"기한 지남|num\", round(100.0 * count(*) FILTER (WHERE last_valid >= common.fn_business_date()) / count(*), 1) AS \"이수율|pct\" FROM (SELECT t.employee_id, t.course_code, max(t.valid_until) AS last_valid FROM hr.training t JOIN hr.employee e USING (employee_id) WHERE e.employee_status = '01' AND e.property_code = $1 GROUP BY 1, 2) x GROUP BY x.course_code ORDER BY x.course_code", args).await?.titled("법정교육");
    let payroll = grid(&c, "SELECT to_char(r.pay_month, 'YYYY-MM') AS \"월\", count(*) AS \"인원|num\", sum(r.base_pay) AS \"기본급|won\", sum(r.overtime_pay) AS \"연장수당|won\", sum(r.night_pay) AS \"야간수당|won\", sum(r.deduction_amount) AS \"공제|won\", sum(r.net_pay) AS \"실지급|won\", max(r.paid_date) AS \"지급일\" FROM hr.payroll r JOIN hr.employee e USING (employee_id) WHERE e.property_code = $1 GROUP BY r.pay_month ORDER BY r.pay_month DESC LIMIT 6", args).await?.titled("급여");
    let leaves = all(
        &c,
        "SELECT l.leave_id, e.employee_name AS name, d.department_name AS dept, common.fn_code_name('LEAVE_TYPE', l.leave_type) AS kind, l.start_date AS start, l.end_date AS \"end\", \
                (SELECT count(*) FROM hr.leave_request x JOIN hr.employee y USING (employee_id) WHERE x.leave_status = '02' AND y.department_id = e.department_id AND x.start_date <= l.end_date AND x.end_date >= l.start_date) AS same_day \
           FROM hr.leave_request l JOIN hr.employee e USING (employee_id) JOIN hr.department d USING (department_id) WHERE e.property_code = $1 AND l.leave_status = '01' ORDER BY l.start_date, l.leave_id LIMIT 30",
        args,
    )
    .await?;
    render(Page { ui: desk.ui.titled("인사"), tabs, people, shifts, over, wage, training, payroll, leaves })
}

async fn decide(State(state): State<AppState>, desk: Desk, Path(id): Path<i64>, Form(params): Form<Params>) -> AppResult {
    desk.staff.require(Duty::Hr)?;
    let approve = params.get("decision").is_some_and(|d| d == "approve");
    let status = if approve { "02" } else { "03" };
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    let property: Option<String> = crate::db::value_opt(
        &tx,
        "UPDATE hr.leave_request l SET leave_status = $2, decided_by = $3 FROM hr.employee e WHERE l.leave_id = $1 AND l.leave_status = '01' AND e.employee_id = l.employee_id RETURNING e.property_code::text",
        &[&id, &status, &desk.staff.user_id],
    )
    .await?;
    let Some(p) = property else { return rule("이미 결재한 휴가입니다.") };
    desk.staff.require_at(Duty::Hr, &p)?;
    exec(&tx, "INSERT INTO audit.audit_log (logged_at, user_id, action_type, target_schema, target_table, target_key, app_name) VALUES (now(), $2, 'APPROVE', 'hr', 'leave_request', $1::bigint::text, 'casino-web')", &[&id, &desk.staff.user_id]).await?;
    tx.commit().await?;
    done(format!("/staff/hr?p={p}"), if approve { "approved" } else { "rejected" })
}

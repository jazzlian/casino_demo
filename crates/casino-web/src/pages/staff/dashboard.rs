//! 직원 첫 화면: 내 업무에서 지금 할 일, 사업장 현황, 매출 추이

use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use askama::Template;
use axum::extract::State;
use axum::{Router, routing};
use chrono::{Datelike, NaiveDate};
use deadpool_postgres::GenericClient;

use crate::AppState;
use crate::auth::{Duty, Staff};
use crate::chart::{Chart, Series, stacked_columns};
use crate::db::{all, one};
use crate::error::AppResult;
use crate::grid::{Grid, grid};
use crate::row_struct;
use crate::view::{Desk, Ui, filters, render};

pub fn routes() -> Router<AppState> {
    Router::new().route("/staff", routing::get(show))
}

row_struct! {
    /// 처리를 기다리는 일의 수. 사업장이 정해진 직원은 자기 사업장만 센다
    struct Work {
        closing: i64,
        trays: i64,
        counts: i64,
        cages: i64,
        variances: i64,
        arrivals: i64,
        departures: i64,
        dirty: i64,
        audits: i64,
        inquiries: i64,
        ctr: i64,
        rejected: i64,
        aml: i64,
        reports: i64,
        kyc: i64,
        alerts: i64,
        incidents: i64,
        cameras: i64,
        requests: i64,
        stopped: i64,
        waiting: i64,
        prices: i64,
        orders: i64,
        leaves: i64,
        over: i64,
    }
}

const WORK: &str = "SELECT \
    (SELECT count(*) FROM casino.casino_day d WHERE d.business_date = b.day AND d.close_status <> '03' AND ($1::text IS NULL OR d.property_code = $1)) AS closing, \
    (SELECT count(*) FROM casino.table_day d JOIN casino.gaming_table t USING (table_id) WHERE d.business_date = b.day AND d.day_status = '01' AND ($1::text IS NULL OR t.property_code = $1)) AS trays, \
    (SELECT count(*) FROM casino.casino_day d CROSS JOIN (VALUES ('01'), ('02')) k(kind) WHERE d.business_date = b.day AND d.close_status <> '03' AND ($1::text IS NULL OR d.property_code = $1) AND NOT EXISTS (SELECT 1 FROM casino.count_session s WHERE s.business_date = b.day AND s.property_code = d.property_code AND s.count_type = k.kind)) AS counts, \
    (SELECT count(*) FROM cage.cage_day d WHERE d.business_date = b.day AND d.day_status = '01' AND ($1::text IS NULL OR d.property_code = $1)) AS cages, \
    (SELECT count(*) FROM casino.variance v WHERE v.variance_status IN ('01','03') AND ($1::text IS NULL OR v.property_code = $1)) AS variances, \
    (SELECT count(*) FROM hotel.reservation r WHERE r.arrival_date = b.day AND r.reservation_status = '01' AND ($1::text IS NULL OR r.property_code = $1)) AS arrivals, \
    (SELECT count(*) FROM hotel.stay s WHERE s.stay_status = '01' AND s.planned_departure_date <= b.day AND ($1::text IS NULL OR s.property_code = $1)) AS departures, \
    (SELECT count(*) FROM hotel.room r WHERE r.room_status = '02' AND ($1::text IS NULL OR r.property_code = $1)) AS dirty, \
    (SELECT count(*) FROM hotel.night_audit a WHERE a.business_date = b.day AND a.audit_status = '01' AND ($1::text IS NULL OR a.property_code = $1)) AS audits, \
    (SELECT count(*) FROM digital.inquiry WHERE inquiry_status = '01') AS inquiries, \
    (SELECT count(*) FROM compliance.ctr_report WHERE report_status = '01') AS ctr, \
    (SELECT count(*) FROM compliance.ctr_report WHERE report_status = '04') AS rejected, \
    (SELECT count(*) FROM compliance.aml_alert WHERE alert_status = '01') AS aml, \
    (SELECT count(*) FROM compliance.regulatory_report WHERE report_status IN ('01','04')) AS reports, \
    (SELECT count(*) FROM customer.customer WHERE casino_yn = 'Y' AND customer_status = '01' AND next_kyc_date < b.day) AS kyc, \
    (SELECT count(*) FROM surveillance.alert a WHERE a.alert_status IN ('01','02') AND ($1::text IS NULL OR a.property_code = $1)) AS alerts, \
    (SELECT count(*) FROM surveillance.incident i WHERE i.incident_status <> '03' AND ($1::text IS NULL OR i.property_code = $1)) AS incidents, \
    (SELECT count(*) FROM surveillance.camera c WHERE c.camera_status <> '01' AND ($1::text IS NULL OR c.property_code = $1)) AS cameras, \
    (SELECT count(*) FROM surveillance.footage_request f WHERE f.request_status = '01' AND ($1::text IS NULL OR f.property_code = $1)) AS requests, \
    (SELECT count(*) FROM integration.message WHERE message_status = '04') AS stopped, \
    (SELECT count(*) FROM integration.message WHERE message_status IN ('01','03')) AS waiting, \
    (SELECT count(*) FROM pricing.price_change WHERE change_status = '01') AS prices, \
    (SELECT count(*) FROM pricing.purchase_order o WHERE o.po_status = '01' AND ($1::text IS NULL OR o.property_code = $1)) AS orders, \
    (SELECT count(*) FROM hr.leave_request l JOIN hr.employee e USING (employee_id) WHERE l.leave_status = '01' AND ($1::text IS NULL OR e.property_code = $1)) AS leaves, \
    (SELECT count(DISTINCT employee_id) FROM hr.fn_weekly_hours(b.day - 7) w WHERE w.worked_hours > common.fn_param('WEEKLY_HOURS') AND ($1::text IS NULL OR w.property_code = $1)) AS over \
  FROM (SELECT common.fn_business_date() AS day) b";

struct Task {
    count: i64,
    label: &'static str,
    link: &'static str,
    action: &'static str,
}

/// 맡은 업무에 맞춰 할 일을 고른다. 숫자가 0 인 일은 빼고, 남은 일이 많은 순서가 아니라 업무 순서로 보여 준다
fn tasks(s: &Staff, w: &Work) -> Vec<Task> {
    let mut list = Vec::new();
    let mut add = |on: bool, count: i64, label: &'static str, link: &'static str, action: &'static str| {
        if on && count > 0 {
            list.push(Task { count, label, link, action });
        }
    };
    let boss = s.can(Duty::Executive);
    add(s.can(Duty::CloseTables) && !boss, w.trays, "칩스를 세지 않은 테이블", "/staff/casino-close", "테이블 칩스 마감");
    add(s.can(Duty::Count) && !boss, w.counts, "남은 드롭박스, 현금함 계수", "/staff/casino-close", "계수 입력");
    add(s.can(Duty::Cage) && !boss, w.cages, "시재 실사를 하지 않은 케이지", "/staff/casino-close", "실사 입력");
    add(s.can(Duty::CloseConfirm), w.closing, "오늘 확정하지 않은 카지노 마감", "/staff/casino-close", "마감 진행 보기");
    add(s.can(Duty::CloseConfirm), w.variances, "사유를 확인할 마감 차이", "/staff/casino-close", "차이 보기");
    add(s.can(Duty::Hotel), w.arrivals, "오늘 도착할 예약", "/staff/hotel", "도착 명단");
    add(s.can(Duty::Hotel), w.departures, "오늘 퇴실할 손님", "/staff/hotel", "출발 명단");
    add(s.can(Duty::Hotel), w.dirty, "정비를 기다리는 객실", "/staff/hotel", "객실 현황판");
    add(s.can(Duty::NightAudit), w.audits, "끝내지 않은 야간감사", "/staff/night-audit", "야간감사");
    add(s.can(Duty::Inquiries), w.inquiries, "답변을 기다리는 문의", "/staff/inquiries", "답변하기");
    add(s.can(Duty::Compliance), w.ctr, "보내지 않은 고액현금거래보고", "/staff/compliance/ctr", "보고 보내기");
    add(s.can(Duty::Compliance), w.rejected, "반려된 고액현금거래보고", "/staff/compliance/ctr", "고쳐서 보내기");
    add(s.can(Duty::Compliance), w.aml, "검토할 의심거래", "/staff/compliance", "검토하기");
    add(s.can(Duty::Compliance), w.reports, "감독기관에 낼 월별 보고", "/staff/compliance#reports", "보고 보내기");
    add(s.can(Duty::Compliance), w.kyc, "고객확인 기한이 지난 고객", "/staff/compliance", "명단 보기");
    add(s.can(Duty::Surveillance), w.alerts, "확인을 기다리는 감시 알림", "/staff/surveillance", "알림 확인");
    add(s.can(Duty::Surveillance), w.incidents, "진행 중인 사건", "/staff/surveillance/incidents", "사건 보기");
    add(s.can(Duty::Surveillance), w.cameras, "꺼진 카메라", "/staff/surveillance", "카메라 보기");
    add(s.can(Duty::Surveillance), w.requests, "답을 기다리는 영상 신청", "/staff/surveillance/requests", "신청 처리");
    add(s.can(Duty::Integration), w.stopped, "멈춘 외부 전문", "/staff/integration", "다시 보내기");
    add(s.can(Duty::Integration), w.waiting, "보내는 중인 외부 전문", "/staff/integration", "현황 보기");
    add(s.can(Duty::Pricing), w.prices, "결재할 단가변경", "/staff/pricing", "결재하기");
    add(s.can(Duty::Pricing), w.orders, "입고를 기다리는 발주", "/staff/pricing#orders", "입고 확인");
    add(s.can(Duty::Hr), w.leaves, "결재할 휴가", "/staff/hr", "결재하기");
    add(s.can(Duty::Hr), w.over, "최근 주 52시간을 넘긴 직원", "/staff/hr", "명단 보기");
    list
}

row_struct! {
    struct Month {
        month: NaiveDate,
        table_win: i64,
        slot_win: i64,
        room: i64,
        rest: i64,
    }
}

row_struct! {
    struct Totals {
        casino: i64,
        casino_before: i64,
        room: i64,
        room_before: i64,
        visitors: i64,
        visitors_before: i64,
        occupancy: f64,
        occupancy_before: f64,
    }
}

/// 집계 결과. 큰 테이블을 훑으므로 1분 동안 다시 쓴다
pub struct Stats {
    made: Instant,
    day: NaiveDate,
    totals: Totals,
    trend: Chart,
    yesterday: Grid,
}

impl Stats {
    fn casino_change(&self) -> String {
        change(self.totals.casino, self.totals.casino_before)
    }
    fn room_change(&self) -> String {
        change(self.totals.room, self.totals.room_before)
    }
    fn visitor_change(&self) -> String {
        change(self.totals.visitors, self.totals.visitors_before)
    }
    fn occupancy_change(&self) -> String {
        let d = self.totals.occupancy - self.totals.occupancy_before;
        if self.totals.occupancy_before == 0.0 {
            "지난달 기록 없음".into()
        } else {
            format!("지난달 같은 기간보다 {:.1}%p {}", d.abs(), if d >= 0.0 { "높음" } else { "낮음" })
        }
    }
}

/// 지난달보다 얼마나 늘었는지
fn change(now: i64, before: i64) -> String {
    if before == 0 {
        return "지난달 기록 없음".into();
    }
    let pct = (now - before) as f64 / before.abs() as f64 * 100.0;
    format!("지난달 같은 기간보다 {:.0}% {}", pct.abs(), if pct >= 0.0 { "늘었습니다" } else { "줄었습니다" })
}

fn month_label(m: NaiveDate, first: bool) -> String {
    if first || m.month() == 1 { format!("{}년 {}월", m.year() % 100, m.month()) } else { format!("{}월", m.month()) }
}

async fn stats(state: &AppState, today: NaiveDate) -> Result<Arc<Stats>> {
    let mut slot = state.stats.lock().await;
    if let Some(s) = slot.as_ref().filter(|s| s.day == today && s.made.elapsed() < Duration::from_secs(60)) {
        return Ok(s.clone());
    }
    let c = state.pool.get().await?;
    let fresh = Arc::new(collect(&c, today).await?);
    *slot = Some(fresh.clone());
    Ok(fresh)
}

async fn collect(c: &impl GenericClient, today: NaiveDate) -> Result<Stats> {
    // 이번 달 첫날에는 지난달 한 달을 그 전달과 견준다. 날짜 수가 같아야 비교가 된다
    let totals: Totals = one(
        c,
        "WITH d AS (SELECT date_trunc('month', $1::date - 1)::date AS a, $1::date - 1 AS b, (date_trunc('month', $1::date - 1) - interval '1 month')::date AS c, (($1::date - 1) - interval '1 month')::date AS e), \
              k AS (SELECT COALESCE(sum(total_win) FILTER (WHERE business_date >= d.a), 0)::bigint AS casino, COALESCE(sum(total_win) FILTER (WHERE business_date < d.a), 0)::bigint AS casino_before, COALESCE(sum(visitor_count) FILTER (WHERE business_date >= d.a), 0)::bigint AS visitors, COALESCE(sum(visitor_count) FILTER (WHERE business_date < d.a), 0)::bigint AS visitors_before \
                      FROM d JOIN casino.casino_day x ON x.close_status = '03' AND (x.business_date BETWEEN d.a AND d.b OR x.business_date BETWEEN d.c AND d.e)), \
              h AS (SELECT COALESCE(sum(room_revenue) FILTER (WHERE business_date >= d.a), 0)::bigint AS room, COALESCE(sum(room_revenue) FILTER (WHERE business_date < d.a), 0)::bigint AS room_before, \
                           COALESCE(100.0 * sum(rooms_sold) FILTER (WHERE business_date >= d.a) / nullif(sum(rooms_total - rooms_out) FILTER (WHERE business_date >= d.a), 0), 0)::float8 AS occupancy, COALESCE(100.0 * sum(rooms_sold) FILTER (WHERE business_date < d.a) / nullif(sum(rooms_total - rooms_out) FILTER (WHERE business_date < d.a), 0), 0)::float8 AS occupancy_before \
                      FROM d JOIN hotel.hotel_day x ON x.business_date BETWEEN d.a AND d.b OR x.business_date BETWEEN d.c AND d.e) \
         SELECT k.*, h.* FROM k, h",
        &[&today],
    )
    .await?;
    let months: Vec<Month> = all(
        c,
        "SELECT month_start AS month, COALESCE(round(sum(gross_amount) FILTER (WHERE revenue_type = '01') / 1e6), 0)::bigint AS table_win, COALESCE(round(sum(gross_amount) FILTER (WHERE revenue_type = '02') / 1e6), 0)::bigint AS slot_win, \
                COALESCE(round(sum(gross_amount) FILTER (WHERE revenue_type = '03') / 1e6), 0)::bigint AS room, COALESCE(round(sum(gross_amount) FILTER (WHERE revenue_type IN ('04','05')) / 1e6), 0)::bigint AS rest \
           FROM dw.mv_revenue_month WHERE month_start >= date_trunc('month', $1::date) - interval '12 months' AND month_start < date_trunc('month', $1::date) GROUP BY month_start ORDER BY month_start",
        &[&today],
    )
    .await?;
    let labels: Vec<String> = months.iter().enumerate().map(|(i, m)| month_label(m.month, i == 0)).collect();
    let pick = |f: fn(&Month) -> i64| months.iter().map(|m| f(m).max(0)).collect::<Vec<_>>();
    let series = [
        Series { name: "테이블", class: "s1", values: pick(|m| m.table_win) },
        Series { name: "머신", class: "s4", values: pick(|m| m.slot_win) },
        Series { name: "객실", class: "s2", values: pick(|m| m.room) },
        Series { name: "식음·부대", class: "s3", values: pick(|m| m.rest) },
    ];
    let yesterday = grid(
        c,
        "SELECT p.short_name AS \"사업장\", k.visitor_count AS \"입장객|num\", k.table_drop AS \"테이블 드롭|won\", k.total_win AS \"카지노 매출|won\", round(100 * k.table_win / nullif(k.table_drop, 0), 1) AS \"테이블 홀드율|pct\", h.occupancy_rate AS \"객실 점유율|pct\", h.adr AS \"평균 객실료|won\", h.room_revenue AS \"객실 매출|won\", \
                CASE WHEN k.close_status = '03' THEN 'good 마감' ELSE 'warn 진행 중' END AS \"상태|tag\" \
           FROM resort.property p LEFT JOIN casino.casino_day k ON k.property_code = p.property_code AND k.business_date = $1::date - 1 LEFT JOIN hotel.hotel_day h ON h.property_code = p.property_code AND h.business_date = $1::date - 1 ORDER BY p.sort_order",
        &[&today],
    )
    .await?
    .titled("어제 실적");
    Ok(Stats { made: Instant::now(), day: today, totals, trend: stacked_columns(1100.0, &labels, &series, "백만원"), yesterday })
}

#[derive(Template)]
#[template(path = "staff/dashboard.html")]
struct Page {
    ui: Ui,
    greeting: String,
    tasks: Vec<Task>,
    now: Grid,
    stats: Option<Arc<Stats>>,
}

async fn show(State(state): State<AppState>, desk: Desk) -> AppResult {
    let stats = if desk.staff.can(Duty::Analysis) { Some(stats(&state, desk.ui.today).await?) } else { None };
    let c = state.pool.get().await?;
    let work: Work = one(&c, WORK, &[&desk.staff.property_code]).await?;
    let now = grid(
        &c,
        "SELECT p.short_name AS \"사업장\", (SELECT count(*) FROM casino.admission a WHERE a.property_code = p.property_code AND a.business_date = b.day AND a.decision = '01') AS \"입장|num\", (SELECT count(*) FROM casino.admission a WHERE a.property_code = p.property_code AND a.business_date = b.day AND a.decision = '02') AS \"거절|num\", \
                (SELECT count(DISTINCT s.table_id) FROM casino.play_session s WHERE s.property_code = p.property_code AND s.business_date = b.day AND s.table_id IS NOT NULL) AS \"손님 받은 테이블|num\", \
                CASE WHEN p.hotel_yn = 'Y' THEN (SELECT count(*) FROM hotel.stay s WHERE s.property_code = p.property_code AND s.stay_status = '01') END AS \"투숙 객실|num\", \
                CASE k.close_status WHEN '03' THEN 'good 확정' WHEN '02' THEN 'warn 마감 입력 중' ELSE 'off 영업 중' END AS \"카지노|tag\", \
                CASE WHEN n.audit_id IS NULL THEN 'off 호텔 없음' WHEN n.audit_status = '02' THEN 'good 감사 완료' WHEN n.started_at IS NOT NULL THEN 'warn 감사 중' ELSE 'off 감사 전' END AS \"호텔|tag\" \
           FROM resort.property p CROSS JOIN (SELECT common.fn_business_date() AS day) b LEFT JOIN casino.casino_day k ON k.property_code = p.property_code AND k.business_date = b.day LEFT JOIN hotel.night_audit n ON n.property_code = p.property_code AND n.business_date = b.day \
          WHERE $1::text IS NULL OR p.property_code = $1 ORDER BY p.sort_order",
        &[&desk.staff.property_code],
    )
    .await?
    .titled("오늘 지금까지");
    let place =
        desk.staff.property_code.as_deref().and_then(|p| state.codes.property(p)).map_or("모든 사업장", |p| p.full_name.as_str());
    render(Page {
        greeting: format!("{}, {}", place, desk.staff.role_name),
        tasks: tasks(&desk.staff, &work),
        now,
        stats,
        ui: desk.ui.titled("업무 현황"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn change_is_told_in_words() {
        assert_eq!(change(120, 100), "지난달 같은 기간보다 20% 늘었습니다");
        assert_eq!(change(50, 100), "지난달 같은 기간보다 50% 줄었습니다");
        assert_eq!(change(-50, -100), "지난달 같은 기간보다 50% 늘었습니다", "손실이 줄어도 늘었다고 말한다");
        assert_eq!(change(1, 0), "지난달 기록 없음");
    }
}

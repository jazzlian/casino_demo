//! 영업일 마감: 카지노 → 야간감사 → 카드 매입 → 준법 → 기금 → 인사 → 서베일런스 → 월말 → 전표 → DW → 다음 영업일 열기
//!
//! 하루치를 한 트랜잭션으로 처리한다. 중간에 실패하면 그날 마감 전체가 없던 일이 된다.
//! 화면에서 이미 확정한 카지노와 야간감사를 마친 호텔은 건너뛴다.

use anyhow::{Context, Result};
use chrono::{DateTime, Datelike, Days, NaiveDate, Utc};
use deadpool_postgres::{GenericClient, Transaction};

use super::{casino_close, hotel};
use crate::db::{all, exec, value};
use crate::error::{AppError, AppResult, rule};
use crate::row_struct;

pub struct Report {
    pub date: NaiveDate,
    pub next: NaiveDate,
}

struct Run<'a, 't> {
    tx: &'a Transaction<'t>,
    day: NaiveDate,
}

impl Run<'_, '_> {
    /// 끝난 단계를 배치 로그에 남긴다
    async fn log(&self, job: &str, started: DateTime<Utc>, count: i64) -> Result<()> {
        exec(
            self.tx,
            "INSERT INTO common.batch_job_log (job_name, business_date, started_at, ended_at, job_status, processed_count) VALUES ($1, $2, $3, clock_timestamp(), '01', $4)",
            &[&job, &self.day, &started, &count],
        )
        .await?;
        Ok(())
    }
    /// `SELECT 함수(오늘, 오늘)` 을 돌려 처리 건수를 받는다
    async fn count(&self, function: &str) -> Result<i64> {
        value(self.tx, &format!("SELECT COALESCE({function}($1::date, $1::date), 0)::bigint"), &[&self.day])
            .await
            .with_context(|| function.to_string())
    }
    /// 시뮬레이터 절차를 부른다
    async fn call(&self, statement: &str) -> Result<()> {
        exec(self.tx, statement, &[&self.day]).await.with_context(|| statement.to_string())?;
        Ok(())
    }
}

/// 지금 영업일을 마감하고 다음 영업일을 연다
pub async fn close_day(tx: &Transaction<'_>, user_id: &str) -> AppResult<Report> {
    // 다른 화면에서 마감하고 있으면 기다리지 않고 알려 준다
    if !value::<bool>(tx, "SELECT pg_try_advisory_xact_lock(hashtext('casino.close_day'))", &[]).await? {
        return rule("다른 곳에서 영업일을 마감하고 있습니다. 끝난 뒤 결과를 확인해 주세요.");
    }
    row_struct! {
        struct Open {
            business_date: NaiveDate,
            last_day: NaiveDate,
        }
    }
    let open: Open = all(
        tx,
        "SELECT business_date, (SELECT max(calendar_date) FROM common.calendar) AS last_day FROM common.business_day WHERE day_status = '01' FOR UPDATE",
        &[],
    )
    .await?
    .pop()
    .context("영업중인 날이 없습니다")?;
    let day = open.business_date;
    let next = day + Days::new(1);
    if next + Days::new(75) > open.last_day {
        return rule("데모 달력이 끝나 갑니다. 더 마감하려면 데이터를 새로 만들어 주세요.");
    }
    let run = Run { tx, day };

    let started = Utc::now();
    let mut n = close_casinos(&run, user_id).await?;
    run.log("BAT_CASINO_CLOSE", started, n).await?;

    let started = Utc::now();
    n = audit_hotels(&run, user_id).await?;
    run.log("BAT_NIGHT_AUDIT", started, n).await?;

    let started = Utc::now();
    n = run.count("integration.fn_build_card_settlement").await?;
    enqueue_daily(&run).await?;
    run.log("BAT_CARD_CAPTURE", started, n).await?;

    let started = Utc::now();
    n = run.count("compliance.fn_build_ctr").await? + run.count("compliance.fn_scan_aml").await?;
    run.log("BAT_CTR_AML", started, n).await?;

    let started = Utc::now();
    n = run.count("compliance.fn_accrue_levy").await?;
    run.log("BAT_LEVY", started, n).await?;

    let started = Utc::now();
    run.call("CALL sim.work_days($1::date, $1::date)").await?;
    run.call("CALL sim.machine_events($1::date, $1::date)").await?;
    run.call("CALL sim.recordings($1::date, $1::date)").await?;
    run.call("CALL sim.surveillance_alerts($1::date, $1::date)").await?;
    n = value(tx, "SELECT COALESCE(surveillance.fn_dispose_recordings($1::date), 0)::bigint", &[&next]).await?;
    run.log("BAT_SURVEILLANCE", started, n).await?;

    if next.month() != day.month() {
        let started = Utc::now();
        n = month_end(tx, day).await?;
        run.log("BAT_MONTH_END", started, n).await?;
    }

    let started = Utc::now();
    n = run.count("accounting.fn_post_day").await?;
    run.log("BAT_LEDGER", started, n).await?;

    let started = Utc::now();
    n = run.count("dw.fn_load").await?;
    exec(tx, "REFRESH MATERIALIZED VIEW CONCURRENTLY dw.mv_revenue_month", &[]).await?;
    exec(tx, "SELECT dw.fn_check_quality($1::date)", &[&day]).await?;
    run.log("BAT_DW", started, n).await?;

    let started = Utc::now();
    exec(
        tx,
        "UPDATE common.business_day SET day_status = '02', closed_at = now(), closed_by = $2 WHERE business_date = $1",
        &[&day, &user_id],
    )
    .await?;
    exec(tx, "INSERT INTO common.business_day (business_date, day_status, opened_at) VALUES ($1, '01', now())", &[&next]).await?;
    open_day(&Run { tx, day: next }).await?;
    run.log("BAT_DAY_OPEN", started, 1).await?;
    Ok(Report { date: day, next })
}

/// 확정하지 않은 카지노를 마저 마감한다. 화면에서 입력해 둔 값은 그대로 쓴다
async fn close_casinos(run: &Run<'_, '_>, user_id: &str) -> AppResult<i64> {
    let tx = run.tx;
    for p in casino_close::today_progress(tx).await?.iter().filter(|p| p.step() < 8) {
        let code = &p.property_code;
        if p.step() < 7 {
            casino_close::fill_rest(tx, code).await?;
        }
        exec(tx, "SELECT casino.fn_confirm_day($1::date, $1::date, $2::text, $3::text)", &[&run.day, code, &user_id]).await?;
    }
    Ok(value(tx, "SELECT COALESCE(sum(visitor_count), 0)::bigint FROM casino.casino_day WHERE business_date = $1", &[&run.day]).await?)
}

async fn audit_hotels(run: &Run<'_, '_>, user_id: &str) -> AppResult<i64> {
    row_struct! {
        struct House {
            code: String,
            name: String,
            hotel: bool,
            started: bool,
            done: bool,
        }
    }
    let tx = run.tx;
    let list: Vec<House> = all(
        tx,
        "SELECT p.property_code::text AS code, p.short_name AS name, p.hotel_yn = 'Y' AS hotel, a.started_at IS NOT NULL AS started, COALESCE(a.audit_status = '02', false) AS done \
           FROM resort.property p LEFT JOIN hotel.night_audit a ON a.property_code = p.property_code AND a.business_date = $1 ORDER BY p.sort_order",
        &[&run.day],
    )
    .await?;
    for h in &list {
        if !h.hotel {
            // 호텔이 없는 사업장도 라운지 매출은 있다
            exec(tx, "CALL sim.facility_sales($1::date, $1::date, $2::text)", &[&run.day, &h.code]).await?;
            continue;
        }
        if h.done {
            continue;
        }
        if !h.started {
            hotel::start_audit(tx, &h.code, user_id).await?;
        }
        hotel::finish_audit(tx, &h.code, user_id).await.map_err(|e| match e {
            AppError::Rule(m) => AppError::Rule(format!("{} 호텔 야간감사: {m}", h.name)),
            e => e,
        })?;
    }
    Ok(value(tx, "SELECT COALESCE(sum(rooms_sold), 0)::bigint FROM hotel.hotel_day WHERE business_date = $1", &[&run.day]).await?)
}

/// 하루에 한 번 주고받는 전문: 머신 미터, 카드 매입, 요금·재고
async fn enqueue_daily(run: &Run<'_, '_>) -> Result<()> {
    exec(
        run.tx,
        "SELECT count(integration.fn_enqueue(x.code, x.prop, x.key, x.body, x.src, x.id, $1::date)) FROM ( \
            SELECT 'SLOT-METER' AS code, property_code::text AS prop, 'METER-' || property_code || '-' || business_date AS key, jsonb_build_object('머신수', count(*), '코인인', sum(coin_in), '코인아웃', sum(coin_out), '지폐', sum(bill_in), '발권', sum(ticket_out)) AS body, 'METER' AS src, NULL::bigint AS id \
              FROM casino.machine_day WHERE business_date = $1 GROUP BY property_code, business_date \
            UNION ALL SELECT 'CARD-CAPTURE', property_code::text, 'CARD-' || property_code || '-' || business_date, jsonb_build_object('건수', approval_count, '금액', approval_amount), 'CARD', settlement_id FROM integration.card_settlement WHERE business_date = $1 \
            UNION ALL SELECT 'OTA-INVENTORY', property_code::text, 'INV-' || property_code || '-' || $1::date, jsonb_build_object('기간', $1::date || '~' || ($1::date + 365)), 'OTA', NULL FROM resort.property WHERE hotel_yn = 'Y') x",
        &[&run.day],
    )
    .await?;
    Ok(())
}

/// 월말: 감독기관 보고, 급여, 인건비 집계, 고객 가치, 3월이면 등급 심사, 다음 달 파티션
async fn month_end(tx: &Transaction<'_>, day: NaiveDate) -> Result<i64> {
    let month = day.with_day(1).context("달의 첫날")?;
    let mut n = 0;
    for function in ["compliance.fn_build_monthly_report", "hr.fn_build_payroll", "dw.fn_build_labor_month"] {
        n += value::<i64>(tx, &format!("SELECT COALESCE({function}($1::date, $1::date), 0)::bigint"), &[&month])
            .await
            .with_context(|| function.to_string())?;
    }
    n += value::<i64>(tx, "SELECT COALESCE(dw.fn_build_customer_value($1::date), 0)::bigint", &[&month]).await?;
    if day.month() == 3 {
        n += value::<i64>(tx, "SELECT customer.fn_review_tiers($1::date)", &[&day]).await?;
    }
    exec(tx, "SELECT common.fn_ensure_future_partitions(3)", &[]).await?;
    Ok(n)
}

/// 다음 영업일을 열고, 데모 데이터에서는 오후 3시까지의 영업을 만든다
async fn open_day(run: &Run<'_, '_>) -> Result<()> {
    let tx = run.tx;
    exec(
        tx,
        "UPDATE customer.exclusion SET exclusion_status = '02', released_by = 'SYSTEM', released_at = common.fn_business_now() WHERE exclusion_status = '01' AND end_date < $1",
        &[&run.day],
    )
    .await?;
    for call in [
        "CALL sim.fx_rates($1::date, $1::date)",
        "CALL sim.expire_tickets($1::date, $1::date)",
        "CALL sim.open_casino($1::date)",
        "CALL sim.casino_play($1::date, $1::date, 0, 9)",
        "CALL sim.settle_markers($1::date, $1::date)",
        "CALL sim.hotel_depart($1::date, 0.85)",
        "CALL sim.settle_folios($1::date, $1::date)",
        "CALL sim.clean_rooms($1::date, 0.70)",
        "CALL sim.hotel_book($1::date, 1, true)",
        "CALL sim.approve_comps($1::date, $1::date)",
        "CALL sim.hotel_arrive($1::date, 0.35)",
        "SELECT hotel.fn_roll_ledger($1::date, $1::date)",
        "SELECT casino.fn_refresh_table_day($1::date, $1::date)",
        "SELECT cage.fn_refresh_cage_day($1::date, $1::date)",
    ] {
        run.call(call).await?;
    }
    for ahead in 1..=60_i32 {
        let fill = 0.86 * (1.0 - f64::from(ahead) / 72.0);
        exec(tx, "CALL sim.hotel_book($1::date + $2::int, $3::float8, true)", &[&run.day, &ahead, &fill]).await?;
    }
    run.call("CALL sim.surveillance_alerts($1::date, $1::date, ($1::date + interval '15 hours')::timestamptz)").await?;
    exec(
        tx,
        "SELECT integration.fn_enqueue('FX-RATE', NULL, 'FX-' || rate_date, jsonb_object_agg(currency_code, base_rate), 'FX', NULL, rate_date) FROM cage.fx_rate WHERE rate_date = $1 GROUP BY rate_date",
        &[&run.day],
    )
    .await?;
    Ok(())
}

row_struct! {
    pub struct Job {
        pub job_name: String,
        pub business_date: NaiveDate,
        pub status_name: String,
        pub count: Option<i64>,
        pub seconds: f64,
    }
}

impl Job {
    /// 배치 작업 이름을 사람이 읽는 말로 바꾼다
    pub fn label(&self) -> &str {
        match self.job_name.as_str() {
            "BAT_CASINO_CLOSE" => "카지노 마감 확정",
            "BAT_NIGHT_AUDIT" => "호텔 야간감사",
            "BAT_CARD_CAPTURE" => "카드 매입과 하루 전문",
            "BAT_CTR_AML" => "고액현금거래, 의심거래 탐지",
            "BAT_LEVY" => "기금과 개별소비세 적립",
            "BAT_SURVEILLANCE" => "녹화 등록과 기한 지난 영상 파기",
            "BAT_MONTH_END" => "월말: 감독기관 보고, 급여, 고객가치",
            "BAT_LEDGER" => "전표 만들기",
            "BAT_DW" => "DW 적재와 품질 점검",
            "BAT_DAY_OPEN" => "다음 영업일 열기",
            other => other,
        }
    }
}

/// 최근 마감의 단계별 결과. 새로운 날짜부터
pub async fn recent_jobs(c: &impl GenericClient, limit: i64) -> Result<Vec<Job>> {
    all(
        c,
        "SELECT job_name, business_date, common.fn_code_name('JOB_STATUS', job_status) AS status_name, processed_count AS count, COALESCE(extract(epoch FROM ended_at - started_at), 0)::float8 AS seconds \
           FROM common.batch_job_log ORDER BY business_date DESC, started_at DESC, job_log_id DESC LIMIT $1",
        &[&limit],
    )
    .await
}

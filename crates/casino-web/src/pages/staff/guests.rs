//! 고객 조회, 출입제한, 콤프, 고객확인, 응대 기록

use askama::Template;
use axum::extract::{Path, Query, State};
use axum::{Form, Router, routing};

use super::done;
use crate::AppState;
use crate::auth::{ClientIp, Duty, Look, log_access};
use crate::db::{begin, exec};
use crate::domain::guest::{self, Profile};
use crate::domain::{Input, Params, param};
use crate::error::{AppError, AppResult, rule};
use crate::grid::{Grid, grid};
use crate::view::{Desk, Opt, Ui, filters, options, render};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/staff/guests", routing::get(list))
        .route("/staff/guests/{id}", routing::get(show))
        .route("/staff/guests/{id}/document", routing::post(document))
        .route("/staff/guests/{id}/{action}", routing::post(act))
        .route("/staff/exclusions/{id}/release", routing::post(release))
}

#[derive(Template)]
#[template(path = "staff/guests.html")]
struct ListPage {
    ui: Ui,
    query: String,
    found: Option<Grid>,
    leaving: Grid,
    segments: Grid,
    exclusions: Grid,
}

async fn list(State(state): State<AppState>, desk: Desk, Query(params): Query<Params>) -> AppResult {
    desk.staff.require(Duty::Guests)?;
    let query = params.get("q").map_or("", |q| q.trim()).to_string();
    let c = state.pool.get().await?;
    let found = if query.is_empty() {
        None
    } else {
        let sql = format!(
            "SELECT '/staff/guests/' || c.customer_id || ' ' || c.customer_no AS \"고객번호|link\", c.customer_name AS \"성명\", n.country_name AS \"국적\", c.birth_date AS \"생년월일\", COALESCE(t.tier_name, '') AS \"등급\", CASE WHEN c.casino_yn = 'Y' THEN '카지노' ELSE '호텔' END AS \"구분\", \
                    CASE c.customer_status WHEN '01' THEN 'good ' ELSE 'off ' END || common.fn_code_name('CUSTOMER_STATUS', c.customer_status) AS \"상태|tag\" {}",
            super::admission::SEARCH
        );
        Some(grid(&c, &sql, &[&query, &state.vault.lookup(&query)]).await?.or("찾는 고객이 없습니다."))
    };
    let segments = grid(
        &c,
        "SELECT common.fn_code_name('VALUE_SEGMENT', segment_code) AS \"고객군\", count(*) AS \"고객|num\", round(avg(visit_count), 1) AS \"1년 방문\", sum(theo_win) AS \"이론매출|won\", round(100 * sum(theo_win) / sum(sum(theo_win)) OVER (), 1) AS \"비중|pct\" FROM dw.customer_value WHERE snapshot_month = (SELECT max(snapshot_month) FROM dw.customer_value) GROUP BY segment_code ORDER BY segment_code",
        &[],
    )
    .await?
    .titled("고객군");
    let leaving = grid(
        &c,
        "SELECT '/staff/guests/' || c.customer_id || ' ' || c.customer_no AS \"고객번호|link\", c.customer_name AS \"성명\", n.country_name AS \"국적\", t.tier_name AS \"등급\", v.last_visit_date AS \"마지막 방문\", v.visit_count AS \"방문|num\", v.theo_win AS \"이론매출|won\", h.user_name AS \"담당 호스트\" \
           FROM dw.customer_value v JOIN customer.customer c USING (customer_id) JOIN common.country n ON n.country_code = c.nationality_code JOIN customer.membership m USING (customer_id) JOIN customer.tier t USING (tier_code) LEFT JOIN common.app_user h ON h.user_id = m.host_user_id \
          WHERE v.snapshot_month = (SELECT max(snapshot_month) FROM dw.customer_value) AND v.segment_code = '04' AND c.marketing_yn = 'Y' \
            AND NOT EXISTS (SELECT 1 FROM casino.admission a WHERE a.customer_id = v.customer_id AND a.business_date > v.last_visit_date AND a.decision = '01') ORDER BY v.theo_win DESC LIMIT 15",
        &[],
    )
    .await?
    .titled("연락할 고객: 씀씀이가 컸는데 석 달 넘게 오지 않음")
    .or("이탈 위험 고객이 없습니다.");
    let exclusions = grid(
        &c,
        "SELECT '/staff/guests/' || c.customer_id || ' ' || c.customer_no AS \"고객번호|link\", common.fn_code_name('EXCLUSION_TYPE', e.exclusion_type) AS \"사유\", COALESCE(e.property_code, '전 사업장') AS \"범위\", e.start_date AS \"시작\", e.end_date AS \"끝\" FROM customer.exclusion e JOIN customer.customer c USING (customer_id) \
          WHERE e.exclusion_status = '01' AND e.end_date <= common.fn_business_date() + 30 ORDER BY e.end_date LIMIT 20",
        &[],
    )
    .await?
    .titled("30일 안에 끝나는 출입제한")
    .or("곧 끝나는 출입제한이 없습니다.");
    render(ListPage { ui: desk.ui.titled("고객 조회"), query, found, leaving, segments, exclusions })
}

#[derive(Template)]
#[template(path = "staff/guest.html")]
struct ShowPage {
    ui: Ui,
    g: Profile,
    documents: Grid,
    exclusions: Vec<Exclusion>,
    /// 모든 사업장에 들어올 수 없다
    barred: bool,
    /// 이 직원이 일하는 곳에 들어올 수 없어 콤프를 줄 수 없다
    no_comp: bool,
    visits: Grid,
    stays: Grid,
    comps: Grid,
    kyc: Grid,
    notes: Grid,
    kinds: Vec<Opt>,
    comp_types: Vec<Opt>,
    properties: Vec<Opt>,
    risks: Vec<Opt>,
    categories: Vec<Opt>,
    host_limit: i64,
    may_comp: bool,
    may_kyc: bool,
    compliance: bool,
    opened: Option<String>,
}

crate::row_struct! {
    struct Exclusion {
        exclusion_id: i64,
        kind_code: String,
        kind: String,
        scope: Option<String>,
        start: chrono::NaiveDate,
        end: Option<chrono::NaiveDate>,
        reason: Option<String>,
        active: bool,
        today: chrono::NaiveDate,
    }
}

impl Exclusion {
    /// 해제 단추 대신 보여 줄 까닭
    fn locked(&self, compliance: &bool) -> Option<String> {
        guest::locked(&self.kind_code, self.start, self.today, *compliance)
    }
}

async fn page(state: &AppState, desk: Desk, id: i64, opened: Option<String>) -> AppResult {
    let c = state.pool.get().await?;
    let g = guest::profile(&c, id).await?.ok_or(AppError::NotFound)?;
    let args: &[&(dyn tokio_postgres::types::ToSql + Sync)] = &[&id];
    let documents = grid(&c, "SELECT common.fn_code_name('DOCUMENT_TYPE', document_type) AS \"종류\", document_no_masked AS \"번호\", expiry_date AS \"유효기간\", verified_at AS \"확인\" FROM customer.identity_document WHERE customer_id = $1 ORDER BY expiry_date DESC", args).await?.titled("신분증").or("등록된 신분증이 없습니다.");
    let exclusions: Vec<Exclusion> = crate::db::all(&c, "SELECT exclusion_id, exclusion_type AS kind_code, common.fn_business_date() AS today, common.fn_code_name('EXCLUSION_TYPE', exclusion_type) AS kind, property_code::text AS scope, start_date AS start, end_date AS \"end\", reason, exclusion_status = '01' AND COALESCE(end_date, DATE 'infinity') >= common.fn_business_date() AS active FROM customer.exclusion WHERE customer_id = $1 ORDER BY start_date DESC, exclusion_id DESC", args).await?;
    let visits = grid(&c, "SELECT a.business_date AS \"영업일\", p.short_name AS \"사업장\", count(s.session_id) AS \"게임|num\", COALESCE(sum(s.cash_in), 0) AS \"낸 현금|won\", COALESCE(sum(s.turnover), 0) AS \"총베팅액|won\", COALESCE(sum(s.theo_win), 0) AS \"이론매출|won\", COALESCE(sum(s.casino_win), 0) AS \"실제매출|won\" FROM casino.admission a JOIN resort.property p USING (property_code) LEFT JOIN casino.play_session s ON s.admission_id = a.admission_id AND s.business_date = a.business_date WHERE a.customer_id = $1 AND a.decision = '01' AND a.business_date > common.fn_business_date() - 365 GROUP BY a.admission_id, a.business_date, p.short_name ORDER BY a.business_date DESC, a.admitted_at DESC LIMIT 12", args).await?.titled("카지노 방문").or("최근 1년 카지노 방문이 없습니다.");
    let stays = grid(&c, "SELECT p.short_name AS \"호텔\", t.type_name AS \"객실\", r.arrival_date AS \"도착\", r.departure_date - r.arrival_date AS \"박|num\", common.fn_code_name('RESERVATION_CHANNEL', r.channel_code) AS \"채널\", r.room_amount AS \"객실료|won\", common.fn_code_name('RESERVATION_STATUS', r.reservation_status) AS \"상태\" FROM hotel.reservation r JOIN resort.property p USING (property_code) JOIN hotel.room_type t USING (room_type_id) WHERE r.customer_id = $1 ORDER BY r.arrival_date DESC LIMIT 10", args).await?.titled("호텔").or("호텔 이용 기록이 없습니다.");
    let comps = grid(&c, "SELECT k.issued_date AS \"발급일\", k.comp_no AS \"번호\", common.fn_code_name('COMP_TYPE', k.comp_type) AS \"종류\", k.amount AS \"금액|won\", a.user_name AS \"발급\", b.user_name AS \"승인\", common.fn_code_name('COMP_STATUS', k.comp_status) AS \"상태\" FROM customer.comp k LEFT JOIN common.app_user a ON a.user_id = k.issued_by LEFT JOIN common.app_user b ON b.user_id = k.approved_by WHERE k.customer_id = $1 ORDER BY k.issued_date DESC, k.comp_id DESC LIMIT 10", args).await?.titled("콤프").or("발급한 콤프가 없습니다.");
    let kyc = grid(&c, "SELECT k.reviewed_date AS \"확인일\", common.fn_code_name('KYC_TYPE', k.review_type) AS \"구분\", common.fn_code_name('RISK_GRADE', k.risk_grade) AS \"위험등급\", k.fund_source AS \"자금 출처\", k.next_review_date AS \"다음 확인\", u.user_name AS \"담당\" FROM compliance.kyc_review k LEFT JOIN common.app_user u ON u.user_id = k.reviewed_by WHERE k.customer_id = $1 ORDER BY k.reviewed_date DESC, k.review_id DESC LIMIT 5", args).await?.titled("고객확인").or("고객확인 기록이 없습니다.");
    let notes = grid(&c, "SELECT n.contact_at AS \"때\", common.fn_code_name('CONTACT_CHANNEL', n.channel_code) AS \"채널\", common.fn_code_name('NOTE_CATEGORY', n.category_code) AS \"분류\", n.summary AS \"내용\", u.user_name AS \"담당\" FROM customer.service_note n LEFT JOIN common.app_user u ON u.user_id = n.handler_user_id WHERE n.customer_id = $1 ORDER BY n.contact_at DESC LIMIT 10", args).await?.titled("응대 기록").or("응대 기록이 없습니다.");
    render(ShowPage {
        host_limit: param(&c, "COMP_HOST_LIMIT").await? as i64,
        kinds: state.codes.options("EXCLUSION_TYPE", "01"),
        comp_types: state.codes.options("COMP_TYPE", "02"),
        properties: options(state.codes.properties.iter().filter(|p| desk.staff.at(&p.code)).map(|p| (&p.code, &p.name)), ""),
        risks: state.codes.options("RISK_GRADE", g.risk.as_deref().unwrap_or("01")),
        categories: state.codes.options("NOTE_CATEGORY", "01"),
        may_comp: g.casino_member && desk.staff.can_comp(),
        may_kyc: g.casino_member && desk.staff.can(Duty::Compliance),
        compliance: desk.staff.can(Duty::Compliance),
        ui: desk.ui.titled("고객 정보"),
        g,
        documents,
        barred: exclusions.iter().any(|e| e.active && e.scope.is_none()),
        no_comp: exclusions.iter().any(|e| e.active && (e.scope.is_none() || e.scope == desk.staff.property_code)),
        exclusions,
        visits,
        stays,
        comps,
        kyc,
        notes,
        opened,
    })
}

async fn show(State(state): State<AppState>, desk: Desk, Path(id): Path<i64>, ClientIp(ip): ClientIp) -> AppResult {
    desk.staff.require(Duty::Guests)?;
    let staff = desk.staff.clone();
    let response = page(&state, desk, id, None).await?;
    log_access(
        &state,
        &staff,
        Look { customer_id: Some(id), kind: "01", purpose: if staff.can(Duty::Compliance) { "04" } else { "06" }, menu: "guests" },
        ip,
    )
    .await?;
    Ok(response)
}

/// 신분증 번호를 풀어 본다. 준법감시만 할 수 있고, 볼 때마다 따로 기록한다
async fn document(State(state): State<AppState>, desk: Desk, Path(id): Path<i64>, ClientIp(ip): ClientIp) -> AppResult {
    desk.staff.require(Duty::Compliance)?;
    let staff = desk.staff.clone();
    let c = state.pool.get().await?;
    let sealed: Option<Vec<u8>> = crate::db::value_opt(
        &c,
        "SELECT document_no_enc FROM customer.identity_document WHERE customer_id = $1 ORDER BY expiry_date DESC LIMIT 1",
        &[&id],
    )
    .await?;
    drop(c);
    let Some(sealed) = sealed else { return rule("등록된 신분증이 없습니다.") };
    let plain = state.vault.open(&sealed).map_err(|e| AppError::Rule(e.to_string()))?;
    // 번호를 보여 주기 전에 기록부터 남긴다
    log_access(&state, &staff, Look { customer_id: Some(id), kind: "02", purpose: "04", menu: "guests" }, ip).await?;
    page(&state, desk, id, Some(plain)).await
}

async fn act(State(state): State<AppState>, desk: Desk, Path((id, action)): Path<(i64, String)>, Form(params): Form<Params>) -> AppResult {
    desk.staff.require(Duty::Guests)?;
    let input = Input(&params);
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    let code = match action.as_str() {
        "exclude" => guest::exclude(&tx, &state.codes, &input, id, &desk.staff).await.map(|()| "excluded")?,
        "comp" => {
            if !desk.staff.can_comp() {
                return Err(AppError::Forbidden);
            }
            guest::issue_comp(&tx, &state.codes, &input, id, &desk.staff).await.map(|()| "comped")?
        }
        "kyc" => {
            desk.staff.require(Duty::Compliance)?;
            guest::review_kyc(&tx, &state.codes, &input, id, &desk.staff.user_id).await.map(|()| "kyc")?
        }
        "note" => {
            let category = input.code(&state.codes, "NOTE_CATEGORY", "category", "분류")?;
            let summary = input.text("summary", "내용", 500)?;
            exec(
                &tx,
                "INSERT INTO customer.service_note (customer_id, contact_at, channel_code, category_code, summary, handler_user_id) VALUES ($1, common.fn_business_now(), '01', $2, $3, $4)",
                &[&id, &category, &summary, &desk.staff.user_id],
            )
            .await?;
            "noted"
        }
        _ => return rule("없는 처리입니다."),
    };
    tx.commit().await?;
    done(format!("/staff/guests/{id}"), code)
}

async fn release(State(state): State<AppState>, desk: Desk, Path(id): Path<i64>) -> AppResult {
    desk.staff.require(Duty::Guests)?;
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    let customer = guest::release(&tx, id, &desk.staff).await?;
    tx.commit().await?;
    done(format!("/staff/guests/{customer}"), "released")
}

//! 단가관리: 품목별 공급사 단가, 단가변경 결재, 발주 점검, 메뉴 원가

use askama::Template;
use axum::extract::{Path, Query, State};
use axum::{Form, Router, routing};
use chrono::NaiveDate;

use super::done;
use crate::AppState;
use crate::auth::Duty;
use crate::db::{all, begin, exec, opt};
use crate::domain::{Input, Params, param};
use crate::error::{AppError, AppResult, rule};
use crate::grid::{Grid, grid};
use crate::row_struct;
use crate::view::{Desk, Opt, Ui, comma, filters, render};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/staff/pricing", routing::get(home))
        .route("/staff/pricing/items/{id}", routing::get(item).post(request))
        .route("/staff/pricing/changes/{id}", routing::post(decide))
        .route("/staff/pricing/orders/{id}/receive", routing::post(receive))
}

row_struct! {
    struct Change {
        change_id: i64,
        item_id: i32,
        item_name: String,
        supplier_name: String,
        current: i64,
        proposed: i64,
        rate: f64,
        apply_from: NaiveDate,
        reason: Option<String>,
        requester: Option<String>,
        requested_by: String,
        menu_effect: i64,
    }
}

row_struct! {
    struct Order {
        po_id: i64,
        po_no: String,
        property_name: String,
        supplier_name: String,
        ordered: NaiveDate,
        amount: i64,
    }
}

#[derive(Template)]
#[template(path = "staff/pricing.html")]
struct HomePage {
    ui: Ui,
    changes: Vec<Change>,
    limit: f64,
    category: Vec<Opt>,
    items: Grid,
    deviations: Grid,
    menus: Grid,
    orders: Vec<Order>,
    executive: bool,
    me: String,
}

async fn home(State(state): State<AppState>, desk: Desk, Query(params): Query<Params>) -> AppResult {
    desk.staff.require(Duty::Pricing)?;
    let category = params.get("category").filter(|s| state.codes.has("ITEM_CATEGORY", s)).cloned().unwrap_or_else(|| "01".into());
    let c = state.pool.get().await?;
    let changes = all(
        &c,
        "SELECT c.change_id::bigint AS change_id, i.item_id, i.item_name, s.supplier_name, c.current_price::bigint AS current, c.proposed_price::bigint AS proposed, c.change_rate::float8 AS rate, c.apply_from, c.reason, u.user_name AS requester, c.requested_by, \
                COALESCE((SELECT round(sum(r.quantity * (c.proposed_price - c.current_price))) FROM pricing.recipe_line r WHERE r.item_id = c.item_id), 0)::bigint AS menu_effect \
           FROM pricing.price_change c JOIN pricing.item i USING (item_id) JOIN pricing.supplier s USING (supplier_id) LEFT JOIN common.app_user u ON u.user_id = c.requested_by WHERE c.change_status = '01' ORDER BY c.requested_at",
        &[],
    )
    .await?;
    let items = grid(
        &c,
        "SELECT '/staff/pricing/items/' || i.item_id || ' ' || i.item_name AS \"품목|link\", i.item_code AS \"품목코드\", i.unit_name AS \"단위\", count(*) AS \"공급사|num\", min(a.unit_price) AS \"가장 싼 단가|won\", max(a.unit_price) AS \"가장 비싼 단가|won\", \
                (SELECT s.supplier_name FROM pricing.price_agreement x JOIN pricing.supplier s USING (supplier_id) WHERE x.item_id = i.item_id AND x.valid_from <= common.fn_business_date() AND COALESCE(x.valid_to, DATE 'infinity') >= common.fn_business_date() ORDER BY x.unit_price, x.agreement_id LIMIT 1) AS \"가장 싼 공급사\" \
           FROM pricing.item i JOIN pricing.price_agreement a USING (item_id) WHERE i.category_code = $1 AND i.item_status = '01' AND a.valid_from <= common.fn_business_date() AND COALESCE(a.valid_to, DATE 'infinity') >= common.fn_business_date() GROUP BY i.item_id ORDER BY i.item_code",
        &[&category],
    )
    .await?;
    let deviations = grid(
        &c,
        "SELECT order_date AS \"발주일\", po_no AS \"발주번호\", property_code AS \"사업장\", supplier_name AS \"공급사\", item_name AS \"품목\", contract_price AS \"계약단가|won\", order_price AS \"발주단가|won\", deviation_rate AS \"차이|pct\", over_amount AS \"더 준 금액|won\" FROM pricing.v_price_deviation WHERE order_date > common.fn_business_date() - 180 AND ($1::text IS NULL OR property_code = $1) ORDER BY over_amount DESC LIMIT 15",
        &[&desk.staff.property_code],
    )
    .await?
    .titled("계약단가와 다르게 산 발주(180일)")
    .or("계약단가대로 샀습니다.");
    let menus = grid(
        &c,
        "SELECT f.facility_name AS \"업장\", m.menu_name AS \"메뉴\", m.sale_price AS \"판매가|won\", round(sum(r.quantity * p.price)) AS \"표준원가|won\", round(100 * sum(r.quantity * p.price) / m.sale_price, 1) AS \"원가율|pct\", CASE WHEN sum(r.quantity * p.price) / m.sale_price > 0.38 THEN 'warn 다시 보기' ELSE 'good 적정' END AS \"판정|tag\" \
           FROM pricing.menu m JOIN resort.facility f USING (facility_id) JOIN pricing.recipe_line r USING (menu_id) JOIN LATERAL (SELECT min(unit_price) AS price FROM pricing.price_agreement a WHERE a.item_id = r.item_id AND a.valid_from <= common.fn_business_date() AND COALESCE(a.valid_to, DATE 'infinity') >= common.fn_business_date()) p ON true \
          GROUP BY f.facility_id, m.menu_id ORDER BY 5 DESC",
        &[],
    )
    .await?
    .titled("메뉴 원가율");
    let orders = all(
        &c,
        "SELECT o.po_id::bigint AS po_id, o.po_no, p.short_name AS property_name, s.supplier_name, o.order_date AS ordered, sum(l.line_amount)::bigint AS amount FROM pricing.purchase_order o JOIN pricing.purchase_order_line l USING (po_id) JOIN pricing.supplier s USING (supplier_id) JOIN resort.property p USING (property_code) \
          WHERE o.po_status = '01' AND ($1::text IS NULL OR o.property_code = $1) GROUP BY o.po_id, p.short_name, s.supplier_name ORDER BY o.order_date, o.po_id LIMIT 20",
        &[&desk.staff.property_code],
    )
    .await?;
    render(HomePage {
        limit: param(&c, "PRICE_APPROVAL_RATE").await?,
        executive: desk.staff.can(Duty::Executive),
        me: desk.staff.user_id.clone(),
        category: state.codes.options("ITEM_CATEGORY", &category),
        ui: desk.ui.titled("단가관리"),
        changes,
        items,
        deviations,
        menus,
        orders,
    })
}

row_struct! {
    struct Item {
        item_id: i32,
        item_code: String,
        item_name: String,
        unit_name: String,
        category: String,
    }
}

row_struct! {
    struct Price {
        supplier_id: i32,
        supplier_name: String,
        price: i64,
        since: NaiveDate,
        yearly: Option<f64>,
    }
}

#[derive(Template)]
#[template(path = "staff/price_item.html")]
struct ItemPage {
    ui: Ui,
    i: Item,
    prices: Vec<Price>,
    history: Grid,
    recipes: Grid,
    changes: Grid,
    limit: f64,
}

async fn item(State(state): State<AppState>, desk: Desk, Path(id): Path<i32>) -> AppResult {
    desk.staff.require(Duty::Pricing)?;
    let c = state.pool.get().await?;
    let i: Item = opt(&c, "SELECT item_id, item_code, item_name, unit_name, common.fn_code_name('ITEM_CATEGORY', category_code) AS category FROM pricing.item WHERE item_id = $1", &[&id]).await?.ok_or(AppError::NotFound)?;
    let prices = all(
        &c,
        "SELECT a.supplier_id, s.supplier_name, a.unit_price::bigint AS price, a.valid_from AS since, \
                (100 * (a.unit_price / (SELECT x.unit_price FROM pricing.price_agreement x WHERE x.item_id = a.item_id AND x.supplier_id = a.supplier_id AND x.valid_from <= common.fn_business_date() - 365 AND COALESCE(x.valid_to, DATE 'infinity') >= common.fn_business_date() - 365 LIMIT 1) - 1))::float8 AS yearly \
           FROM pricing.price_agreement a JOIN pricing.supplier s USING (supplier_id) WHERE a.item_id = $1 AND a.valid_from <= common.fn_business_date() AND COALESCE(a.valid_to, DATE 'infinity') >= common.fn_business_date() ORDER BY a.unit_price, a.agreement_id",
        &[&id],
    )
    .await?;
    let history = grid(&c, "SELECT s.supplier_name AS \"공급사\", a.unit_price AS \"단가|won\", a.valid_from AS \"적용 시작\", a.valid_to AS \"적용 끝\", round(100 * (a.unit_price / lag(a.unit_price) OVER (PARTITION BY a.supplier_id ORDER BY a.valid_from) - 1), 1) AS \"변동|pct\", u.user_name AS \"승인\" FROM pricing.price_agreement a JOIN pricing.supplier s USING (supplier_id) LEFT JOIN common.app_user u ON u.user_id = a.approved_by WHERE a.item_id = $1 ORDER BY a.valid_from DESC, s.supplier_name LIMIT 24", &[&id]).await?.titled("단가 이력");
    let recipes = grid(&c, "SELECT f.facility_name AS \"업장\", m.menu_name AS \"메뉴\", r.quantity AS \"1인분 소요량\", m.sale_price AS \"판매가|won\" FROM pricing.recipe_line r JOIN pricing.menu m USING (menu_id) JOIN resort.facility f USING (facility_id) WHERE r.item_id = $1 ORDER BY f.facility_id, m.menu_id", &[&id]).await?.titled("이 품목을 쓰는 메뉴").or("메뉴에 쓰지 않는 품목입니다.");
    let changes = grid(&c, "SELECT c.requested_at AS \"신청\", s.supplier_name AS \"공급사\", c.current_price AS \"이전|won\", c.proposed_price AS \"신청 단가|won\", c.change_rate AS \"변동|pct\", CASE c.change_status WHEN '01' THEN 'warn ' WHEN '02' THEN 'good ' ELSE 'bad ' END || common.fn_code_name('PRICE_CHANGE_STATUS', c.change_status) AS \"상태|tag\", u.user_name AS \"결재\", c.decision_note AS \"의견\" FROM pricing.price_change c JOIN pricing.supplier s USING (supplier_id) LEFT JOIN common.app_user u ON u.user_id = c.decided_by WHERE c.item_id = $1 ORDER BY c.requested_at DESC LIMIT 10", &[&id]).await?.titled("단가변경 신청").or("단가변경 신청이 없습니다.");
    render(ItemPage {
        limit: param(&c, "PRICE_APPROVAL_RATE").await?,
        ui: desk.ui.titled(i.item_name.clone()),
        i,
        prices,
        history,
        recipes,
        changes,
    })
}

async fn request(State(state): State<AppState>, desk: Desk, Path(id): Path<i32>, Form(params): Form<Params>) -> AppResult {
    desk.staff.require(Duty::Pricing)?;
    let input = Input(&params);
    let supplier = input.id32("supplier")?;
    let price = input.won("price", "새 단가", 1)?;
    let from = input.date("apply_from", "적용일")?;
    let reason = input.text("reason", "사유", 300)?;
    if from <= desk.ui.today {
        return rule("적용일은 내일부터 고를 수 있습니다.");
    }
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    crate::domain::queue_up(&tx, &format!("price:{id}:{supplier}")).await?;
    if crate::db::value::<bool>(
        &tx,
        "SELECT EXISTS (SELECT 1 FROM pricing.price_change WHERE item_id = $1 AND supplier_id = $2 AND change_status = '01')",
        &[&id, &supplier],
    )
    .await?
    {
        return rule("결재를 기다리는 신청이 이미 있습니다.");
    }
    let n = exec(
        &tx,
        "INSERT INTO pricing.price_change (item_id, supplier_id, current_price, proposed_price, apply_from, reason, change_status, requested_by, requested_at) \
         SELECT item_id, supplier_id, unit_price, $3::bigint, $4, $5, '01', $6, common.fn_business_now() FROM pricing.price_agreement \
          WHERE item_id = $1 AND supplier_id = $2 AND valid_from <= common.fn_business_date() AND valid_to IS NULL AND unit_price <> $3::bigint",
        &[&id, &supplier, &price, &from, &reason, &desk.staff.user_id],
    )
    .await?;
    if n == 0 {
        return rule("지금 단가와 같거나, 단가가 이미 바뀔 예정인 공급사입니다.");
    }
    tx.commit().await?;
    done(format!("/staff/pricing/items/{id}"), "requested")
}

async fn decide(State(state): State<AppState>, desk: Desk, Path(id): Path<i64>, Form(params): Form<Params>) -> AppResult {
    desk.staff.require(Duty::Pricing)?;
    let input = Input(&params);
    let approve = input.get("decision") == "approve";
    let note = input.opt("note");
    if !approve && note.is_none() {
        return rule("반려하는 까닭을 적어 주세요.");
    }
    row_struct! {
        struct Asked {
            item_id: i32,
            supplier_id: i32,
            proposed: i64,
            rate: f64,
            apply_from: NaiveDate,
            requested_by: String,
        }
    }
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    let a: Asked = opt(&tx, "SELECT item_id, supplier_id, proposed_price::bigint AS proposed, change_rate::float8 AS rate, apply_from, requested_by FROM pricing.price_change WHERE change_id::bigint = $1 AND change_status = '01' FOR UPDATE", &[&id]).await?.ok_or_else(|| AppError::Rule("이미 결재한 신청입니다.".into()))?;
    if a.requested_by == desk.staff.user_id {
        return rule("자기가 올린 신청은 다른 사람이 결재해야 합니다.");
    }
    let limit = param(&tx, "PRICE_APPROVAL_RATE").await?;
    if approve && a.rate > limit && !desk.staff.can(Duty::Executive) {
        return rule(format!("{limit}% 넘게 올리는 신청은 경영진이 결재합니다."));
    }
    let status = if approve { "02" } else { "03" };
    exec(&tx, "UPDATE pricing.price_change SET change_status = $2, decided_by = $3, decided_at = common.fn_business_now(), decision_note = $4 WHERE change_id::bigint = $1", &[&id, &status, &desk.staff.user_id, &note]).await?;
    if approve {
        // 적용일이 지난 신청은 내일부터 적용한다. 앞 단가는 그 전날까지로 닫아 기간이 겹치지 않게 한다
        let from = a.apply_from.max(desk.ui.today + chrono::Days::new(1));
        exec(
            &tx,
            "UPDATE pricing.price_agreement SET valid_to = $3::date - 1 WHERE item_id = $1 AND supplier_id = $2 AND valid_to IS NULL",
            &[&a.item_id, &a.supplier_id, &from],
        )
        .await?;
        exec(
            &tx,
            "INSERT INTO pricing.price_agreement (item_id, supplier_id, unit_price, valid_from, approved_by) VALUES ($1, $2, $3::bigint, $4, $5)",
            &[&a.item_id, &a.supplier_id, &a.proposed, &from, &desk.staff.user_id],
        )
        .await?;
    }
    tx.commit().await?;
    tracing::info!("단가변경 {id} {}원 {}", comma(a.proposed), if approve { "승인" } else { "반려" });
    done("/staff/pricing", if approve { "approved" } else { "rejected" })
}

async fn receive(State(state): State<AppState>, desk: Desk, Path(id): Path<i64>) -> AppResult {
    desk.staff.require(Duty::Pricing)?;
    let mut c = state.pool.get().await?;
    let tx = begin(&mut c, &desk.staff.user_id).await?;
    let property: Option<String> = crate::db::value_opt(&tx, "UPDATE pricing.purchase_order SET po_status = '02', receive_date = common.fn_business_date() WHERE po_id = $1 AND po_status = '01' RETURNING property_code::text", &[&id]).await?;
    let Some(p) = property else { return rule("이미 입고했거나 취소한 발주입니다.") };
    desk.staff.require_at(Duty::Pricing, &p)?;
    tx.commit().await?;
    done("/staff/pricing#orders", "received")
}

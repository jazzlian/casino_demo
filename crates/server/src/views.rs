//! 조회 API. 화면별 SQL 을 이름으로 등록하고 JSON 배열로 돌려준다.
//! 모든 SQL 은 p(prop, d1, d2, q) 한 행을 파라미터로 참조한다(문자열 결합 없음).
use crate::{auth::{audit, modules, User}, error::{bad, forbidden, ApiError, ApiResult}, App};
use axum::{extract::{Path, Query, State}, http::StatusCode, Json};
use cbr_domain::levy::{progressive, Bracket};
use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::{json, Value};

struct View {
    name: &'static str,
    /// 개인정보 조회이면 감사로그를 남긴다
    pii: bool,
    sql: &'static str,
}
const fn v(name: &'static str, sql: &'static str) -> View {
    View { name, pii: false, sql }
}
const fn pii(name: &'static str, sql: &'static str) -> View {
    View { name, pii: true, sql }
}

/// 이름의 앞부분이 모듈이고, 모듈 단위로 역할 권한을 확인한다
const VIEWS: &[View] = &[
    v("ir.kpi", "SELECT sum(total_revenue) total, sum(table_win + machine_win) gaming, sum(room_revenue) room, sum(facility_revenue) facility, sum(admissions) admissions,
        (SELECT round(100.0 * sum(rooms_sold) / nullif(sum(rooms_total), 0), 1) FROM dw.fact_hotel_daily h, p WHERE h.date_key BETWEEN d1 AND d2 AND (prop = '' OR h.property_id = prop)) occ
        FROM dw.mart_ir_daily m, p WHERE m.date_key BETWEEN d1 AND d2 AND (prop = '' OR m.property_id = prop)"),
    v("ir.monthly", "SELECT d.month_key m, sum(table_win) table_win, sum(machine_win) machine_win, sum(room_revenue) room, sum(facility_revenue) facility
        FROM dw.mart_ir_daily JOIN dw.dim_date d USING (date_key), p WHERE (prop = '' OR property_id = prop) GROUP BY 1 ORDER BY 1"),
    v("ir.property", "SELECT p2.property_id, p2.property_name, p2.company_name, sum(m.table_win) table_win, sum(m.machine_win) machine_win, sum(m.room_revenue) room, sum(m.facility_revenue) facility, sum(m.total_revenue) total, sum(m.admissions) admissions
        FROM dw.mart_ir_daily m JOIN dw.dim_property p2 USING (property_id), p WHERE m.date_key BETWEEN d1 AND d2 GROUP BY 1, 2, 3 ORDER BY total DESC"),
    v("ir.alerts", "SELECT * FROM (
        SELECT 1 n, 'CTR 보고 대기' k, count(*) c, count(*) FILTER (WHERE due_on - biz.d <= 7) urgent, '기한 7일 이내' note FROM cmp.ctr_report, (SELECT param_value::date d FROM ir.system_param WHERE param_key = 'BIZ_DATE') biz WHERE status = 'PENDING'
        UNION ALL SELECT 2, '의심거래 검토 대기', count(*), count(*), '지체없이 보고 여부 판단' FROM cmp.str_case WHERE status = 'OPEN'
        UNION ALL SELECT 3, '전산시설 검사 만료 임박', count(*), count(*), '90일 이내' FROM cms.casino, (SELECT param_value::date d FROM ir.system_param WHERE param_key = 'BIZ_DATE') biz WHERE it_valid_until - biz.d <= 90
        UNION ALL SELECT 4, '배당률 편차 5%p 이상 머신', count(*), count(*), '검사기관 통보 대상' FROM (SELECT m.machine_id FROM cms.machine m JOIN cms.machine_daily y USING (machine_id) GROUP BY m.machine_id, m.rtp_theoretical HAVING abs(m.rtp_theoretical - (1 - sum(y.win_amount) / sum(y.coin_in))) >= 0.05) x
        UNION ALL SELECT 5, '데이터 정합성 불일치', count(*), count(*), 'DW 검증 결과' FROM dw.dq_result WHERE NOT passed_yn
        UNION ALL SELECT 6, '크레딧 상환 연체', count(*), count(*), '상환기일 경과' FROM cms.credit_marker, (SELECT param_value::date d FROM ir.system_param WHERE param_key = 'BIZ_DATE') biz WHERE repaid_on IS NULL AND due_on < biz.d
        ) x ORDER BY n"),
    // CMS
    v("cms.daily", "SELECT date_key d, sum(drop_amount) drop_amount, sum(win_amount) win FROM dw.fact_table_daily, p WHERE date_key BETWEEN d1 AND d2 AND (prop = '' OR property_id = prop) GROUP BY 1 ORDER BY 1"),
    v("cms.game", "SELECT g.game_name, sum(f.drop_amount) drop_amount, sum(f.win_amount) win, round(100 * sum(f.win_amount) / nullif(sum(f.drop_amount), 0), 1) hold FROM dw.fact_table_daily f JOIN cms.game_type g USING (game_code), p WHERE date_key BETWEEN d1 AND d2 AND (prop = '' OR property_id = prop) GROUP BY 1 ORDER BY win DESC"),
    v("cms.tables", "SELECT t.casino_id, t.table_no, g.game_name, t.pit_name, t.min_bet, t.max_bet, d.opening_chips, d.fill_amount, d.collection_amount, d.closing_chips, d.drop_amount, d.win_amount, k.counted_amount - d.drop_amount diff
        FROM cms.gaming_table t JOIN cms.game_type g USING (game_code) JOIN cms.table_daily d USING (table_id) JOIN cms.drop_count k USING (table_id, biz_date), p WHERE d.biz_date = d2 AND (prop = '' OR t.casino_id = prop) ORDER BY t.casino_id, t.table_no"),
    v("cms.count_diff", "SELECT t.casino_id, t.table_no, d.biz_date, d.drop_amount, k.counted_amount, k.counted_amount - d.drop_amount diff FROM cms.table_daily d JOIN cms.drop_count k USING (table_id, biz_date) JOIN cms.gaming_table t USING (table_id) WHERE d.drop_amount <> k.counted_amount ORDER BY d.biz_date DESC"),
    v("cms.rtp", "SELECT * FROM (SELECT m.casino_id, m.machine_no, g.game_name, m.maker, m.inspected_on + interval '3 years' - interval '0 day' valid_until, sum(y.sessions) sessions, sum(y.coin_in) coin_in, sum(y.win_amount) win, round(100 * m.rtp_theoretical, 2) theo, round(100 * (1 - sum(y.win_amount) / sum(y.coin_in)), 2) actual
        FROM cms.machine m JOIN cms.game_type g USING (game_code) JOIN cms.machine_daily y USING (machine_id), p WHERE (prop = '' OR m.casino_id = prop) GROUP BY m.machine_id, g.game_name) x ORDER BY abs(theo - actual) DESC LIMIT 40"),
    v("cms.nation", "SELECT nationality, sum(allow_cnt) allow_cnt FROM dw.fact_admission_daily, p WHERE date_key BETWEEN d1 AND d2 AND (prop = '' OR property_id = prop) AND nationality <> 'N/A' GROUP BY 1 HAVING sum(allow_cnt) > 0 ORDER BY 2 DESC LIMIT 12"),
    v("cms.deny", "SELECT c.code_name reason, count(*) cnt FROM cms.admission a JOIN ir.common_code c ON c.code_group = 'DENY' AND c.code = a.deny_reason, p WHERE a.biz_date BETWEEN d1 AND d2 AND (prop = '' OR a.casino_id = prop) GROUP BY 1 ORDER BY 2 DESC"),
    pii("cms.admissions", "SELECT a.requested_at, a.casino_id, a.customer_id, c.name_en, a.nationality, a.doc_type, a.result, k.code_name reason FROM cms.admission a LEFT JOIN ir.customer c USING (customer_id) LEFT JOIN ir.common_code k ON k.code_group = 'DENY' AND k.code = a.deny_reason, p WHERE (prop = '' OR a.casino_id = prop) ORDER BY a.admission_id DESC LIMIT 30"),
    pii("cms.players", "SELECT s.customer_id, c.name_en, c.nationality, t.tier_name, count(*) sessions, round(avg(s.avg_bet)) avg_bet, sum(s.theo_win) theo, sum(s.actual_win) actual, sum(s.comp_earned) comp_earned,
        (SELECT coalesce(sum(amount), 0) FROM cms.comp x WHERE x.customer_id = s.customer_id AND x.biz_date BETWEEN max(d1) AND max(d2)) comp_used
        FROM cms.player_session s JOIN ir.customer c USING (customer_id) JOIN ir.loyalty_tier t USING (tier_code) JOIN cms.gaming_table g USING (table_id), p
        WHERE s.biz_date BETWEEN d1 AND d2 AND (prop = '' OR g.casino_id = prop) GROUP BY 1, 2, 3, 4 ORDER BY theo DESC LIMIT 40"),
    pii("cms.cage", "SELECT t.txn_id, t.txn_at, t.casino_id, t.customer_id, c.name_en, k.code_name txn, t.pay_method, t.currency, t.fcy_amount, t.krw_amount, t.kyc_verified FROM cms.cage_txn t LEFT JOIN ir.customer c USING (customer_id) JOIN ir.common_code k ON k.code_group = 'CAGE_TXN' AND k.code = t.txn_type, p WHERE (prop = '' OR t.casino_id = prop) ORDER BY t.txn_id DESC LIMIT 30"),
    pii("cms.credit", "SELECT l.casino_id, l.customer_id, c.name_en, l.limit_amount, m.amount, m.issued_on, m.due_on, biz.d - m.due_on overdue FROM cms.credit_marker m JOIN cms.credit_line l USING (credit_line_id) JOIN ir.customer c USING (customer_id), (SELECT param_value::date d FROM ir.system_param WHERE param_key = 'BIZ_DATE') biz, p WHERE m.repaid_on IS NULL AND (prop = '' OR l.casino_id = prop) ORDER BY m.due_on"),
    v("cms.agent", "SELECT a.agent_name, a.nationality, s.casino_id, sum(s.rolling_amount) rolling, a.commission_rate * 100 rate, sum(s.commission) commission FROM cms.agent_settlement s JOIN cms.agent a USING (agent_id), p WHERE s.settle_month BETWEEN date_trunc('month', d1) AND d2 AND (prop = '' OR s.casino_id = prop) GROUP BY 1, 2, 3, a.commission_rate ORDER BY rolling DESC"),
    // TITO
    v("tito.kpi", "SELECT sum(issued_cnt) issued_cnt, sum(issued_amount) issued, sum(redeemed_amount) redeemed, (SELECT coalesce(sum(amount), 0) FROM tito.ticket t WHERE status = 'ISSUED' AND (max(prop) = '' OR casino_id = max(p.prop))) outstanding, (SELECT coalesce(sum(amount), 0) FROM tito.ticket t WHERE status = 'EXPIRED' AND (max(prop) = '' OR casino_id = max(p.prop))) expired FROM dw.fact_tito_daily, p WHERE date_key BETWEEN d1 AND d2 AND (prop = '' OR property_id = prop)"),
    v("tito.channel", "SELECT redeem_channel channel, count(*) cnt, sum(amount) amount FROM tito.ticket, p WHERE status = 'REDEEMED' AND redeem_biz_date BETWEEN d1 AND d2 AND (prop = '' OR casino_id = prop) GROUP BY 1 ORDER BY 2 DESC"),
    v("tito.recon", "SELECT x.casino_id, x.d, x.issued, y.ticket_out meter_out, x.machine_in, y.ticket_in meter_in FROM
        (SELECT casino_id, d, sum(o) issued, sum(i) machine_in FROM (SELECT casino_id, issue_biz_date d, amount o, 0 i FROM tito.ticket, p WHERE issue_biz_date BETWEEN d2 - 6 AND d2 UNION ALL SELECT casino_id, redeem_biz_date, 0, amount FROM tito.ticket, p WHERE redeem_channel = 'MACHINE' AND redeem_biz_date BETWEEN d2 - 6 AND d2) u GROUP BY 1, 2) x
        JOIN (SELECT m.casino_id, y.biz_date d, sum(ticket_out) ticket_out, sum(ticket_in) ticket_in FROM cms.machine_daily y JOIN cms.machine m USING (machine_id) GROUP BY 1, 2) y USING (casino_id, d), p WHERE (prop = '' OR x.casino_id = prop) ORDER BY 2 DESC, 1"),
    v("tito.find", "SELECT t.validation_no, t.casino_id, m.machine_no, t.amount, k.code_name status, t.issued_at, t.expires_on, t.redeem_channel, t.redeemed_at,
        (SELECT json_agg(json_build_object('kind', event_kind, 'at', event_at, 'detail', detail) ORDER BY event_id) FROM tito.ticket_event e WHERE e.ticket_id = t.ticket_id) events
        FROM tito.ticket t JOIN cms.machine m ON m.machine_id = t.issue_machine_id JOIN ir.common_code k ON k.code_group = 'TICKET' AND k.code = t.status, p WHERE t.validation_no = q"),
    v("tito.open", "SELECT t.validation_no, t.casino_id, m.machine_no, t.amount, t.issued_at, t.expires_on FROM tito.ticket t JOIN cms.machine m ON m.machine_id = t.issue_machine_id, p WHERE t.status = 'ISSUED' AND (prop = '' OR t.casino_id = prop) ORDER BY t.ticket_id DESC LIMIT 25"),
    // PMS
    v("pms.kpi", "SELECT round(100.0 * sum(rooms_sold) / nullif(sum(rooms_total), 0), 1) occ, round(sum(room_revenue) / nullif(sum(rooms_sold), 0)) adr, round(sum(room_revenue) / nullif(sum(rooms_total), 0)) revpar, sum(rooms_comp) comp, sum(rooms_sold) sold, sum(room_revenue) revenue FROM dw.fact_hotel_daily, p WHERE date_key BETWEEN d1 AND d2 AND (prop = '' OR property_id = prop)"),
    v("pms.daily", "SELECT date_key d, round(100.0 * sum(rooms_sold) / sum(rooms_total), 1) occ FROM dw.fact_hotel_daily, p WHERE date_key BETWEEN d1 AND d2 AND (prop = '' OR property_id = prop) GROUP BY 1 ORDER BY 1"),
    v("pms.rooms", "SELECT h.property_id, r.room_id, r.room_no, r.floor_no, t.type_name, r.status FROM pms.room r JOIN pms.room_type t USING (room_type_id) JOIN pms.hotel h ON h.hotel_id = r.hotel_id, p WHERE (prop = '' OR h.property_id = prop) ORDER BY h.property_id, r.floor_no, r.room_no"),
    pii("pms.arrivals", "SELECT r.reservation_id, h.property_id, c.name_en, c.nationality, t.type_name, r.arrive_on, r.depart_on, r.guests, r.plan_code, r.room_amount FROM pms.reservation r JOIN ir.customer c USING (customer_id) JOIN pms.room_type t USING (room_type_id) JOIN pms.hotel h ON h.hotel_id = r.hotel_id, (SELECT param_value::date d FROM ir.system_param WHERE param_key = 'BIZ_DATE') biz, p WHERE r.status = 'RESERVED' AND r.arrive_on = biz.d AND (prop = '' OR h.property_id = prop) ORDER BY 2, 1"),
    pii("pms.departures", "SELECT s.stay_id, h.property_id, m.room_no, c.name_en, r.plan_code, lower(s.period) arrive_on, r.depart_on, (SELECT sum(net_amount + vat_amount) FROM pms.folio_item f WHERE f.stay_id = s.stay_id) balance FROM pms.stay s JOIN pms.reservation r USING (reservation_id) JOIN ir.customer c USING (customer_id) JOIN pms.room m USING (room_id) JOIN pms.hotel h ON h.hotel_id = m.hotel_id, p WHERE s.checkout_at IS NULL AND (prop = '' OR h.property_id = prop) ORDER BY r.depart_on, 2, 3 LIMIT 600"),
    v("pms.types", "SELECT t.room_type_id, h.property_id, h.hotel_name, t.type_name, t.max_guests, t.rack_rate, b.bar_price FROM pms.room_type t JOIN pms.hotel h USING (hotel_id) JOIN prc.room_rate b ON b.room_type_id = t.room_type_id AND b.stay_date = (SELECT param_value::date FROM ir.system_param WHERE param_key = 'BIZ_DATE') ORDER BY 1"),
    v("pms.channel", "SELECT r.channel, count(*) cnt, sum(r.room_amount) amount FROM pms.reservation r JOIN pms.hotel h USING (hotel_id), p WHERE r.arrive_on BETWEEN d1 AND d2 AND r.status IN ('CHECKED_IN','CHECKED_OUT') AND (prop = '' OR h.property_id = prop) GROUP BY 1 ORDER BY 3 DESC"),
    // HR
    v("hr.summary", "SELECT d.property_id, d.dept_name, d.segment, count(*) cnt, count(*) FILTER (WHERE e.emp_type = 'CONTRACT') contract, round(avg(e.base_salary)) avg_base FROM hr.employee e JOIN hr.department d USING (dept_id), p WHERE e.left_on IS NULL AND (prop = '' OR d.property_id = prop) GROUP BY d.dept_id ORDER BY d.dept_id"),
    pii("hr.week52", "SELECT e.emp_no, e.emp_name, d.property_id, d.dept_name, date_trunc('week', a.work_date)::date week_from, count(*) days, round(sum(a.regular_minutes + a.overtime_minutes) / 60.0, 1) hours, round(sum(a.overtime_minutes) / 60.0, 1) overtime FROM hr.attendance a JOIN hr.employee e USING (emp_id) JOIN hr.department d USING (dept_id), p WHERE (prop = '' OR d.property_id = prop) GROUP BY e.emp_id, d.dept_id, 5 HAVING sum(a.regular_minutes + a.overtime_minutes) > 3120 ORDER BY 5 DESC, 7 DESC LIMIT 50"),
    pii("hr.minwage", "SELECT e.emp_no, e.emp_name, d.property_id, d.dept_name, e.job_title, e.base_salary, e.base_salary / 209 hourly, 10700 * 209 required, 10700 * 209 - e.base_salary shortage FROM hr.employee e JOIN hr.department d USING (dept_id), p WHERE e.left_on IS NULL AND e.base_salary < 10700 * 209 AND (prop = '' OR d.property_id = prop) ORDER BY e.base_salary"),
    v("hr.training", "SELECT k.code_name course, count(*) total, count(*) FILTER (WHERE t.valid_until < biz.d) expired FROM hr.training t JOIN hr.employee e USING (emp_id) JOIN hr.department d USING (dept_id) JOIN ir.common_code k ON k.code_group = 'COURSE' AND k.code = t.course_code, (SELECT param_value::date d FROM ir.system_param WHERE param_key = 'BIZ_DATE') biz, p WHERE e.left_on IS NULL AND (prop = '' OR d.property_id = prop) GROUP BY k.code_name, k.sort_no ORDER BY k.sort_no"),
    v("hr.payroll", "SELECT p2.pay_month m, sum(p2.base_pay) base, sum(p2.overtime_pay) overtime, sum(p2.night_pay) night, sum(p2.gross_pay) gross FROM hr.payroll p2 JOIN hr.employee e USING (emp_id) JOIN hr.department d USING (dept_id), p WHERE (prop = '' OR d.property_id = prop) GROUP BY 1 ORDER BY 1"),
    // 단가관리
    v("prc.prices", "SELECT i.item_id, i.item_code, i.item_name, i.category, i.unit, s.supplier_id, s.supplier_name, u.unit_price, lower(u.valid_period) from_on, upper(u.valid_period) to_on, (SELECT o.unit_price FROM prc.unit_price o WHERE o.item_id = u.item_id AND o.supplier_id = u.supplier_id AND upper(o.valid_period) = lower(u.valid_period)) prev_price
        FROM prc.unit_price u JOIN prc.item i USING (item_id) JOIN prc.supplier s USING (supplier_id), (SELECT param_value::date d FROM ir.system_param WHERE param_key = 'BIZ_DATE') biz, p WHERE (u.valid_period @> biz.d OR lower(u.valid_period) > biz.d) AND (q = '' OR i.item_name ILIKE '%' || q || '%' OR s.supplier_name ILIKE '%' || q || '%') ORDER BY i.item_id, u.unit_price"),
    v("prc.requests", "SELECT r.request_id, i.item_name, s.supplier_name, r.old_price, r.new_price, round(100.0 * (r.new_price - r.old_price) / r.old_price, 1) rate, r.apply_from, r.reason, r.status, r.requested_by, r.decided_by FROM prc.price_request r JOIN prc.item i USING (item_id) JOIN prc.supplier s USING (supplier_id) ORDER BY (r.status = 'REQUESTED') DESC, r.request_id DESC LIMIT 40"),
    v("prc.deviation", "SELECT o.po_id, o.ordered_on, o.property_id, s.supplier_name, i.item_name, l.quantity, u.unit_price contract, l.order_price, (l.order_price - u.unit_price) * l.quantity overpaid FROM prc.purchase_line l JOIN prc.purchase_order o USING (po_id) JOIN prc.item i USING (item_id) JOIN prc.supplier s USING (supplier_id) JOIN prc.unit_price u ON u.item_id = l.item_id AND u.supplier_id = o.supplier_id AND u.valid_period @> o.ordered_on, p WHERE l.order_price <> u.unit_price AND o.ordered_on BETWEEN d1 AND d2 AND (prop = '' OR o.property_id = prop) ORDER BY overpaid DESC LIMIT 60"),
    v("prc.menu", "SELECT f.property_id, f.facility_name, m.menu_name, m.sale_price, round(sum(r.quantity * c.price)) cost, round(100 * sum(r.quantity * c.price) / m.sale_price, 1) cost_rate FROM prc.menu m JOIN ir.facility f USING (facility_id) JOIN prc.recipe r USING (menu_id) JOIN (SELECT u.item_id, min(u.unit_price) price FROM prc.unit_price u, (SELECT param_value::date d FROM ir.system_param WHERE param_key = 'BIZ_DATE') biz WHERE u.valid_period @> biz.d GROUP BY 1) c ON c.item_id = r.item_id, p WHERE (prop = '' OR f.property_id = prop) GROUP BY m.menu_id, f.facility_id ORDER BY cost_rate DESC"),
    // 준법
    v("cmp.rules", "SELECT * FROM cmp.legal_rule ORDER BY rule_id"),
    pii("cmp.ctr", "SELECT r.ctr_id, r.biz_date, c2.company_name, r.customer_id, c.name_en, c.nationality, r.cash_in, r.cash_out, r.due_on, r.due_on - biz.d left_days, r.status FROM cmp.ctr_report r JOIN ir.customer c USING (customer_id) JOIN ir.company c2 USING (company_id), (SELECT param_value::date d FROM ir.system_param WHERE param_key = 'BIZ_DATE') biz ORDER BY (r.status = 'PENDING') DESC, r.due_on, r.ctr_id LIMIT 60"),
    v("cmp.ctr_month", "SELECT date_trunc('month', biz_date)::date m, count(*) cnt, count(*) FILTER (WHERE status = 'PENDING') pending FROM cmp.ctr_report GROUP BY 1 ORDER BY 1"),
    pii("cmp.str", "SELECT s.case_id, s.customer_id, c.name_en, c.nationality, k.code_name rule, s.window_from, s.window_to, s.evidence, s.status, s.decision_note FROM cmp.str_case s JOIN ir.customer c USING (customer_id) JOIN ir.common_code k ON k.code_group = 'STR_RULE' AND k.code = s.rule_code ORDER BY (s.status = 'OPEN') DESC, s.window_to DESC LIMIT 60"),
    pii("cmp.kyc_due", "SELECT k.customer_id, c.name_en, c.nationality, k.kyc_level, k.risk_grade, k.next_due_on, k.next_due_on - biz.d left_days FROM (SELECT DISTINCT ON (customer_id) * FROM cmp.kyc_record ORDER BY customer_id, verified_on DESC) k JOIN ir.customer c USING (customer_id), (SELECT param_value::date d FROM ir.system_param WHERE param_key = 'BIZ_DATE') biz WHERE k.next_due_on - biz.d <= 30 ORDER BY k.next_due_on LIMIT 60"),
    v("cmp.casino", "SELECT c.casino_id, c.casino_name, c.floor_area_m2, p2.jurisdiction, c.it_inspected_on, c.it_valid_until, c.it_valid_until - biz.d left_days FROM cms.casino c JOIN ir.property p2 ON p2.property_id = c.casino_id, (SELECT param_value::date d FROM ir.system_param WHERE param_key = 'BIZ_DATE') biz ORDER BY 7"),
    // DW
    v("dw.dq", "SELECT check_code, check_name, source_value, target_value, violation_cnt, passed_yn, checked_at FROM dw.dq_result ORDER BY 1"),
    v("dw.runs", "SELECT run_id, started_at, round(extract(epoch FROM finished_at - started_at)::numeric, 1) seconds, fact_rows, run_by FROM dw.etl_run ORDER BY 1 DESC LIMIT 10"),
    v("dw.tables", "SELECT c.relname tbl, obj_description(c.oid) name, c.reltuples::bigint est_rows FROM pg_class c WHERE c.relnamespace = 'dw'::regnamespace AND c.relkind = 'r' ORDER BY 1"),
    v("dw.nation", "SELECT c.nationality, count(DISTINCT f.customer_id) players, sum(f.theo_win) theo, sum(f.actual_win) actual FROM dw.fact_player_monthly f JOIN dw.dim_customer c USING (customer_id), p WHERE f.month_key BETWEEN date_trunc('month', d1) AND d2 AND (prop = '' OR f.property_id = prop) GROUP BY 1 ORDER BY theo DESC"),
    v("dw.tier", "SELECT t.tier_name tier, count(DISTINCT f.customer_id) players, sum(f.theo_win) theo, round(100 * sum(f.theo_win) / sum(sum(f.theo_win)) OVER (), 1) share FROM dw.fact_player_monthly f JOIN dw.dim_customer c USING (customer_id) JOIN ir.loyalty_tier t USING (tier_code), p WHERE f.month_key BETWEEN date_trunc('month', d1) AND d2 AND (prop = '' OR f.property_id = prop) GROUP BY t.tier_name, t.tier_level ORDER BY t.tier_level DESC"),
    v("dw.cost", "SELECT r.month_key m, r.rev revenue, c.labor, c.purchase, c.comp, c.commission FROM (SELECT d.month_key, sum(total_revenue) rev FROM dw.mart_ir_daily JOIN dw.dim_date d USING (date_key), p WHERE (prop = '' OR property_id = prop) GROUP BY 1) r LEFT JOIN (SELECT month_key, sum(amount) FILTER (WHERE cost_kind = 'LABOR') labor, sum(amount) FILTER (WHERE cost_kind = 'PURCHASE') purchase, sum(amount) FILTER (WHERE cost_kind = 'COMP') comp, sum(amount) FILTER (WHERE cost_kind = 'COMMISSION') commission FROM dw.fact_cost_monthly, p WHERE (prop = '' OR property_id = prop) GROUP BY 1) c USING (month_key) ORDER BY 1"),
    // 감사
    v("sec.audit", "SELECT audit_id, logged_at, login_id, client_ip, action, target, customer_id, detail FROM sec.audit_log ORDER BY audit_id DESC LIMIT 100"),
    v("sec.verify", "SELECT count(*) total, count(*) FILTER (WHERE bad) broken FROM (SELECT row_hash <> sec.audit_payload_hash(prev_hash, audit_id, logged_at, login_id, client_ip, action, target, customer_id, detail) OR prev_hash <> coalesce(lag(row_hash) OVER w, '\\x00'::bytea) OR audit_id <> coalesce(lag(audit_id) OVER w, 0) + 1 AS bad FROM sec.audit_log WINDOW w AS (ORDER BY audit_id)) x"),
    v("sec.users", "SELECT login_id, user_name, role_code, fail_count, locked_until FROM sec.app_user ORDER BY 1"),
];

#[derive(Deserialize)]
pub struct Params {
    #[serde(default)]
    prop: String,
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
    #[serde(default)]
    q: String,
}

pub async fn view(State(app): State<App>, user: User, Path(name): Path<String>, Query(p): Query<Params>) -> ApiResult {
    let Some(view) = VIEWS.iter().find(|v| v.name == name) else {
        return Err(ApiError::Biz(StatusCode::NOT_FOUND, "NOT_FOUND", "없는 조회입니다".into()));
    };
    if !modules(&user.role).contains(&name.split('.').next().unwrap_or("")) {
        return forbidden();
    }
    let sql = format!("WITH p AS (SELECT $1::text prop, $2::date d1, $3::date d2, $4::text q) SELECT coalesce(json_agg(t), '[]') FROM ({}) t", view.sql);
    let rows: Value = sqlx::query_scalar(&sql).bind(&p.prop).bind(p.from).bind(p.to).bind(p.q.trim()).fetch_one(&app.db).await?;
    if view.pii {
        let mut c = app.db.acquire().await?;
        let n = rows.as_array().map_or(0, Vec::len);
        audit(&mut c, &user.login, &user.ip, "PII_VIEW", view.name, None, json!({ "rows": n, "prop": p.prop })).await?;
    }
    Ok(Json(rows))
}

#[derive(Deserialize)]
pub struct LevyParams {
    /// 가정 구간 하한(억원)과 세율(%)
    threshold: Option<i64>,
    rate: Option<f64>,
}

/// 관광진흥개발기금·개별소비세 영업장별 산출과 개정안 영향분석
pub async fn levy(State(app): State<App>, user: User, Query(q): Query<LevyParams>) -> ApiResult {
    if !modules(&user.role).contains(&"cmp") {
        return forbidden();
    }
    let (threshold, rate) = (q.threshold.unwrap_or(1000), q.rate.unwrap_or(15.0));
    if !(101..=100_000).contains(&threshold) || !(10.0..=15.0).contains(&rate) {
        return bad("가정 구간은 101억원 이상, 세율은 10~15% 범위로 입력하세요");
    }
    let raw: Vec<(String, i64, i64)> = sqlx::query_as("SELECT levy_type, lower_amount, (rate * 10000)::int8 FROM cmp.levy_bracket ORDER BY 1, 2").fetch_all(&app.db).await?;
    let pick = |k: &str| -> Vec<Bracket> { raw.iter().filter(|r| r.0 == k).map(|r| Bracket { lower: r.1, rate_bp: r.2 }).collect() };
    let (fund, excise) = (pick("FUND"), pick("EXCISE"));
    let mut plan = fund.clone();
    plan.push(Bracket { lower: threshold * 100_000_000, rate_bp: (rate * 100.0).round() as i64 });
    let rows: Vec<(i32, String, String, String, i64)> = sqlx::query_as(
        "SELECT d.year_no, m.property_id, p.property_name, p.jurisdiction, sum(m.table_win + m.machine_win)::int8 FROM dw.mart_ir_daily m JOIN dw.dim_date d USING (date_key) JOIN dw.dim_property p USING (property_id)
         GROUP BY 1, 2, 3, 4 ORDER BY 1 DESC, 5 DESC",
    ).fetch_all(&app.db).await?;
    let out: Vec<Value> = rows.into_iter().map(|(y, id, name, j, rev)| {
        let (now, new) = (progressive(rev, &fund), progressive(rev, &plan));
        json!({ "year": y, "property_id": id, "property_name": name, "jurisdiction": j, "revenue": rev, "fund": now, "excise": progressive(rev, &excise), "fund_new": new, "diff": new - now })
    }).collect();
    Ok(Json(json!(out)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn view_names_are_unique_and_belong_to_a_module() {
        let mut names: Vec<_> = VIEWS.iter().map(|v| v.name).collect();
        let n = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), n);
        for v in VIEWS {
            assert!(["ir", "cms", "tito", "pms", "hr", "prc", "cmp", "dw", "sec"].contains(&v.name.split('.').next().unwrap()));
        }
    }
    #[test]
    fn views_exposing_names_are_marked_pii() {
        for v in VIEWS {
            if v.sql.contains("name_en") || v.sql.contains("emp_name") {
                assert!(v.pii, "{} 는 개인정보 조회로 표시해야 합니다", v.name);
            }
        }
    }
}

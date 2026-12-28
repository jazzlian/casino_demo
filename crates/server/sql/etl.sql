-- DW 전체 재적재(마감 완료 영업일까지). 한 트랜잭션에서 실행한다.
DELETE FROM dw.mart_ir_daily; DELETE FROM dw.fact_cost_monthly; DELETE FROM dw.fact_player_monthly;
DELETE FROM dw.fact_facility_daily; DELETE FROM dw.fact_hotel_daily; DELETE FROM dw.fact_admission_daily;
DELETE FROM dw.fact_tito_daily; DELETE FROM dw.fact_machine_daily; DELETE FROM dw.fact_table_daily;
DELETE FROM dw.dim_customer; DELETE FROM dw.dim_property; DELETE FROM dw.dim_date;

INSERT INTO dw.dim_date
SELECT d::date, extract(year FROM d), extract(quarter FROM d), date_trunc('month', d)::date, extract(isodow FROM d), extract(isodow FROM d) >= 6
FROM generate_series((SELECT param_value::date FROM ir.system_param WHERE param_key = 'DATA_START')::timestamp,
                     (SELECT param_value::date - 1 FROM ir.system_param WHERE param_key = 'BIZ_DATE')::timestamp, interval '1 day') d;
INSERT INTO dw.dim_property SELECT p.property_id, p.property_name, c.company_name, p.jurisdiction FROM ir.property p JOIN ir.company c USING (company_id);
-- 가명처리: 성명·여권번호·생년월일은 옮기지 않고 연령대만 남긴다
INSERT INTO dw.dim_customer
SELECT customer_id, nationality, CASE WHEN a >= 60 THEN '60대 이상' WHEN a < 20 THEN '10대' ELSE (a / 10 * 10)::text || '대' END, gender, tier_code
FROM (SELECT *, extract(year FROM age((SELECT max(date_key) FROM dw.dim_date), birth_date))::int AS a FROM ir.customer) c;

INSERT INTO dw.fact_table_daily
SELECT t.biz_date, g.casino_id, g.game_code, count(*), sum(t.drop_amount), sum(t.win_amount)
FROM cms.table_daily t JOIN cms.gaming_table g USING (table_id) JOIN dw.dim_date d ON d.date_key = t.biz_date GROUP BY 1, 2, 3;
INSERT INTO dw.fact_machine_daily
SELECT t.biz_date, m.casino_id, count(*), sum(t.coin_in), sum(t.win_amount)
FROM cms.machine_daily t JOIN cms.machine m USING (machine_id) JOIN dw.dim_date d ON d.date_key = t.biz_date GROUP BY 1, 2;
INSERT INTO dw.fact_tito_daily
SELECT d.date_key, p.property_id, coalesce(i.n, 0), coalesce(i.a, 0), coalesce(r.n, 0), coalesce(r.a, 0), coalesce(e.a, 0), coalesce(v.a, 0)
FROM dw.dim_date d CROSS JOIN dw.dim_property p
LEFT JOIN (SELECT issue_biz_date k, casino_id c, count(*) n, sum(amount) a FROM tito.ticket GROUP BY 1, 2) i ON i.k = d.date_key AND i.c = p.property_id
LEFT JOIN (SELECT redeem_biz_date k, casino_id c, count(*) n, sum(amount) a FROM tito.ticket WHERE status = 'REDEEMED' GROUP BY 1, 2) r ON r.k = d.date_key AND r.c = p.property_id
LEFT JOIN (SELECT expires_on + 1 k, casino_id c, sum(amount) a FROM tito.ticket WHERE status = 'EXPIRED' GROUP BY 1, 2) e ON e.k = d.date_key AND e.c = p.property_id
LEFT JOIN (SELECT issue_biz_date k, casino_id c, sum(amount) a FROM tito.ticket WHERE status = 'VOID' GROUP BY 1, 2) v ON v.k = d.date_key AND v.c = p.property_id;
INSERT INTO dw.fact_admission_daily
SELECT biz_date, casino_id, coalesce(nationality, 'N/A'), count(*) FILTER (WHERE result = 'ALLOW'), count(*) FILTER (WHERE result = 'DENY')
FROM cms.admission JOIN dw.dim_date ON date_key = biz_date GROUP BY 1, 2, 3;
INSERT INTO dw.fact_hotel_daily
SELECT f.biz_date, h.property_id, (SELECT count(*) FROM pms.room x WHERE x.hotel_id = h.hotel_id),
       count(*) FILTER (WHERE f.item_kind = 'ROOM'), count(*) FILTER (WHERE f.item_kind = 'ROOM' AND r.plan_code = 'CMP'),
       coalesce(sum(f.net_amount) FILTER (WHERE f.item_kind = 'ROOM'), 0), coalesce(sum(f.net_amount) FILTER (WHERE f.item_kind <> 'ROOM'), 0)
FROM pms.folio_item f JOIN pms.stay s USING (stay_id) JOIN pms.reservation r USING (reservation_id) JOIN pms.hotel h ON h.hotel_id = r.hotel_id
JOIN dw.dim_date d ON d.date_key = f.biz_date
WHERE f.item_kind <> 'PAYMENT' GROUP BY 1, 2, h.hotel_id;
INSERT INTO dw.fact_facility_daily
SELECT s.biz_date, f.property_id, f.facility_kind, count(*), sum(s.net_amount)
FROM ir.facility_sale s JOIN ir.facility f USING (facility_id) JOIN dw.dim_date d ON d.date_key = s.biz_date GROUP BY 1, 2, 3;
INSERT INTO dw.fact_player_monthly
SELECT date_trunc('month', s.biz_date)::date, s.customer_id, g.casino_id, count(*), sum(s.theo_win), sum(s.actual_win)
FROM cms.player_session s JOIN cms.gaming_table g USING (table_id) JOIN dw.dim_date d ON d.date_key = s.biz_date GROUP BY 1, 2, 3;
INSERT INTO dw.fact_cost_monthly
SELECT p.pay_month, d.property_id, 'LABOR', sum(p.gross_pay) FROM hr.payroll p JOIN hr.employee e USING (emp_id) JOIN hr.department d USING (dept_id) GROUP BY 1, 2
UNION ALL SELECT date_trunc('month', o.ordered_on)::date, o.property_id, 'PURCHASE', sum(l.amount) FROM prc.purchase_order o JOIN prc.purchase_line l USING (po_id) GROUP BY 1, 2
UNION ALL SELECT date_trunc('month', biz_date)::date, casino_id, 'COMP', sum(amount) FROM cms.comp GROUP BY 1, 2
UNION ALL SELECT settle_month, casino_id, 'COMMISSION', sum(commission) FROM cms.agent_settlement GROUP BY 1, 2;
INSERT INTO dw.mart_ir_daily (date_key, property_id, table_win, machine_win, room_revenue, facility_revenue, admissions)
SELECT d.date_key, p.property_id, coalesce(t.w, 0), coalesce(m.win_amount, 0), coalesce(h.room_revenue, 0),
       coalesce(f.a, 0) + coalesce(h.other_revenue, 0), coalesce(a.n, 0)
FROM dw.dim_date d CROSS JOIN dw.dim_property p
LEFT JOIN (SELECT date_key, property_id, sum(win_amount) w FROM dw.fact_table_daily GROUP BY 1, 2) t USING (date_key, property_id)
LEFT JOIN dw.fact_machine_daily m USING (date_key, property_id)
LEFT JOIN dw.fact_hotel_daily h USING (date_key, property_id)
LEFT JOIN (SELECT date_key, property_id, sum(net_amount) a FROM dw.fact_facility_daily GROUP BY 1, 2) f USING (date_key, property_id)
LEFT JOIN (SELECT date_key, property_id, sum(allow_cnt) n FROM dw.fact_admission_daily GROUP BY 1, 2) a USING (date_key, property_id);

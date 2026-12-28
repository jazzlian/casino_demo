-- ============================================================================
--  casino 업무 샘플 쿼리 : 08. 단가관리
-- ============================================================================

-- [08-01] 품목의 공급사별 현재 단가
-- 용도: 어디서 살지 정하기
SELECT i.item_code AS 품목코드, i.item_name AS 품목, i.unit_name AS 단위, s.supplier_name AS 공급사, a.unit_price AS 단가, rank() OVER (PARTITION BY i.item_id ORDER BY a.unit_price) AS 순위, a.valid_from AS 적용시작
FROM pricing.price_agreement a JOIN pricing.item i USING (item_id) JOIN pricing.supplier s USING (supplier_id) WHERE a.valid_from <= common.fn_business_date() AND COALESCE(a.valid_to, DATE 'infinity') >= common.fn_business_date() ORDER BY i.item_id, 6;

-- [08-02] 단가 추이
-- 용도: 2년 동안 가장 많이 오른 품목
SELECT i.item_name AS 품목, s.supplier_name AS 공급사, first_value(a.unit_price) OVER w AS 처음단가, a.unit_price AS 현재단가, round(100.0 * (a.unit_price - first_value(a.unit_price) OVER w) / first_value(a.unit_price) OVER w, 1) AS "변동률(%)"
FROM pricing.price_agreement a JOIN pricing.item i USING (item_id) JOIN pricing.supplier s USING (supplier_id) WINDOW w AS (PARTITION BY a.item_id, a.supplier_id ORDER BY a.valid_from) ORDER BY (a.valid_to IS NULL) DESC, 5 DESC LIMIT 15;

-- [08-03] 결재를 기다리는 단가변경
-- 용도: 10% 넘게 올리는 신청은 경영진이 결재한다
SELECT c.change_id AS 번호, i.item_name AS 품목, s.supplier_name AS 공급사, c.current_price AS 현재, c.proposed_price AS 신청, c.change_rate AS "변동률(%)", CASE WHEN c.change_rate > common.fn_param('PRICE_APPROVAL_RATE') THEN '경영진' ELSE '구매팀' END AS 결재, c.apply_from AS 적용희망일, c.reason AS 사유
FROM pricing.price_change c JOIN pricing.item i USING (item_id) JOIN pricing.supplier s USING (supplier_id) WHERE c.change_status = '01' ORDER BY c.requested_at;

-- [08-04] 계약단가와 다르게 산 발주
-- 용도: 최근 180일, 더 준 금액이 큰 순서
SELECT order_date AS 발주일, po_no AS 발주번호, property_code AS 사업장, supplier_name AS 공급사, item_name AS 품목, quantity AS 수량, contract_price AS 계약단가, order_price AS 발주단가, deviation_rate AS "차이(%)", over_amount AS 더준금액 FROM pricing.v_price_deviation WHERE order_date > common.fn_business_date() - 180 ORDER BY over_amount DESC;

-- [08-05] 메뉴 원가율
-- 용도: 현재 단가로 계산한 표준원가. 35% 를 넘으면 판매가나 레시피를 다시 본다
SELECT f.facility_name AS 업장, m.menu_name AS 메뉴, m.sale_price AS 판매가, round(sum(r.quantity * p.price)) AS 표준원가, round(100 * sum(r.quantity * p.price) / m.sale_price, 1) AS "원가율(%)"
FROM pricing.menu m JOIN resort.facility f USING (facility_id) JOIN pricing.recipe_line r USING (menu_id) JOIN LATERAL (SELECT min(unit_price) AS price FROM pricing.price_agreement a WHERE a.item_id = r.item_id AND a.valid_from <= common.fn_business_date() AND COALESCE(a.valid_to, DATE 'infinity') >= common.fn_business_date()) p ON true GROUP BY f.facility_id, m.menu_id ORDER BY 5 DESC;

-- [08-06] 메뉴 수익성
-- 용도: 최근 30일 판매량과 남긴 금액
SELECT f.facility_name AS 업장, m.menu_name AS 메뉴, sum(d.quantity) AS 판매수량, sum(d.sales_amount) AS 판매금액, sum(d.sales_amount - d.cost_amount) AS 공헌이익, round(100 * sum(d.cost_amount) / sum(d.sales_amount), 1) AS "원가율(%)" FROM pricing.menu_sales_day d JOIN pricing.menu m USING (menu_id) JOIN resort.facility f USING (facility_id) WHERE d.business_date > common.fn_business_date() - 30 GROUP BY 1, 2 ORDER BY 5 DESC;

-- [08-07] 단가가 바뀌면 메뉴 원가가 얼마나 바뀌는지
-- 용도: 신청 중인 단가를 적용했을 때의 영향
SELECT m.menu_name AS 메뉴, i.item_name AS 품목, r.quantity AS 소요량, c.current_price AS 현재단가, c.proposed_price AS 신청단가, round(r.quantity * (c.proposed_price - c.current_price)) AS 메뉴원가증가, m.sale_price AS 판매가 FROM pricing.price_change c JOIN pricing.recipe_line r USING (item_id) JOIN pricing.menu m USING (menu_id) JOIN pricing.item i USING (item_id) WHERE c.change_status = '01' ORDER BY 6 DESC;

-- [08-08] 공급사별 구매액
-- 용도: 올해 거래 집중도
SELECT s.supplier_name AS 공급사, count(DISTINCT o.po_id) AS 발주, sum(l.line_amount) AS 구매액, round(100 * sum(l.line_amount) / sum(sum(l.line_amount)) OVER (), 1) AS "비중(%)", s.payment_days AS 대금지급일수 FROM pricing.purchase_order o JOIN pricing.purchase_order_line l USING (po_id) JOIN pricing.supplier s USING (supplier_id) WHERE o.order_date >= date_trunc('year', common.fn_business_date()) AND o.po_status <> '03' GROUP BY s.supplier_id ORDER BY 3 DESC;

-- [08-09] 아직 들어오지 않은 발주
-- 용도: 입고 확인
SELECT o.po_no AS 발주번호, o.property_code AS 사업장, s.supplier_name AS 공급사, o.order_date AS 발주일, sum(l.line_amount) AS 금액 FROM pricing.purchase_order o JOIN pricing.purchase_order_line l USING (po_id) JOIN pricing.supplier s USING (supplier_id) WHERE o.po_status = '01' GROUP BY o.po_id, s.supplier_name ORDER BY o.order_date, 1;

-- [08-10] 싼 공급사를 두고 비싸게 산 품목
-- 용도: 같은 날 더 싼 계약이 있었던 발주
SELECT i.item_name AS 품목, count(*) AS 발주줄, sum(round(l.quantity * (l.order_price - b.best))) AS 아낄수있던금액 FROM pricing.purchase_order_line l JOIN pricing.purchase_order o USING (po_id) JOIN pricing.item i USING (item_id)
JOIN LATERAL (SELECT min(unit_price) AS best FROM pricing.price_agreement a WHERE a.item_id = l.item_id AND a.valid_from <= o.order_date AND COALESCE(a.valid_to, DATE 'infinity') >= o.order_date) b ON b.best < l.order_price WHERE o.order_date > common.fn_business_date() - 180 GROUP BY 1 ORDER BY 3 DESC LIMIT 15;

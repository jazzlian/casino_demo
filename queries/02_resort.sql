-- ============================================================================
--  casino 업무 샘플 쿼리 : 02. 복합리조트(IR)
-- ============================================================================

-- [02-01] 사업장 개요
-- 용도: 시설 규모 한눈에 보기
SELECT p.short_name AS 사업장, c.company_name AS 법인, common.fn_code_name('PROPERTY_TYPE', p.property_type) AS 구분, common.fn_code_name('SUPERVISOR', p.supervisor_code) AS 감독기관, p.casino_area AS "전용영업장(㎡)",
       (SELECT count(*) FROM casino.gaming_table t WHERE t.property_code = p.property_code AND t.table_status = '01') AS 테이블, (SELECT count(*) FROM casino.gaming_machine m WHERE m.property_code = p.property_code AND m.machine_status = '01') AS 머신,
       (SELECT count(*) FROM hotel.room r WHERE r.property_code = p.property_code) AS 객실, (SELECT count(*) FROM hr.employee e WHERE e.property_code = p.property_code AND e.employee_status = '01') AS 직원
FROM resort.property p JOIN resort.company c USING (company_code) ORDER BY p.sort_order;

-- [02-02] 90일 안에 끝나는 인허가
-- 용도: 갱신 준비
SELECT p.short_name AS 사업장, common.fn_code_name('LICENSE_TYPE', l.license_type) AS 인허가, l.license_no AS 번호, l.valid_until AS 유효일, l.valid_until - common.fn_business_date() AS 남은일수
FROM resort.license l JOIN resort.property p USING (property_code) WHERE l.valid_until <= common.fn_business_date() + 90 ORDER BY l.valid_until;

-- [02-03] 이번 달 부문별 매출
-- 용도: 경영회의 첫 장. 단위 백만원
SELECT p.short_name AS 사업장, round(sum(gross_amount) FILTER (WHERE revenue_type = '01') / 1e6) AS 테이블, round(sum(gross_amount) FILTER (WHERE revenue_type = '02') / 1e6) AS 머신, round(sum(gross_amount) FILTER (WHERE revenue_type = '03') / 1e6) AS 객실,
       round(sum(gross_amount) FILTER (WHERE revenue_type = '04') / 1e6) AS 식음, round(sum(gross_amount) FILTER (WHERE revenue_type = '05') / 1e6) AS 기타, round(sum(gross_amount) / 1e6) AS 합계
FROM dw.fact_revenue_day f JOIN resort.property p USING (property_code) WHERE date_key >= date_trunc('month', common.fn_business_date() - 1) GROUP BY ROLLUP ((p.sort_order, p.short_name)) ORDER BY p.sort_order NULLS LAST;

-- [02-04] 월 목표 달성률
-- 용도: 지난달 실적 평가
WITH m AS (SELECT (date_trunc('month', common.fn_business_date()) - interval '1 month')::date AS mon),
act AS (SELECT f.property_code, CASE WHEN revenue_type IN ('01','02') THEN 'CASINO_WIN' WHEN revenue_type = '03' THEN 'ROOM_REVENUE' ELSE 'FACILITY_SALES' END AS kpi, sum(gross_amount) AS amt FROM dw.mv_revenue_month f, m WHERE month_start = mon GROUP BY 1, 2
        UNION ALL SELECT property_code, 'VISITS', sum(visit_count) FROM dw.fact_visit_day, m WHERE date_key >= mon AND date_key < mon + interval '1 month' GROUP BY 1)
SELECT p.short_name AS 사업장, t.kpi_code AS 지표, t.target_value AS 목표, a.amt AS 실적, round(100 * a.amt / t.target_value, 1) AS "달성률(%)"
FROM m JOIN resort.kpi_target t ON t.target_month = m.mon JOIN act a ON a.property_code = t.property_code AND a.kpi = t.kpi_code JOIN resort.property p ON p.property_code = t.property_code ORDER BY p.sort_order, t.kpi_code;

-- [02-05] 전년 같은 달과 비교
-- 용도: 계절을 뺀 성장률
SELECT to_char(n.month_start, 'YYYY-MM') AS 월, round(sum(n.gross_amount) / 1e8, 1) AS "올해(억원)", round(sum(o.gross_amount) / 1e8, 1) AS "작년(억원)", round(100 * (sum(n.gross_amount) / sum(o.gross_amount) - 1), 1) AS "증감률(%)"
FROM dw.mv_revenue_month n JOIN dw.mv_revenue_month o ON o.property_code = n.property_code AND o.revenue_type = n.revenue_type AND o.month_start = n.month_start - interval '1 year'
WHERE n.month_start < date_trunc('month', common.fn_business_date()) GROUP BY n.month_start ORDER BY 1;

-- [02-06] 부대업장 매출 순위
-- 용도: 최근 30일, 객단가와 함께
SELECT p.short_name AS 사업장, f.facility_name AS 업장, common.fn_code_name('FACILITY_TYPE', f.facility_type) AS 구분, count(*) AS 전표, sum(s.net_amount) AS 매출, round(sum(s.net_amount) / sum(s.guest_count)) AS 객단가
FROM resort.facility_sale s JOIN resort.facility f USING (facility_id) JOIN resort.property p ON p.property_code = f.property_code WHERE s.business_date > common.fn_business_date() - 30 AND s.sale_status = '01' GROUP BY 1, 2, 3 ORDER BY 매출 DESC;

-- [02-07] 결제수단별 매출 비중
-- 용도: 콤프와 포인트가 차지하는 몫
SELECT common.fn_code_name('PAYMENT_METHOD', payment_method) AS 결제수단, count(*) AS 전표, sum(net_amount + vat_amount) AS 금액, round(100.0 * sum(net_amount + vat_amount) / sum(sum(net_amount + vat_amount)) OVER (), 1) AS "비중(%)"
FROM resort.facility_sale WHERE business_date > common.fn_business_date() - 90 AND sale_status = '01' GROUP BY payment_method ORDER BY 3 DESC;

-- [02-08] 요일별 평균 매출
-- 용도: 주말 집중도
SELECT d.weekday_name AS 요일, round(avg(x.casino) / 1e6) AS "카지노(백만)", round(avg(x.room) / 1e6) AS "객실(백만)", round(avg(x.fac) / 1e6) AS "부대(백만)"
FROM (SELECT date_key, sum(gross_amount) FILTER (WHERE revenue_type IN ('01','02')) AS casino, sum(gross_amount) FILTER (WHERE revenue_type = '03') AS room, sum(gross_amount) FILTER (WHERE revenue_type IN ('04','05')) AS fac FROM dw.fact_revenue_day WHERE date_key > common.fn_business_date() - 365 GROUP BY 1) x
JOIN dw.dim_date d USING (date_key) GROUP BY d.weekday_name, extract(isodow FROM d.date_key) ORDER BY extract(isodow FROM d.date_key);

-- [02-09] 카지노 매출이 객실·부대 매출을 얼마나 끌고 오는지
-- 용도: 복합리조트의 부문 구성. 비카지노 비중
SELECT to_char(month_start, 'YYYY-MM') AS 월, round(100 * sum(gross_amount) FILTER (WHERE revenue_type IN ('01','02')) / sum(gross_amount), 1) AS "카지노(%)", round(100 * sum(gross_amount) FILTER (WHERE revenue_type = '03') / sum(gross_amount), 1) AS "객실(%)", round(100 * sum(gross_amount) FILTER (WHERE revenue_type IN ('04','05')) / sum(gross_amount), 1) AS "부대(%)"
FROM dw.mv_revenue_month WHERE property_code = 'ICN' GROUP BY 1 ORDER BY 1 DESC LIMIT 12;

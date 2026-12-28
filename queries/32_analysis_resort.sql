-- ============================================================================
--  casino 분석 샘플 쿼리 : 32. 경영 분석
-- ============================================================================

-- [32-01] 부문별 공헌이익
-- 용도: 지난 3개월, 매출에서 인건비와 콤프를 뺀 금액. 단위 백만원
WITH rev AS (SELECT CASE WHEN revenue_type IN ('01','02') THEN '01' WHEN revenue_type = '03' THEN '02' ELSE '03' END AS seg, sum(gross_amount) AS amt, sum(comp_amount) AS comp FROM dw.mv_revenue_month WHERE month_start >= date_trunc('month', common.fn_business_date()) - interval '3 months' AND month_start < date_trunc('month', common.fn_business_date()) GROUP BY 1),
lab AS (SELECT segment_code AS seg, sum(labor_cost) AS amt FROM dw.fact_labor_month WHERE month_key >= date_trunc('month', common.fn_business_date()) - interval '3 months' GROUP BY 1)
SELECT common.fn_code_name('SEGMENT', l.seg) AS 부문, round(COALESCE(r.amt, 0) / 1e6) AS 매출, round(l.amt / 1e6) AS 인건비, round(COALESCE(r.comp, 0) / 1e6) AS 콤프, round((COALESCE(r.amt, 0) - l.amt - COALESCE(r.comp, 0)) / 1e6) AS 공헌이익 FROM lab l LEFT JOIN rev r USING (seg) ORDER BY l.seg;

-- [32-02] 기금과 세금이 매출에서 가져가는 몫
-- 용도: 매출이 10% 늘 때 기금과 개별소비세가 얼마나 느는지
SELECT l.property_code AS 사업장, max(l.year_revenue) AS 연매출, sum(l.year_amount) AS 기금과세금, sum(compliance.fn_progressive(l.levy_type, l.year_revenue * 1.1)) AS "매출 10% 늘 때", round(100 * (sum(compliance.fn_progressive(l.levy_type, l.year_revenue * 1.1)) / nullif(sum(l.year_amount), 0) - 1), 1) AS "증가율(%)" FROM compliance.levy l WHERE l.base_month = (SELECT max(base_month) FROM compliance.levy) GROUP BY 1 ORDER BY 1;

-- [32-03] 사업장을 옮겨 다니는 고객
-- 용도: 두 곳 이상 간 고객의 방문과 매출
WITH c AS (SELECT customer_id, count(DISTINCT property_code) AS props, count(DISTINCT business_date) AS visits, sum(casino_win) AS win FROM casino.play_session WHERE business_date > common.fn_business_date() - 365 GROUP BY 1)
SELECT props AS 간사업장수, count(*) AS 고객, round(avg(visits), 1) AS 평균방문, round(avg(win)) AS 인당매출 FROM c GROUP BY 1 ORDER BY 1;

-- [32-04] 환율과 국적별 방문
-- 용도: 엔화가 오르내릴 때 일본인 방문이 따라 움직이는지. 월별 상관계수
SELECT corr(rate, visits) AS "엔화와 일본인 방문의 상관계수", count(*) AS 개월 FROM (SELECT date_trunc('month', f.date_key) AS m, sum(f.visit_count)::float8 AS visits, avg(x.base_rate)::float8 AS rate FROM dw.fact_visit_day f JOIN cage.fx_rate x ON x.rate_date = f.date_key AND x.currency_code = 'JPY' WHERE f.nationality_code = 'JPN' GROUP BY 1) t;

-- [32-05] 최저임금이 오르면 인건비가 얼마나 느는지
-- 용도: 2027년 최저시급에 맞춰 기본급을 올려야 하는 직원과 금액
SELECT e.property_code AS 사업장, count(*) AS 대상, sum(ceil(common.fn_param('MIN_WAGE', DATE '2027-01-01') * common.fn_param('MONTHLY_HOURS')) - e.base_salary) AS 월증가액 FROM hr.employee e WHERE e.employee_status = '01' AND e.base_salary < common.fn_param('MIN_WAGE', DATE '2027-01-01') * common.fn_param('MONTHLY_HOURS') GROUP BY ROLLUP (1) ORDER BY 1 NULLS LAST;

-- [32-06] 서베일런스가 막은 손실
-- 용도: 분기별 사건 손실, 회수액, 매출 1억원당 손실
SELECT i.q AS 분기, i.cnt AS 사건, i.loss AS 손실, i.back AS 회수, round((i.loss - i.back) / nullif(w.win, 0) * 1e8) AS "매출 1억원당 순손실"
FROM (SELECT date_trunc('quarter', business_date)::date AS q, count(*) AS cnt, sum(loss_amount) AS loss, sum(recovered_amount) AS back FROM surveillance.incident GROUP BY 1) i
JOIN (SELECT date_trunc('quarter', business_date)::date AS q, sum(total_win) AS win FROM casino.casino_day WHERE close_status = '03' GROUP BY 1) w USING (q) ORDER BY 1;

-- [32-07] 수요가 큰 날에 인력이 모자랐는지
-- 용도: 딜러 한 명이 맡은 입장객이 많았던 날
SELECT d.business_date AS 영업일, d.property_code AS 사업장, d.visitor_count AS 입장객, w.dealers AS 딜러, round(d.visitor_count::numeric / nullif(w.dealers, 0), 1) AS 딜러당입장객, d.table_count AS 가동테이블 FROM casino.casino_day d JOIN (SELECT s.property_code, s.work_date, count(*) AS dealers FROM hr.work_schedule s JOIN hr.employee e USING (employee_id) WHERE s.work_date > common.fn_business_date() - 90 AND e.job_title = '딜러' AND s.attendance_status IN ('01','02') GROUP BY 1, 2) w ON w.property_code = d.property_code AND w.work_date = d.business_date ORDER BY 5 DESC NULLS LAST LIMIT 10;

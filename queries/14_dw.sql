-- ============================================================================
--  casino 업무 샘플 쿼리 : 14. DW
-- ============================================================================

-- [14-01] 어제 데이터 품질 점검 결과
-- 용도: 모두 0 이어야 정상이다
SELECT check_code AS 번호, check_name AS 점검, error_count AS 건수, checked_at AS 점검시각 FROM dw.dq_result WHERE check_date = (SELECT max(check_date) FROM dw.dq_result) ORDER BY 1;

-- [14-02] 월·부문별 매출 큐브
-- 용도: 사업장, 부문, 합계를 한 번에
SELECT to_char(month_start, 'YYYY-MM') AS 월, COALESCE(property_code, '전체') AS 사업장, COALESCE(common.fn_code_name('REVENUE_TYPE', revenue_type), '전체') AS 부문, round(sum(gross_amount) / 1e6) AS "매출(백만)" FROM dw.mv_revenue_month WHERE month_start >= date_trunc('month', common.fn_business_date()) - interval '2 months' GROUP BY month_start, CUBE (property_code, revenue_type) ORDER BY 1 DESC, 2, 3;

-- [14-03] 하루 매출 추이와 7일 이동평균
-- 용도: 요일 효과를 지운 흐름
SELECT date_key AS 날짜, round(sum(gross_amount) / 1e6) AS "매출(백만)", round(avg(sum(gross_amount)) OVER (ORDER BY date_key ROWS BETWEEN 6 PRECEDING AND CURRENT ROW) / 1e6) AS "7일평균(백만)" FROM dw.fact_revenue_day WHERE date_key > common.fn_business_date() - 45 GROUP BY 1 ORDER BY 1 DESC LIMIT 31;

-- [14-04] 이론매출과 실제매출
-- 용도: 운이 좋았는지 나빴는지. 장기로는 100% 에 가까워진다
SELECT to_char(date_trunc('month', date_key), 'YYYY-MM') AS 월, round(sum(theo_win) / 1e6) AS "이론(백만)", round(sum(win_amount) / 1e6) AS "실제(백만)", round(100 * sum(win_amount) / sum(theo_win), 1) AS "실제/이론(%)" FROM dw.fact_casino_day GROUP BY 1 ORDER BY 1 DESC LIMIT 12;

-- [14-05] 고객군 구성
-- 용도: 지난달 기준
SELECT common.fn_code_name('VALUE_SEGMENT', segment_code) AS 고객군, count(*) AS 고객, round(avg(visit_count), 1) AS 평균방문, round(sum(theo_win) / 1e6) AS "이론매출(백만)", round(100 * sum(theo_win) / sum(sum(theo_win)) OVER (), 1) AS "비중(%)" FROM dw.customer_value WHERE snapshot_month = (SELECT max(snapshot_month) FROM dw.customer_value) GROUP BY segment_code ORDER BY segment_code;

-- [14-06] 고객군 이동
-- 용도: 석 달 전과 지금. 핵심 고객이 어디로 갔는지
SELECT common.fn_code_name('VALUE_SEGMENT', a.segment_code) AS "석 달 전", common.fn_code_name('VALUE_SEGMENT', b.segment_code) AS 지금, count(*) AS 고객 FROM dw.customer_value b JOIN dw.customer_value a ON a.customer_id = b.customer_id AND a.snapshot_month = b.snapshot_month - interval '3 months'
WHERE b.snapshot_month = (SELECT max(snapshot_month) FROM dw.customer_value) GROUP BY a.segment_code, b.segment_code ORDER BY a.segment_code, b.segment_code;

-- [14-07] 국적별 매출 비중 변화
-- 용도: 올해와 작년 같은 기간
SELECT c.country_name AS 국적, round(100 * sum(win_amount) FILTER (WHERE extract(year FROM date_key) = 2025) / sum(sum(win_amount) FILTER (WHERE extract(year FROM date_key) = 2025)) OVER (), 1) AS "2025(%)", round(100 * sum(win_amount) FILTER (WHERE extract(year FROM date_key) = 2026) / sum(sum(win_amount) FILTER (WHERE extract(year FROM date_key) = 2026)) OVER (), 1) AS "2026(%)"
FROM dw.fact_visit_day f JOIN common.country c ON c.country_code = f.nationality_code GROUP BY 1 ORDER BY 3 DESC;

-- [14-08] 구체화 뷰를 다시 만들어야 하는지
-- 용도: 월 매출 구체화 뷰와 일별 사실의 차이. 0 이어야 한다
SELECT (SELECT sum(gross_amount) FROM dw.fact_revenue_day) - (SELECT sum(gross_amount) FROM dw.mv_revenue_month) AS 차이;

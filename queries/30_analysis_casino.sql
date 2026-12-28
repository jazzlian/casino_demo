-- ============================================================================
--  casino 분석 샘플 쿼리 : 30. 카지노 분석
-- ============================================================================

-- [30-01] 홀드율이 운인지 문제인지
-- 용도: 테이블별 이론매출과 실제매출의 차이를 표준편차로 나눈 값. ±3 을 넘으면 운으로 보기 어렵다
SELECT t.property_code AS 사업장, t.table_no AS 테이블, g.game_name AS 게임, x.days AS 일수, round(x.drop_amount / 1e6) AS "드롭(백만)", round(100 * x.win / x.drop_amount, 1) AS "실제(%)", round(100 * g.expected_hold, 1) AS "기준(%)", round(((x.win - x.drop_amount * g.expected_hold) / nullif(x.sd * sqrt(x.days), 0))::numeric, 2) AS "표준점수"
FROM (SELECT d.table_id, count(*) AS days, sum(d.drop_amount) AS drop_amount, sum(d.win_amount) AS win, stddev(d.win_amount - d.drop_amount * gm.expected_hold) AS sd
      FROM casino.table_day d JOIN casino.gaming_table gt USING (table_id) JOIN casino.game gm USING (game_code) WHERE d.business_date > common.fn_business_date() - 180 AND d.day_status = '04' AND d.drop_amount > 0 GROUP BY 1 HAVING count(*) >= 60) x
JOIN casino.gaming_table t USING (table_id) JOIN casino.game g USING (game_code) ORDER BY abs((x.win - x.drop_amount * g.expected_hold) / nullif(x.sd * sqrt(x.days), 0)) DESC LIMIT 15;

-- [30-02] 필·회수 전표가 잦은 테이블
-- 용도: 개시칩스 기준이 맞지 않으면 전표가 늘어난다
SELECT t.property_code AS 사업장, t.table_no AS 테이블, t.standard_float AS 기준보유액, count(*) FILTER (WHERE s.slip_type = '01') AS 필, count(*) FILTER (WHERE s.slip_type = '02') AS 회수, round(avg(s.amount)) AS 평균금액 FROM casino.chip_slip s JOIN casino.gaming_table t USING (table_id) WHERE s.business_date > common.fn_business_date() - 60 AND s.slip_status = '01' GROUP BY t.table_id ORDER BY count(*) DESC LIMIT 15;

-- [30-03] 고객 집중도
-- 용도: 상위 1%, 5%, 10% 고객이 1년 매출에서 차지하는 비중
WITH c AS (SELECT customer_id, sum(theo_win) AS theo FROM casino.play_session WHERE business_date > common.fn_business_date() - 365 GROUP BY 1), r AS (SELECT theo, percent_rank() OVER (ORDER BY theo DESC) AS pr, sum(theo) OVER () AS total FROM c)
SELECT v.label AS 구간, count(*) FILTER (WHERE pr <= v.p) AS 고객, round(100 * sum(theo) FILTER (WHERE pr <= v.p) / max(total), 1) AS "이론매출비중(%)" FROM r CROSS JOIN (VALUES ('상위 1%', 0.01), ('상위 5%', 0.05), ('상위 10%', 0.10), ('상위 25%', 0.25)) v(label, p) GROUP BY v.label, v.p ORDER BY v.p;

-- [30-04] 첫 방문 뒤 다시 온 비율
-- 용도: 처음 온 달별 코호트. 1개월, 3개월, 6개월 안에 다시 왔는지
WITH f AS (SELECT customer_id, min(business_date) AS first_day FROM casino.play_session GROUP BY 1), v AS (SELECT DISTINCT customer_id, business_date FROM casino.play_session)
SELECT to_char(date_trunc('month', f.first_day), 'YYYY-MM') AS 첫방문월, count(DISTINCT f.customer_id) AS 고객, round(100.0 * count(DISTINCT v.customer_id) FILTER (WHERE v.business_date <= f.first_day + 30) / count(DISTINCT f.customer_id), 1) AS "1개월(%)", round(100.0 * count(DISTINCT v.customer_id) FILTER (WHERE v.business_date <= f.first_day + 91) / count(DISTINCT f.customer_id), 1) AS "3개월(%)", round(100.0 * count(DISTINCT v.customer_id) FILTER (WHERE v.business_date <= f.first_day + 182) / count(DISTINCT f.customer_id), 1) AS "6개월(%)"
FROM f LEFT JOIN v ON v.customer_id = f.customer_id AND v.business_date > f.first_day WHERE f.first_day >= DATE '2025-07-01' AND f.first_day < common.fn_business_date() - 182 GROUP BY 1 ORDER BY 1;

-- [30-05] 머신 배치 효율
-- 용도: 모델별 하루 매출, 회전율, 배당률
SELECT m.manufacturer AS 제조사, m.model_name AS 모델, count(DISTINCT m.machine_id) AS 대수, round(sum(d.win_amount) / count(*)) AS 대당일매출, round(sum(d.coin_in) / nullif(sum(d.bill_in + d.ticket_in), 0), 1) AS 회전, round(100 * sum(d.coin_out) / nullif(sum(d.coin_in), 0), 2) AS "배당률(%)" FROM casino.machine_day d JOIN casino.gaming_machine m USING (machine_id) WHERE d.business_date > common.fn_business_date() - 90 GROUP BY 1, 2 ORDER BY 4 DESC;

-- [30-06] 시간대별 게임 테이블 수요
-- 용도: 요일과 시간에 따라 동시에 진행한 게임 수. 테이블을 몇 대 열지 정한다
SELECT extract(hour FROM h) AS 시, round(avg(n) FILTER (WHERE extract(isodow FROM h) BETWEEN 1 AND 4), 1) AS "월~목", round(avg(n) FILTER (WHERE extract(isodow FROM h) IN (5, 6)), 1) AS "금·토", round(avg(n) FILTER (WHERE extract(isodow FROM h) = 7), 1) AS 일
FROM (SELECT h, count(s.session_id) AS n FROM generate_series((common.fn_business_date() - 28)::timestamptz, (common.fn_business_date() - 1)::timestamptz, interval '1 hour') h LEFT JOIN casino.play_session s ON s.business_date BETWEEN common.fn_business_date() - 29 AND common.fn_business_date() - 1 AND s.property_code = 'ICN' AND s.table_id IS NOT NULL AND s.started_at < h + interval '1 hour' AND s.ended_at > h GROUP BY 1) x GROUP BY 1 ORDER BY 1;

-- [30-07] 크레딧 회수 기간
-- 용도: 발행 월별로 며칠 만에 갚았는지, 아직 남은 비율
SELECT to_char(date_trunc('month', issued_date), 'YYYY-MM') AS 발행월, count(*) AS 건수, sum(amount) AS 발행금액, round(avg(settled_date - issued_date), 1) AS 평균상환일, round(100 * sum(amount - settled_amount) / sum(amount), 1) AS "미상환(%)" FROM cage.marker GROUP BY 1 ORDER BY 1 DESC LIMIT 12;

-- [30-08] 콤프를 준 고객이 더 오는지
-- 용도: 같은 등급 안에서 콤프를 받은 고객과 받지 않은 고객의 다음 90일 방문
WITH base AS (SELECT DISTINCT s.customer_id, m.tier_code FROM casino.play_session s JOIN customer.membership m USING (customer_id) WHERE s.business_date BETWEEN common.fn_business_date() - 180 AND common.fn_business_date() - 91 AND m.tier_code >= '03'),
gift AS (SELECT DISTINCT customer_id FROM customer.comp WHERE issued_date BETWEEN common.fn_business_date() - 180 AND common.fn_business_date() - 91), after AS (SELECT customer_id, count(DISTINCT business_date) AS visits FROM casino.play_session WHERE business_date BETWEEN common.fn_business_date() - 90 AND common.fn_business_date() - 1 GROUP BY 1)
SELECT t.tier_name AS 등급, CASE WHEN g.customer_id IS NULL THEN '받지 않음' ELSE '받음' END AS 콤프, count(*) AS 고객, round(100.0 * count(a.customer_id) / count(*), 1) AS "재방문(%)", round(avg(COALESCE(a.visits, 0)), 2) AS 평균방문 FROM base b JOIN customer.tier t USING (tier_code) LEFT JOIN gift g USING (customer_id) LEFT JOIN after a USING (customer_id) GROUP BY t.tier_code, t.tier_name, 2 ORDER BY t.tier_code, 2;

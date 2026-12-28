-- ============================================================================
--  casino 업무 샘플 쿼리 : 03. 고객
-- ============================================================================

-- [03-01] 고객 검색
-- 용도: 이름이나 고객번호로 찾기. 화면에서는 이름을 가려 보여 준다
WITH input AS (SELECT customer_name AS q FROM customer.customer WHERE casino_yn = 'Y' ORDER BY customer_id LIMIT 1)
SELECT c.customer_no AS 고객번호, c.customer_name AS 성명, n.country_name AS 국적, c.birth_date AS 생년월일, t.tier_name AS 등급, common.fn_code_name('CUSTOMER_STATUS', c.customer_status) AS 상태
FROM input i JOIN customer.customer c ON c.customer_name = i.q JOIN common.country n ON n.country_code = c.nationality_code LEFT JOIN customer.membership m USING (customer_id) LEFT JOIN customer.tier t USING (tier_code) ORDER BY 1;

-- [03-02] 고객 종합 정보
-- 용도: 카지노, 호텔, 멤버십을 한 줄로
WITH input AS (SELECT customer_id FROM customer.membership WHERE tier_code = '05' ORDER BY point_balance DESC LIMIT 1)
SELECT c.customer_no AS 고객번호, c.customer_name AS 성명, t.tier_name AS 등급, m.point_balance AS 포인트, common.fn_code_name('RISK_GRADE', c.risk_grade) AS 위험등급, c.next_kyc_date AS 다음고객확인일,
       (SELECT count(*) FROM casino.admission a WHERE a.customer_id = c.customer_id AND a.decision = '01' AND a.business_date > common.fn_business_date() - 365) AS "1년방문", (SELECT sum(casino_win) FROM casino.play_session s WHERE s.customer_id = c.customer_id AND s.business_date > common.fn_business_date() - 365) AS "1년매출",
       (SELECT count(*) FROM hotel.stay s WHERE s.customer_id = c.customer_id) AS 투숙횟수, l.limit_amount AS 크레딧한도
FROM input JOIN customer.customer c USING (customer_id) JOIN customer.membership m USING (customer_id) JOIN customer.tier t USING (tier_code) LEFT JOIN cage.credit_line l USING (customer_id);

-- [03-03] 고객 활동 타임라인
-- 용도: 최근 90일에 무엇을 했는지 시간 순서로
WITH input AS (SELECT customer_id FROM casino.admission WHERE business_date > common.fn_business_date() - 90 AND decision = '01' GROUP BY 1 ORDER BY count(*) DESC, 1 LIMIT 1)
SELECT at AS 일시, what AS 구분, detail AS 내용 FROM input CROSS JOIN LATERAL (
    SELECT admitted_at AS at, '입장' AS what, property_code || ' 카지노' AS detail FROM casino.admission a WHERE a.customer_id = input.customer_id AND business_date > common.fn_business_date() - 90 AND decision = '01'
    UNION ALL SELECT txn_at, common.fn_code_name('CAGE_TXN_TYPE', txn_type), to_char(GREATEST(cash_in, cash_out, chip_in, chip_out), 'FM999,999,999,999') || '원' FROM cage.cage_transaction t WHERE t.customer_id = input.customer_id AND business_date > common.fn_business_date() - 90
    UNION ALL SELECT check_in_at, '투숙', s.property_code || ' ' || planned_departure_date - check_in_date || '박' FROM hotel.stay s WHERE s.customer_id = input.customer_id AND check_in_date > common.fn_business_date() - 90) x ORDER BY at DESC LIMIT 40;

-- [03-04] 등급별 고객 수와 매출 기여
-- 용도: 상위 등급 의존도
SELECT t.tier_name AS 등급, count(*) AS 회원, sum(v.visits) AS "1년입장", round(sum(v.win) / 1e8, 1) AS "매출(억원)", round(100 * sum(v.win) / sum(sum(v.win)) OVER (), 1) AS "비중(%)"
FROM customer.membership m JOIN customer.tier t USING (tier_code) LEFT JOIN (SELECT customer_id, count(DISTINCT business_date) AS visits, sum(casino_win) AS win FROM casino.play_session WHERE business_date > common.fn_business_date() - 365 GROUP BY 1) v USING (customer_id) GROUP BY t.tier_code, t.tier_name ORDER BY t.tier_code;

-- [03-05] 포인트 내역
-- 용도: 잔액이 원장 합계와 같은지 함께 확인
WITH input AS (SELECT customer_id FROM customer.point_ledger WHERE entry_type = '03' ORDER BY ledger_id DESC LIMIT 1)
SELECT l.business_date AS 영업일, common.fn_code_name('POINT_ENTRY_TYPE', l.entry_type) AS 구분, l.point_amount AS 포인트, sum(l.point_amount) OVER (ORDER BY l.business_date, l.ledger_id) AS 누계, m.point_balance AS 현재잔액
FROM input JOIN customer.point_ledger l USING (customer_id) JOIN customer.membership m USING (customer_id) ORDER BY l.business_date DESC, l.ledger_id DESC LIMIT 20;

-- [03-06] 콤프 발급 현황
-- 용도: 이번 분기 구분별 금액
SELECT p.short_name AS 사업장, common.fn_code_name('COMP_TYPE', c.comp_type) AS 구분, count(*) AS 건수, sum(c.amount) AS 금액, count(*) FILTER (WHERE c.approved_by IS NOT NULL) AS 총괄승인
FROM customer.comp c JOIN resort.property p USING (property_code) WHERE c.issued_date >= date_trunc('quarter', common.fn_business_date()) AND c.comp_status <> '03' GROUP BY p.sort_order, 1, 2 ORDER BY p.sort_order, 2;

-- [03-07] 등급 콤프율을 넘겨 받은 고객
-- 용도: 지난 1년 콤프를 이론매출로 나눠 과다 지급 점검
SELECT c.customer_no AS 고객번호, t.tier_name AS 등급, v.theo_win AS 이론매출, v.comp_amount AS 콤프, round(100 * v.comp_amount / nullif(v.theo_win, 0), 1) AS "콤프율(%)", round(100 * t.comp_rate, 1) AS "기준(%)"
FROM dw.customer_value v JOIN customer.customer c USING (customer_id) JOIN customer.membership m USING (customer_id) JOIN customer.tier t USING (tier_code)
WHERE v.snapshot_month = (SELECT max(snapshot_month) FROM dw.customer_value) AND v.comp_amount > v.theo_win * t.comp_rate AND v.comp_amount >= 1000000 ORDER BY v.comp_amount - v.theo_win * t.comp_rate DESC LIMIT 20;

-- [03-08] 적용 중인 출입제한
-- 용도: 사유별 인원과 기간
SELECT common.fn_code_name('EXCLUSION_TYPE', exclusion_type) AS 사유, count(*) AS 인원, count(*) FILTER (WHERE property_code IS NOT NULL) AS 한사업장만, count(*) FILTER (WHERE end_date IS NULL) AS 기한없음, min(end_date) AS 가장빠른종료일
FROM customer.exclusion WHERE exclusion_status = '01' GROUP BY exclusion_type ORDER BY 1;

-- [03-09] 한 달 안에 끝나는 출입제한
-- 용도: 본인이 신청한 고객에게 연장할지 묻기
SELECT c.customer_no AS 고객번호, common.fn_code_name('EXCLUSION_TYPE', e.exclusion_type) AS 사유, e.start_date AS 시작, e.end_date AS 종료 FROM customer.exclusion e JOIN customer.customer c USING (customer_id)
WHERE e.exclusion_status = '01' AND e.end_date BETWEEN common.fn_business_date() AND common.fn_business_date() + 30 ORDER BY e.end_date;

-- [03-10] 이탈 위험 고객
-- 용도: 1년 이론매출이 크지만 90일 넘게 오지 않은 고객에게 연락
SELECT c.customer_no AS 고객번호, n.country_name AS 국적, t.tier_name AS 등급, v.last_visit_date AS 최근방문, v.visit_count AS 방문, v.theo_win AS 이론매출, m.host_user_id AS 담당호스트
FROM dw.customer_value v JOIN customer.customer c USING (customer_id) JOIN common.country n ON n.country_code = c.nationality_code JOIN customer.membership m USING (customer_id) JOIN customer.tier t USING (tier_code)
WHERE v.snapshot_month = (SELECT max(snapshot_month) FROM dw.customer_value) AND v.segment_code = '04' AND c.marketing_yn = 'Y' ORDER BY v.theo_win DESC LIMIT 20;

-- [03-11] 카지노와 호텔을 함께 쓴 고객
-- 용도: 복합 이용 고객의 씀씀이
WITH g AS (SELECT customer_id, sum(casino_win) AS win FROM casino.play_session WHERE business_date > common.fn_business_date() - 365 GROUP BY 1), h AS (SELECT DISTINCT customer_id FROM hotel.stay WHERE check_in_date > common.fn_business_date() - 365)
SELECT CASE WHEN h.customer_id IS NULL THEN '카지노만' ELSE '카지노와 호텔' END AS 이용, count(*) AS 고객, round(avg(g.win)) AS 인당카지노매출 FROM g LEFT JOIN h USING (customer_id) GROUP BY 1 ORDER BY 1;

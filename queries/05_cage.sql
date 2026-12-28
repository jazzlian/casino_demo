-- ============================================================================
--  casino 업무 샘플 쿼리 : 05. 케이지
-- ============================================================================

-- [05-01] 오늘 환율
-- 용도: 케이지 창구 안내
SELECT currency_code AS 통화, base_rate AS 매매기준율, buy_rate AS 매입율, sell_rate AS 매도율, round(100 * (base_rate / lag(base_rate) OVER (PARTITION BY currency_code ORDER BY rate_date) - 1), 2) AS "전일대비(%)"
FROM cage.fx_rate WHERE rate_date >= common.fn_business_date() - 1 ORDER BY rate_date DESC, currency_code LIMIT 6;

-- [05-02] 하루 거래 요약
-- 용도: 거래 구분별 건수와 금액
SELECT common.fn_code_name('CAGE_TXN_TYPE', txn_type) AS 거래, count(*) AS 건수, sum(cash_in) AS 받은현금, sum(cash_out) AS 준현금, sum(chip_in) AS 받은칩스, sum(chip_out) AS 준칩스
FROM cage.cage_transaction WHERE business_date = common.fn_business_date() - 1 AND property_code = 'ICN' AND txn_status = '01' GROUP BY txn_type ORDER BY txn_type;

-- [05-03] 케이지 시재 마감
-- 용도: 예상 시재와 실사 시재
SELECT p.short_name AS 사업장, c.opening_cash AS 개시현금, c.cash_in AS 입금, c.cash_out AS 출금, c.count_in AS 계수실인계, c.bank_in - c.bank_out AS 은행, c.expected_cash AS 예상, c.counted_cash AS 실사, c.counted_cash - c.expected_cash AS 과부족
FROM cage.cage_day c JOIN resort.property p USING (property_code) WHERE c.business_date = common.fn_business_date() - 1 ORDER BY p.sort_order;

-- [05-04] 시재 과부족 이력
-- 용도: 1년 동안 맞지 않은 날
SELECT c.business_date AS 영업일, c.property_code AS 사업장, c.counted_cash - c.expected_cash AS 과부족, u.user_name AS 실사자 FROM cage.cage_day c LEFT JOIN common.app_user u ON u.user_id = c.counted_by WHERE c.counted_cash <> c.expected_cash AND c.business_date > common.fn_business_date() - 365 ORDER BY 1 DESC;

-- [05-05] 권종별 실사 내역
-- 용도: 어제 인천 케이지
SELECT CASE item_type WHEN '01' THEN '원화' ELSE '칩스' END AS 구분, face_value AS 액면, quantity AS 수량, amount AS 금액 FROM cage.cage_count WHERE business_date = common.fn_business_date() - 1 AND property_code = 'ICN' ORDER BY item_type, face_value DESC;

-- [05-06] 통화별 환전
-- 용도: 최근 30일 매입과 매도
SELECT currency_code AS 통화, count(*) FILTER (WHERE txn_type = '01') AS 매입건수, sum(foreign_amount) FILTER (WHERE txn_type = '01') AS 매입외화, count(*) FILTER (WHERE txn_type = '02') AS 매도건수, sum(foreign_amount) FILTER (WHERE txn_type = '02') AS 매도외화, sum(cash_out - cash_in) AS 순매입원화
FROM cage.cage_transaction WHERE business_date > common.fn_business_date() - 30 AND txn_type IN ('01','02') AND txn_status = '01' GROUP BY 1 ORDER BY 6 DESC;

-- [05-07] 상환하지 않은 크레딧
-- 용도: 기한이 지난 것부터
SELECT m.marker_no AS 번호, c.customer_no AS 고객번호, m.property_code AS 사업장, m.issued_date AS 발행일, m.amount - m.settled_amount AS 잔액, m.due_date AS 기한, common.fn_business_date() - m.due_date AS 지난일수, common.fn_code_name('MARKER_STATUS', m.marker_status) AS 상태
FROM cage.marker m JOIN customer.customer c USING (customer_id) WHERE m.marker_status <> '02' ORDER BY m.due_date LIMIT 30;

-- [05-08] 크레딧 한도 사용률
-- 용도: 한도에 가까운 고객
SELECT c.customer_no AS 고객번호, l.limit_amount AS 한도, COALESCE(sum(m.amount - m.settled_amount), 0) AS 사용액, round(100 * COALESCE(sum(m.amount - m.settled_amount), 0) / l.limit_amount, 1) AS "사용률(%)", l.review_date AS 재심사일
FROM cage.credit_line l JOIN customer.customer c USING (customer_id) LEFT JOIN cage.marker m ON m.customer_id = l.customer_id AND m.marker_status <> '02' WHERE l.line_status = '01' GROUP BY c.customer_no, l.customer_id ORDER BY 4 DESC LIMIT 15;

-- [05-09] 고객확인 기준을 넘은 거래
-- 용도: 칩스 300만원, 외화 1만달러 이상인데 확인 표시가 없는 거래. 결과가 비어 있어야 정상이다
SELECT txn_id AS 거래번호, business_date AS 영업일, common.fn_code_name('CAGE_TXN_TYPE', txn_type) AS 거래, GREATEST(chip_in, chip_out) AS 칩스, usd_amount AS 미화환산 FROM cage.cage_transaction
WHERE business_date > common.fn_business_date() - 90 AND kyc_checked_yn = 'N' AND (GREATEST(chip_in, chip_out) >= (SELECT common.fn_param('KYC_CHIP_AMOUNT')) OR usd_amount >= (SELECT common.fn_param('KYC_FX_USD')));

-- [05-10] 출납원별 거래량
-- 용도: 창구 인력 배치
SELECT u.user_name AS 출납원, t.property_code AS 사업장, count(*) AS 거래, sum(t.cash_in + t.cash_out) AS 현금취급액 FROM cage.cage_transaction t JOIN common.app_user u ON u.user_id = t.cashier_user_id WHERE t.business_date > common.fn_business_date() - 30 GROUP BY 1, 2 ORDER BY 3 DESC LIMIT 15;

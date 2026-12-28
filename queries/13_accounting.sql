-- ============================================================================
--  casino 업무 샘플 쿼리 : 13. 회계
-- ============================================================================

-- [13-01] 사업장별 월 손익
-- 용도: 지난달 수익과 비용
SELECT a.account_code AS 계정, a.account_name AS 계정명, sum(j.credit_amount - j.debit_amount) FILTER (WHERE j.property_code = 'ICN') AS 인천, sum(j.credit_amount - j.debit_amount) FILTER (WHERE j.property_code = 'SEL') AS 서울, sum(j.credit_amount - j.debit_amount) FILTER (WHERE j.property_code = 'PUS') AS 부산, sum(j.credit_amount - j.debit_amount) FILTER (WHERE j.property_code = 'CJU') AS 제주, sum(j.credit_amount - j.debit_amount) AS 합계
FROM accounting.journal_entry j JOIN accounting.gl_account a USING (account_code) WHERE a.account_code >= '4000' AND j.entry_date >= date_trunc('month', common.fn_business_date()) - interval '1 month' AND j.entry_date < date_trunc('month', common.fn_business_date()) GROUP BY 1, 2 ORDER BY 1;

-- [13-02] 시산표
-- 용도: 계정별 누계 잔액. 차변과 대변의 합이 같다
SELECT a.account_code AS 계정, a.account_name AS 계정명, sum(j.debit_amount) AS 차변, sum(j.credit_amount) AS 대변, sum(j.debit_amount - j.credit_amount) AS 잔액 FROM accounting.journal_entry j JOIN accounting.gl_account a USING (account_code) GROUP BY ROLLUP ((a.account_code, a.account_name)) ORDER BY 1 NULLS LAST;

-- [13-03] 하루 전표
-- 용도: 어제 인천 사업장
SELECT journal_no AS 전표번호, line_no AS 줄, account_code || ' ' || account_name AS 계정, debit_amount AS 차변, credit_amount AS 대변, description AS 적요 FROM accounting.journal_entry JOIN accounting.gl_account USING (account_code) WHERE entry_date = common.fn_business_date() - 1 AND property_code = 'ICN' ORDER BY 1, 2;

-- [13-04] 고객에게 갚아야 할 돈
-- 용도: 칩스, 티켓, 잭팟, 포인트 부채
SELECT a.account_name AS 부채, sum(j.credit_amount - j.debit_amount) AS 잔액 FROM accounting.journal_entry j JOIN accounting.gl_account a USING (account_code) WHERE a.account_code IN ('2010','2020','2030','2050') GROUP BY a.account_code, 1 ORDER BY a.account_code;

-- [13-05] 업무 원장과 회계 잔액 비교
-- 용도: 부채와 채권 잔액의 근거. 차이가 0 이어야 한다
SELECT v.item AS 항목, v.ledger AS 업무원장, v.gl AS 회계잔액, v.ledger - v.gl AS 차이 FROM (
SELECT '칩스부채 = 고객 보유 칩스 증가' AS item, (SELECT sum(outstanding_chip) FROM casino.v_chip_position WHERE business_date = common.fn_business_date() - 1) AS ledger, (SELECT sum(credit_amount - debit_amount) FROM accounting.journal_entry WHERE account_code = '2010') AS gl
UNION ALL SELECT '티켓부채 = 어제까지 발권한 미사용 티켓', (SELECT sum(amount) FROM tito.ticket k WHERE business_date < common.fn_business_date() AND (redeemed_date IS NULL OR redeemed_date >= common.fn_business_date()) AND NOT (ticket_status = '03' AND valid_until < common.fn_business_date() - 1)
      AND NOT (ticket_status = '04' AND EXISTS (SELECT 1 FROM tito.ticket_event e WHERE e.ticket_id = k.ticket_id AND e.event_type = '05' AND e.event_at < common.fn_business_date()))), (SELECT sum(credit_amount - debit_amount) FROM accounting.journal_entry WHERE account_code = '2020')) v;

-- [13-06] 콤프 비용률
-- 용도: 카지노 매출 가운데 콤프로 돌려준 몫
SELECT to_char(date_trunc('month', entry_date), 'YYYY-MM') AS 월, sum(credit_amount - debit_amount) FILTER (WHERE account_code IN ('4010','4020')) AS 카지노매출, sum(debit_amount - credit_amount) FILTER (WHERE account_code = '5050') AS 콤프비용, round(100 * sum(debit_amount - credit_amount) FILTER (WHERE account_code = '5050') / sum(credit_amount - debit_amount) FILTER (WHERE account_code IN ('4010','4020')), 1) AS "비율(%)"
FROM accounting.journal_entry WHERE account_code IN ('4010','4020','5050') GROUP BY 1 ORDER BY 1 DESC LIMIT 12;

-- [13-07] 부가세 예수금
-- 용도: 분기 신고 전 확인
SELECT to_char(date_trunc('quarter', entry_date), 'YYYY') || ' ' || extract(quarter FROM min(entry_date)) || '분기' AS 분기, property_code AS 사업장, sum(credit_amount - debit_amount) AS 부가세 FROM accounting.journal_entry WHERE account_code = '2040' GROUP BY date_trunc('quarter', entry_date), 2 ORDER BY min(entry_date) DESC, 2 LIMIT 8;

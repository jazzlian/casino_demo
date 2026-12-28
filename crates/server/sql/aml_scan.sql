-- 자금세탁방지 일배치. 다시 실행해도 결과가 중복되지 않는다.
-- CTR: 보고법인 단위로 영업장을 합산하고, 현금 영수와 지급을 따로 판단한다
INSERT INTO cmp.ctr_report (company_id, customer_id, biz_date, cash_in, cash_out, due_on)
SELECT p.company_id, t.customer_id, t.biz_date,
       coalesce(sum(t.krw_amount) FILTER (WHERE t.txn_type = 'CHIP_BUY'), 0),
       coalesce(sum(t.krw_amount) FILTER (WHERE t.txn_type = 'CHIP_CASH'), 0),
       t.biz_date + 30
FROM cms.cage_txn t JOIN ir.property p ON p.property_id = t.casino_id
WHERE t.pay_method = 'CASH' AND t.txn_type IN ('CHIP_BUY','CHIP_CASH') AND t.customer_id IS NOT NULL
GROUP BY 1, 2, 3
HAVING coalesce(sum(t.krw_amount) FILTER (WHERE t.txn_type = 'CHIP_BUY'), 0) >= 10000000
    OR coalesce(sum(t.krw_amount) FILTER (WHERE t.txn_type = 'CHIP_CASH'), 0) >= 10000000
ON CONFLICT (company_id, customer_id, biz_date)
DO UPDATE SET cash_in = excluded.cash_in, cash_out = excluded.cash_out
WHERE cmp.ctr_report.status = 'PENDING';

-- STR 규칙 SPLIT: 7일 안에 일 현금 칩스구매 합계가 800만원 이상 1천만원 미만인 날이 4일 이상
INSERT INTO cmp.str_case (company_id, customer_id, rule_code, window_from, window_to, evidence)
SELECT company_id, customer_id, 'SPLIT', biz_date, last_day,
       format('7일 동안 %s일에 걸쳐 1천만원 미만 현금 칩스구매 반복, 합계 %s원', n, to_char(total, 'FM999,999,999,999'))
FROM (
  SELECT d.*, count(*) OVER w AS n, sum(amt) OVER w AS total, max(biz_date) OVER w AS last_day,
         lag(biz_date) OVER (PARTITION BY company_id, customer_id ORDER BY biz_date) AS prev_day
  FROM (
    SELECT p.company_id, t.customer_id, t.biz_date, sum(t.krw_amount) AS amt
    FROM cms.cage_txn t JOIN ir.property p ON p.property_id = t.casino_id
    WHERE t.pay_method = 'CASH' AND t.txn_type = 'CHIP_BUY' AND t.customer_id IS NOT NULL
    GROUP BY 1, 2, 3 HAVING sum(t.krw_amount) >= 8000000 AND sum(t.krw_amount) < 10000000
  ) d
  WINDOW w AS (PARTITION BY company_id, customer_id ORDER BY biz_date RANGE BETWEEN CURRENT ROW AND interval '6 days' FOLLOWING)
) x
WHERE n >= 4 AND (prev_day IS NULL OR biz_date - prev_day > 6)
ON CONFLICT DO NOTHING;

-- STR 규칙 NO_PLAY: 같은 날 현금 2천만원 이상 칩스를 사고 90% 이상을 되바꿨는데 게임기록이 없음
INSERT INTO cmp.str_case (company_id, customer_id, rule_code, window_from, window_to, evidence)
SELECT p.company_id, t.customer_id, 'NO_PLAY', t.biz_date, t.biz_date,
       format('칩스구매 %s원, 환전 %s원, 게임기록 없음',
              to_char(sum(t.krw_amount) FILTER (WHERE t.txn_type = 'CHIP_BUY'), 'FM999,999,999,999'),
              to_char(sum(t.krw_amount) FILTER (WHERE t.txn_type = 'CHIP_CASH'), 'FM999,999,999,999'))
FROM cms.cage_txn t JOIN ir.property p ON p.property_id = t.casino_id
WHERE t.pay_method = 'CASH' AND t.customer_id IS NOT NULL AND t.txn_type IN ('CHIP_BUY','CHIP_CASH')
  AND NOT EXISTS (SELECT 1 FROM cms.player_session s WHERE s.customer_id = t.customer_id AND s.biz_date = t.biz_date)
GROUP BY 1, 2, t.biz_date
HAVING sum(t.krw_amount) FILTER (WHERE t.txn_type = 'CHIP_BUY') >= 20000000
   AND sum(t.krw_amount) FILTER (WHERE t.txn_type = 'CHIP_CASH') >= 0.9 * sum(t.krw_amount) FILTER (WHERE t.txn_type = 'CHIP_BUY')
ON CONFLICT DO NOTHING;

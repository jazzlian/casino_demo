-- ============================================================================
--  casino 업무 샘플 트랜잭션 : 21. 케이지 (환전 → 칩스 교환 → 크레딧 발행·상환 → 티켓 지급)
--
--  * 파일 전체를 한 번에 실행한다(psql -f, DBeaver "스크립트 실행", pgAdmin 실행 버튼).
--  * 마지막이 ROLLBACK 이라 데이터는 바뀌지 않는다. 실제로 저장하려면 COMMIT 으로 바꾼다.
--  * 처리 중인 키는 임시 테이블 tx 한 행에 모아 두고 다음 단계에서 이어 쓴다(트랜잭션이 끝나면 사라진다).
-- ============================================================================
BEGIN;
SET LOCAL casino.user_id = 'DEMO';

-- 0) 입력값: 오늘 인천에 들어온 중국인 고객과, 크레딧 한도가 있는 고객, 아직 쓰지 않은 티켓
CREATE TEMP TABLE tx ON COMMIT DROP AS
SELECT common.fn_business_date() AS biz_date, 'ICN'::char(3) AS property_code, a.admission_id, a.customer_id, l.customer_id AS credit_customer_id, k.ticket_id, k.validation_no, 12000::numeric AS usd,
       (SELECT user_id FROM common.app_user WHERE role_code = 'CAGE' AND property_code = 'ICN' ORDER BY user_id LIMIT 1) AS cashier,
       (SELECT user_id FROM common.app_user WHERE role_code = 'CASINO_MANAGER' AND property_code = 'ICN' ORDER BY user_id LIMIT 1) AS manager
FROM (SELECT admission_id, customer_id FROM casino.admission WHERE business_date = common.fn_business_date() AND property_code = 'ICN' AND decision = '01' AND nationality_code = 'CHN' ORDER BY admission_id LIMIT 1) a
CROSS JOIN (SELECT c.customer_id FROM cage.credit_line c WHERE c.line_status = '01' AND c.limit_amount >= 100000000 AND NOT EXISTS (SELECT 1 FROM cage.marker m WHERE m.customer_id = c.customer_id AND m.marker_status <> '02') ORDER BY 1 LIMIT 1) l
CROSS JOIN (SELECT ticket_id, validation_no FROM tito.ticket WHERE ticket_status = '01' AND property_code = 'ICN' AND valid_until >= common.fn_business_date() ORDER BY ticket_id DESC LIMIT 1) k;

-- 1) 외화 매입: 12,000 달러. 미화 1만 달러 이상이라 고객확인을 하고 그 표시를 남긴다
INSERT INTO cage.cage_transaction (business_date, property_code, txn_at, txn_type, customer_id, admission_id, currency_code, foreign_amount, fx_rate, usd_amount, cash_out, kyc_checked_yn, cashier_user_id)
SELECT t.biz_date, t.property_code, common.fn_business_now(), '01', t.customer_id, t.admission_id, 'USD', t.usd, r.buy_rate, t.usd, round(t.usd * r.buy_rate, -3), CASE WHEN t.usd >= common.fn_param('KYC_FX_USD') THEN 'Y' ELSE 'N' END, t.cashier
FROM tx t JOIN cage.fx_rate r ON r.rate_date = t.biz_date AND r.currency_code = 'USD';
SELECT currency_code AS 통화, foreign_amount AS 외화, fx_rate AS 환율, cash_out AS 지급원화, kyc_checked_yn AS 고객확인 FROM tx JOIN cage.cage_transaction c ON c.business_date = tx.biz_date AND c.customer_id = tx.customer_id AND c.txn_type = '01' ORDER BY c.txn_id LIMIT 1;

-- 2) 칩스를 현금으로: 500만원. 300만원 이상이라 고객확인 대상이다
INSERT INTO cage.cage_transaction (business_date, property_code, txn_at, txn_type, customer_id, admission_id, cash_out, chip_in, kyc_checked_yn, cashier_user_id)
SELECT biz_date, property_code, common.fn_business_now(), '03', customer_id, admission_id, 5000000, 5000000, 'Y', cashier FROM tx;

-- 3) 크레딧 발행: 남은 한도를 넘으면 한 행도 들어가지 않는다. 칩스로 준다
WITH room AS (
    SELECT t.*, l.limit_amount - COALESCE((SELECT sum(amount - settled_amount) FROM cage.marker m WHERE m.customer_id = l.customer_id AND m.marker_status <> '02'), 0) AS available
    FROM tx t JOIN cage.credit_line l ON l.customer_id = t.credit_customer_id AND l.line_status = '01' FOR UPDATE OF l
), issued AS (
    INSERT INTO cage.marker (marker_no, customer_id, property_code, issued_date, amount, due_date, marker_status, issued_by, approved_by)
    SELECT 'DEMO-MK-1', credit_customer_id, property_code, biz_date, 30000000, biz_date + common.fn_param('MARKER_DUE_DAYS')::int, '01', cashier, manager FROM room WHERE available >= 30000000 RETURNING *
)
INSERT INTO cage.cage_transaction (business_date, property_code, txn_at, txn_type, customer_id, chip_out, reference_id, kyc_checked_yn, cashier_user_id)
SELECT issued_date, property_code, common.fn_business_now(), '05', customer_id, amount, marker_id, 'Y', issued_by FROM issued;

-- 4) 크레딧 일부 상환: 1천만원
WITH paid AS (
    UPDATE cage.marker SET settled_amount = settled_amount + 10000000, settled_date = CASE WHEN settled_amount + 10000000 = amount THEN issued_date END, marker_status = CASE WHEN settled_amount + 10000000 = amount THEN '02' ELSE '01' END
    WHERE marker_no = 'DEMO-MK-1' RETURNING *
)
INSERT INTO cage.cage_transaction (business_date, property_code, txn_at, txn_type, customer_id, cash_in, reference_id, kyc_checked_yn, cashier_user_id)
SELECT p.issued_date, p.property_code, common.fn_business_now(), '06', p.customer_id, 10000000, p.marker_id, 'Y', p.issued_by FROM paid p;
SELECT marker_no AS 번호, amount AS 발행, settled_amount AS 상환, amount - settled_amount AS 잔액, due_date AS 기한, common.fn_code_name('MARKER_STATUS', marker_status) AS 상태 FROM cage.marker WHERE marker_no = 'DEMO-MK-1';

-- 5) 티켓 지급: 미사용인 티켓만 바뀐다. 두 사람이 동시에 눌러도 한 번만 지급된다
WITH paid AS (
    UPDATE tito.ticket k SET ticket_status = '02', redeem_type = '01', redeemed_at = common.fn_business_now(), redeemed_date = t.biz_date FROM tx t
    WHERE k.ticket_id = t.ticket_id AND k.ticket_status = '01' AND k.valid_until >= t.biz_date AND k.property_code = t.property_code RETURNING k.*, t.cashier, t.biz_date
), ev AS (
    INSERT INTO tito.ticket_event (event_at, ticket_id, validation_no, event_type, device_type, user_id) SELECT redeemed_at, ticket_id, validation_no, '02', '02', cashier FROM paid
)
INSERT INTO cage.cage_transaction (business_date, property_code, txn_at, txn_type, customer_id, cash_out, reference_id, kyc_checked_yn, cashier_user_id)
SELECT biz_date, property_code, redeemed_at, '04', customer_id, amount, ticket_id, 'N', cashier FROM paid;
SELECT k.validation_no AS 검증번호, k.amount AS 금액, common.fn_code_name('TICKET_STATUS', k.ticket_status) AS 상태, e.event_at AS 지급시각 FROM tx JOIN tito.ticket k USING (ticket_id) JOIN tito.ticket_event e ON e.ticket_id = k.ticket_id AND e.event_type = '02';

-- 6) 케이지 시재에 반영: 예상 시재가 거래만큼 움직인다
SELECT opening_cash AS 개시, cash_in AS 입금, cash_out AS 출금, expected_cash AS 예상현금, expected_chip AS 예상칩스 FROM tx JOIN cage.cage_day c ON c.property_code = tx.property_code AND c.business_date = tx.biz_date;
SELECT cage.fn_refresh_cage_day(biz_date, biz_date, property_code) AS 갱신 FROM tx;
SELECT opening_cash AS 개시, cash_in AS 입금, cash_out AS 출금, expected_cash AS 예상현금, expected_chip AS 예상칩스 FROM tx JOIN cage.cage_day c ON c.property_code = tx.property_code AND c.business_date = tx.biz_date;
ROLLBACK;   -- 저장하려면 COMMIT;

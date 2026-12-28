-- ============================================================================
--  casino 업무 샘플 쿼리 : 06. 티켓(TITO)
-- ============================================================================

-- [06-01] 검증번호로 티켓 찾기
-- 용도: 지급 창구에서 상태 확인
WITH input AS (SELECT validation_no FROM tito.ticket WHERE ticket_status = '01' ORDER BY ticket_id DESC LIMIT 1)
SELECT t.validation_no AS 검증번호, t.property_code AS 사업장, m.machine_no AS 발권머신, t.issued_at AS 발권일시, t.amount AS 금액, common.fn_code_name('TICKET_STATUS', t.ticket_status) AS 상태, t.valid_until AS 유효일 FROM input JOIN tito.ticket t USING (validation_no) JOIN casino.gaming_machine m USING (machine_id);

-- [06-02] 티켓 한 장의 이력
-- 용도: 분쟁이 생겼을 때 누가 언제 처리했는지
WITH input AS (SELECT ticket_id FROM tito.ticket WHERE redeem_type = '01' ORDER BY ticket_id DESC LIMIT 1)
SELECT e.event_at AS 일시, common.fn_code_name('TICKET_EVENT_TYPE', e.event_type) AS 이력, e.device_type || '-' || COALESCE(e.device_id::text, '') AS 기기, e.user_id AS 처리자 FROM input JOIN tito.ticket_event e USING (ticket_id) ORDER BY 1;

-- [06-03] 하루 티켓 대사
-- 용도: 발권액 = 그날 회수 + 남은 금액
SELECT property_code AS 사업장, count(*) AS 발권, sum(amount) AS 발권금액, sum(amount) FILTER (WHERE redeemed_date = business_date) AS 당일회수, sum(amount) FILTER (WHERE redeemed_date IS NULL) AS 미회수 FROM tito.ticket WHERE business_date = common.fn_business_date() - 1 GROUP BY 1 ORDER BY 1;

-- [06-04] 회수 경로
-- 용도: 무인교환기로 얼마나 옮겨 갔는지
SELECT to_char(date_trunc('month', redeemed_date), 'YYYY-MM') AS 월, round(100.0 * count(*) FILTER (WHERE redeem_type = '01') / count(*), 1) AS "케이지(%)", round(100.0 * count(*) FILTER (WHERE redeem_type = '02') / count(*), 1) AS "무인교환기(%)", round(100.0 * count(*) FILTER (WHERE redeem_type = '03') / count(*), 1) AS "머신(%)"
FROM tito.ticket WHERE redeemed_date IS NOT NULL GROUP BY 1 ORDER BY 1 DESC LIMIT 12;

-- [06-05] 고객이 찾아가지 않은 티켓
-- 용도: 티켓부채. 유효기간 안의 미사용 티켓
SELECT property_code AS 사업장, count(*) AS 매수, sum(amount) AS 금액, min(valid_until) AS 가장빠른만료 FROM tito.ticket WHERE ticket_status = '01' GROUP BY 1 ORDER BY 1;

-- [06-06] 2주 안에 만료되는 티켓
-- 용도: 연락할 수 있는 고객에게 알리기
SELECT t.validation_no AS 검증번호, t.amount AS 금액, t.valid_until AS 유효일, c.customer_no AS 고객번호 FROM tito.ticket t LEFT JOIN customer.customer c USING (customer_id) WHERE t.ticket_status = '01' AND t.valid_until <= common.fn_business_date() + 14 ORDER BY t.valid_until, t.amount DESC LIMIT 20;

-- [06-07] 검사숫자가 맞지 않는 티켓
-- 용도: 위조 점검. 결과가 비어 있어야 정상이다
SELECT validation_no AS 검증번호 FROM tito.ticket WHERE right(validation_no, 1) <> tito.fn_check_digit(left(validation_no, 17)) AND business_date > common.fn_business_date() - 30;

-- [06-08] 지급을 거절한 티켓
-- 용도: 이미 쓴 티켓을 다시 내민 시도
SELECT event_at AS 일시, validation_no AS 검증번호, user_id AS 처리자, message AS 내용 FROM tito.ticket_event WHERE event_type = '06' ORDER BY event_at DESC LIMIT 20;

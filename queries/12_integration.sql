-- ============================================================================
--  casino 업무 샘플 쿼리 : 12. 외부 연동
-- ============================================================================

-- [12-01] 연동 현황판
-- 용도: 마지막 성공, 밀린 전문, 멈춘 전문
SELECT interface_code AS 연동, interface_name AS 이름, partner_name AS 상대, common.fn_code_name('DIRECTION', direction) AS 방향, last_success_at AS 마지막성공, waiting AS 대기, stopped AS 중단, done_30d AS "30일처리", first_try_rate AS "한번에성공(%)" FROM integration.v_interface_status ORDER BY stopped DESC, waiting DESC, 1;

-- [12-02] 사람이 봐야 하는 전문
-- 용도: 정해진 횟수를 다 써서 멈춘 전문과 다시 보내기를 기다리는 전문
SELECT m.message_id AS 전문번호, m.interface_code AS 연동, m.property_code AS 사업장, m.message_key AS 열쇠, common.fn_code_name('MESSAGE_STATUS', m.message_status) AS 상태, m.attempt_count AS 시도, m.next_attempt_at AS 다음시도, m.response_message AS 마지막응답 FROM integration.message m WHERE m.message_status IN ('03','04') ORDER BY m.created_at DESC;

-- [12-03] 전문 한 건의 시도 이력
-- 용도: 언제 왜 실패했고 언제 성공했는지
WITH input AS (SELECT message_id FROM integration.message WHERE attempt_count > 1 ORDER BY created_at DESC, message_id DESC LIMIT 1)
SELECT a.attempt_no AS 시도, a.attempted_at AS 일시, a.elapsed_ms AS "응답(ms)", a.result_code AS 결과, a.result_message AS 내용 FROM input JOIN integration.message_attempt a USING (message_id) ORDER BY 1;

-- [12-04] 연동별 응답시간
-- 용도: 느려지는 상대 찾기
SELECT m.interface_code AS 연동, count(*) AS 시도, percentile_cont(0.5) WITHIN GROUP (ORDER BY a.elapsed_ms)::int AS 중앙값ms, percentile_cont(0.95) WITHIN GROUP (ORDER BY a.elapsed_ms)::int AS 상위5퍼센트ms, max(i.timeout_ms) AS 제한ms, count(*) FILTER (WHERE a.result_code <> '0000') AS 실패
FROM integration.message_attempt a JOIN integration.message m USING (message_id) JOIN integration.interface i USING (interface_code) WHERE a.attempted_at > common.fn_business_date() - 30 AND m.created_at > common.fn_business_date() - 32 GROUP BY 1 ORDER BY 4 DESC;

-- [12-05] 기관별 연동 목록
-- 용도: 무엇을 왜 주고받는지
SELECT p.partner_name AS 상대, common.fn_code_name('PARTNER_TYPE', p.partner_type) AS 구분, i.interface_code AS 연동, i.interface_name AS 이름, common.fn_code_name('TRIGGER_TYPE', i.trigger_type) AS 주기, i.max_attempts AS 최대시도, i.legal_basis AS 근거 FROM integration.interface i JOIN integration.partner p USING (partner_code) ORDER BY 1, 3;

-- [12-06] 접수번호가 없는 FIU 보고
-- 용도: 보냈다고 적혀 있는데 접수를 확인하지 못한 보고. 결과가 비어 있어야 정상이다
SELECT report_no AS 보고번호, submitted_at AS 전송, report_status AS 상태 FROM compliance.ctr_report WHERE report_status = '03' AND receipt_no IS NULL;

-- [12-07] 머신 문이 열린 뒤 3분 안에 닫히지 않은 건
-- 용도: 정비 작업번호가 없으면 서베일런스가 확인한다
SELECT o.event_at AS 열림, o.property_code AS 사업장, m.machine_no AS 머신, c.event_at - o.event_at AS 열린시간, COALESCE(o.work_order_no, '작업번호 없음') AS 정비
FROM integration.machine_event o JOIN casino.gaming_machine m USING (machine_id) JOIN LATERAL (SELECT min(event_at) AS event_at FROM integration.machine_event x WHERE x.machine_id = o.machine_id AND x.event_code = '12' AND x.event_at > o.event_at AND x.event_at < o.event_at + interval '1 day') c ON true
WHERE o.event_code = '11' AND o.event_at > common.fn_business_date() - 14 AND c.event_at - o.event_at > interval '3 minutes' ORDER BY (o.work_order_no IS NULL) DESC, 1 DESC LIMIT 20;

-- [12-08] 머신 이벤트 집계
-- 용도: 고장이 잦은 머신. 지폐 걸림, 프린터 오류, 용지 없음
SELECT e.property_code AS 사업장, m.machine_no AS 머신, m.manufacturer AS 제조사, count(*) FILTER (WHERE event_code = '28') AS 지폐걸림, count(*) FILTER (WHERE event_code IN ('60','61')) AS 프린터, count(*) FILTER (WHERE event_code = '18') AS 전원꺼짐 FROM integration.machine_event e JOIN casino.gaming_machine m USING (machine_id)
WHERE e.event_at > common.fn_business_date() - 30 GROUP BY 1, 2, 3 ORDER BY count(*) FILTER (WHERE event_code IN ('28','60','61','18')) DESC LIMIT 10;

-- [12-09] 카드 매입 대사
-- 용도: 승인금액, 수수료, 입금액
SELECT property_code AS 사업장, business_date AS 영업일, approval_count AS 승인건수, approval_amount AS 승인금액, fee_amount AS 수수료, deposit_due_date AS 입금예정, deposit_amount AS 입금액, common.fn_code_name('SETTLEMENT_STATUS', settlement_status) AS 상태 FROM integration.card_settlement WHERE business_date > common.fn_business_date() - 7 ORDER BY 2 DESC, 1;

-- [12-10] 온라인여행사 예약 대사
-- 용도: 받은 예약 전문과 PMS 예약이 짝이 맞는지. 결과가 비어 있어야 정상이다
SELECT m.message_key AS 전문열쇠, m.created_at AS 받은시각 FROM integration.message m WHERE m.interface_code = 'OTA-BOOKING' AND m.message_status = '02' AND m.created_at > common.fn_business_date() - 60 AND NOT EXISTS (SELECT 1 FROM hotel.reservation r WHERE r.reservation_id = m.source_id);

-- ============================================================================
--  casino 업무 샘플 트랜잭션 : 22. 호텔 (예약 → 입실 → 식음 객실후불 → 객실료 → 퇴실 정산 → 정비)
--
--  * 파일 전체를 한 번에 실행한다(psql -f, DBeaver "스크립트 실행", pgAdmin 실행 버튼).
--  * 마지막이 ROLLBACK 이라 데이터는 바뀌지 않는다. 실제로 저장하려면 COMMIT 으로 바꾼다.
--  * 처리 중인 키는 임시 테이블 tx 한 행에 모아 두고 다음 단계에서 이어 쓴다(트랜잭션이 끝나면 사라진다).
-- ============================================================================
BEGIN;
SET LOCAL casino.user_id = 'DEMO';

-- 0) 입력값: 부산 호텔에서 바로 들어갈 수 있는 객실과, 호텔만 이용하는 회원
CREATE TEMP TABLE tx ON COMMIT DROP AS
SELECT common.fn_business_date() AS biz_date, r.property_code, r.room_id, r.room_no, r.room_type_id, t.type_name, c.customer_id, tr.room_discount_rate AS discount, 1 AS nights,
       nextval(pg_get_serial_sequence('hotel.reservation', 'reservation_id')) AS reservation_id, nextval(pg_get_serial_sequence('hotel.stay', 'stay_id')) AS stay_id, nextval(pg_get_serial_sequence('hotel.folio', 'folio_id')) AS folio_id,
       (SELECT user_id FROM common.app_user WHERE role_code = 'FRONT' AND property_code = 'PUS' ORDER BY user_id LIMIT 1) AS front
FROM (SELECT * FROM hotel.room WHERE property_code = 'PUS' AND room_status = '01' ORDER BY room_no LIMIT 1) r JOIN hotel.room_type t USING (room_type_id)
CROSS JOIN (SELECT customer_id, tier_code FROM customer.membership JOIN customer.customer USING (customer_id) WHERE casino_yn = 'N' AND customer_status = '01' ORDER BY customer_id LIMIT 1) c JOIN customer.tier tr USING (tier_code);

-- 1) 예약: 회원 할인을 적용한 1박 요금
INSERT INTO hotel.reservation (reservation_id, reservation_no, property_code, room_type_id, customer_id, arrival_date, departure_date, guest_count, channel_code, room_amount, discount_rate, booked_at, reservation_status)
OVERRIDING SYSTEM VALUE
SELECT reservation_id, 'DEMO-' || reservation_id, property_code, room_type_id, customer_id, biz_date, biz_date + nights, 2, '06', (SELECT sum(hotel.fn_night_rate(room_type_id, d::date, discount)) FROM generate_series(biz_date, biz_date + nights - 1, interval '1 day') d), discount, common.fn_business_now(), '01' FROM tx;

-- 2) 입실: 객실을 투숙 상태로 바꾸고 고객계정을 연다
INSERT INTO hotel.stay (stay_id, reservation_id, property_code, room_id, customer_id, check_in_date, planned_departure_date, check_in_at, stay_status, checked_in_by) OVERRIDING SYSTEM VALUE
SELECT stay_id, reservation_id, property_code, room_id, customer_id, biz_date, biz_date + nights, common.fn_business_now(), '01', front FROM tx;
INSERT INTO hotel.folio (folio_id, folio_no, reservation_id, stay_id, property_code, customer_id, opened_date, folio_status) OVERRIDING SYSTEM VALUE SELECT folio_id, 'DEMO-F-' || folio_id, reservation_id, stay_id, property_code, customer_id, biz_date, '01' FROM tx;
UPDATE hotel.room r SET room_status = '03', status_changed_at = now() FROM tx WHERE r.room_id = tx.room_id AND r.room_status = '01';
UPDATE hotel.reservation r SET reservation_status = '02' FROM tx WHERE r.reservation_id = tx.reservation_id;

-- 3) 저녁 식사를 객실로 달기: 업장 전표와 고객계정에 같은 금액이 올라간다
WITH sale AS (
    INSERT INTO resort.facility_sale (business_date, property_code, facility_id, sold_at, customer_id, guest_count, payment_method, net_amount, vat_amount, folio_id)
    SELECT t.biz_date, t.property_code, f.facility_id, common.fn_business_now(), t.customer_id, 2, '03', 120000, 12000, t.folio_id FROM tx t JOIN LATERAL (SELECT facility_id FROM resort.facility WHERE property_code = t.property_code AND facility_type = '01' ORDER BY 1 LIMIT 1) f ON true RETURNING *
)
INSERT INTO hotel.folio_line (business_date, folio_id, property_code, line_type, description, net_amount, vat_amount, posted_at, posted_by, source_id)
SELECT s.business_date, s.folio_id, s.property_code, '02', f.facility_name, s.net_amount, s.vat_amount, s.sold_at, 'SYSTEM', s.sale_id FROM sale s JOIN resort.facility f USING (facility_id);

-- 4) 객실료 전기: 야간감사가 하는 일과 같다. 이미 올린 날은 건너뛴다
SELECT hotel.fn_post_room_charges(biz_date, biz_date, property_code) AS 올린객실료 FROM tx;

-- 5) 퇴실: 남은 금액을 카드로 결제해 잔액을 0 으로 만들고, 객실 정비를 맡긴다
INSERT INTO hotel.folio_line (business_date, folio_id, property_code, line_type, description, net_amount, posted_at, posted_by)
SELECT t.biz_date, t.folio_id, t.property_code, '11', '카드 결제', -b.balance, common.fn_business_now(), t.front FROM tx t JOIN hotel.v_folio_balance b USING (folio_id);
SELECT l.line_type || ' ' || common.fn_code_name('FOLIO_LINE_TYPE', l.line_type) AS 구분, l.description AS 내용, l.net_amount AS 공급가액, l.vat_amount AS 부가세, l.amount AS 금액, sum(l.amount) OVER (ORDER BY l.line_id) AS 잔액 FROM tx JOIN hotel.folio_line l USING (folio_id) ORDER BY l.line_id;
UPDATE hotel.stay s SET stay_status = '02', check_out_date = t.biz_date + 1, check_out_at = common.fn_business_now() + interval '1 day', checked_out_by = t.front FROM tx t WHERE s.stay_id = t.stay_id;
UPDATE hotel.folio f SET folio_status = '02', closed_date = t.biz_date + 1 FROM tx t WHERE f.folio_id = t.folio_id;
UPDATE hotel.reservation r SET reservation_status = '03' FROM tx t WHERE r.reservation_id = t.reservation_id;
UPDATE hotel.room r SET room_status = '02', status_changed_at = now() FROM tx t WHERE r.room_id = t.room_id;
INSERT INTO hotel.housekeeping_task (room_id, business_date, task_type, task_status) SELECT room_id, biz_date + 1, '01', '01' FROM tx;
SELECT room_no AS 객실, room_status_name AS 상태 FROM tx JOIN hotel.v_room_board USING (room_id, room_no);
ROLLBACK;   -- 저장하려면 COMMIT;

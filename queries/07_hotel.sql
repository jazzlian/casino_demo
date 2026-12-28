-- ============================================================================
--  casino 업무 샘플 쿼리 : 07. 호텔(PMS)
-- ============================================================================

-- [07-01] 객실 현황판
-- 용도: 층별 객실 상태
SELECT property_code AS 호텔, floor_no AS 층, string_agg(room_no || CASE room_status WHEN '01' THEN '' WHEN '02' THEN '(정비)' WHEN '03' THEN '●' ELSE '(중지)' END, ' ' ORDER BY room_no) AS 객실 FROM hotel.v_room_board GROUP BY 1, 2 ORDER BY 1, 2 DESC;

-- [07-02] 오늘 도착 예정
-- 용도: 프런트 준비
SELECT r.reservation_no AS 예약번호, c.customer_name AS 성명, t.type_name AS 객실, r.departure_date - r.arrival_date AS 박, common.fn_code_name('RESERVATION_CHANNEL', r.channel_code) AS 채널, COALESCE(tr.tier_name, '') AS 등급, r.request_note AS 요청
FROM hotel.reservation r JOIN customer.customer c USING (customer_id) JOIN hotel.room_type t USING (room_type_id) LEFT JOIN customer.membership m USING (customer_id) LEFT JOIN customer.tier tr USING (tier_code) WHERE r.arrival_date = common.fn_business_date() AND r.reservation_status = '01' ORDER BY m.tier_code DESC NULLS LAST, 1 LIMIT 30;

-- [07-03] 오늘 출발 예정인데 아직 나가지 않은 투숙객
-- 용도: 야간감사 전에 퇴실이나 연장을 처리
SELECT rm.room_no AS 객실, c.customer_name AS 성명, s.check_in_date AS 입실일, b.balance AS 남은금액 FROM hotel.stay s JOIN hotel.room rm USING (room_id) JOIN customer.customer c USING (customer_id) JOIN hotel.v_folio_balance b USING (stay_id) WHERE s.stay_status = '01' AND s.planned_departure_date <= common.fn_business_date() ORDER BY 1;

-- [07-04] 고객계정 명세
-- 용도: 퇴실할 때 보여 주는 내역
WITH input AS (SELECT folio_id FROM hotel.folio WHERE folio_status = '02' AND stay_id IS NOT NULL ORDER BY folio_id DESC LIMIT 1)
SELECT l.business_date AS 영업일, common.fn_code_name('FOLIO_LINE_TYPE', l.line_type) AS 구분, l.description AS 내용, l.net_amount AS 공급가액, l.vat_amount AS 부가세, l.amount AS 금액, sum(l.amount) OVER (ORDER BY l.posted_at, l.line_id) AS 잔액 FROM input JOIN hotel.folio_line l USING (folio_id) ORDER BY l.posted_at, l.line_id;

-- [07-05] 야간감사 결과
-- 용도: 어제 단계별 결과
SELECT a.property_code AS 호텔, s.step_no AS 단계, s.step_name AS 이름, common.fn_code_name('AUDIT_STEP_RESULT', s.step_result) AS 결과, s.item_count AS 건수, s.amount AS 금액, s.message AS 내용 FROM hotel.night_audit a JOIN hotel.night_audit_step s USING (audit_id) WHERE a.business_date = common.fn_business_date() - 1 ORDER BY 1, 2;

-- [07-06] 투숙객 미결잔액 이월표
-- 용도: 전일 + 청구 - 결제 = 당일이 날마다 이어지는지
SELECT business_date AS 영업일, opening_ledger AS 전일잔액, charge_amount AS 청구, payment_amount AS 결제, closing_ledger AS 당일잔액, u.user_name AS 감사자 FROM hotel.night_audit a LEFT JOIN common.app_user u ON u.user_id = a.auditor_user_id WHERE a.property_code = 'ICN' AND business_date > common.fn_business_date() - 14 ORDER BY 1;

-- [07-07] 일일 영업보고
-- 용도: 점유율, ADR, RevPAR
SELECT business_date AS 영업일, property_code AS 호텔, rooms_sold AS 판매객실, rooms_comp AS 콤프, occupancy_rate AS "점유율(%)", adr AS ADR, revpar AS RevPAR, room_revenue AS 객실매출, facility_revenue AS 부대매출 FROM hotel.hotel_day WHERE business_date > common.fn_business_date() - 7 ORDER BY 1 DESC, 2;

-- [07-08] 앞으로 2주 예약 현황
-- 용도: 덜 찬 날의 요금 조정
SELECT d::date AS 날짜, p.property_code AS 호텔, count(r.reservation_id) AS 예약객실, (SELECT count(*) FROM hotel.room x WHERE x.property_code = p.property_code AND x.room_status <> '04') AS 판매가능, round(100.0 * count(r.reservation_id) / (SELECT count(*) FROM hotel.room x WHERE x.property_code = p.property_code AND x.room_status <> '04'), 1) AS "예약률(%)"
FROM generate_series(common.fn_business_date(), common.fn_business_date() + 13, interval '1 day') d CROSS JOIN (VALUES ('ICN'), ('PUS')) p(property_code) LEFT JOIN hotel.reservation r ON r.property_code = p.property_code AND r.reservation_status IN ('01','02') AND r.arrival_date <= d AND r.departure_date > d GROUP BY 1, 2 ORDER BY 1, 2;

-- [07-09] 객실유형별 실적
-- 용도: 지난 30일 판매 실수와 평균 단가
SELECT t.property_code AS 호텔, t.type_name AS 객실, count(*) AS 판매실수, round(avg(l.net_amount)) AS 평균단가, t.base_rate AS 기준요금 FROM hotel.folio_line l JOIN hotel.folio f USING (folio_id) JOIN hotel.reservation r ON r.reservation_id = f.reservation_id JOIN hotel.room_type t USING (room_type_id)
WHERE l.business_date > common.fn_business_date() - 30 AND l.line_type = '01' GROUP BY t.room_type_id ORDER BY t.room_type_id;

-- [07-10] 예약 채널별 단가와 취소율
-- 용도: 채널 전략
SELECT common.fn_code_name('RESERVATION_CHANNEL', channel_code) AS 채널, count(*) AS 예약, round(avg(room_amount / (departure_date - arrival_date))) AS 평균1박, round(100.0 * count(*) FILTER (WHERE reservation_status = '04') / count(*), 1) AS "취소율(%)", round(100.0 * count(*) FILTER (WHERE reservation_status = '05') / count(*), 1) AS "노쇼율(%)"
FROM hotel.reservation WHERE arrival_date BETWEEN common.fn_business_date() - 180 AND common.fn_business_date() - 1 GROUP BY channel_code ORDER BY 2 DESC;

-- [07-11] 예약부터 도착까지 걸린 날
-- 용도: 채널별 리드타임
SELECT common.fn_code_name('RESERVATION_CHANNEL', channel_code) AS 채널, percentile_cont(0.5) WITHIN GROUP (ORDER BY arrival_date - booked_at::date) AS 중앙값, round(avg(arrival_date - booked_at::date), 1) AS 평균 FROM hotel.reservation WHERE arrival_date > common.fn_business_date() - 180 AND reservation_status <> '04' GROUP BY channel_code ORDER BY 3 DESC;

-- [07-12] 정비를 기다리는 객실
-- 용도: 오늘 도착 예정보다 빈 방이 모자라는지
SELECT r.property_code AS 호텔, t.type_name AS 객실, count(*) FILTER (WHERE r.room_status = '01') AS 바로입실, count(*) FILTER (WHERE r.room_status = '02') AS 정비대기, (SELECT count(*) FROM hotel.reservation v WHERE v.room_type_id = t.room_type_id AND v.arrival_date = common.fn_business_date() AND v.reservation_status = '01') AS 도착예정
FROM hotel.room r JOIN hotel.room_type t USING (room_type_id) GROUP BY 1, t.room_type_id ORDER BY 1, t.room_type_id;

-- [07-13] 콤프 투숙의 카지노 기여
-- 용도: 무료 객실을 준 만큼 벌었는지
SELECT r.property_code AS 호텔, count(*) AS 콤프투숙, sum(k.amount) AS 객실콤프, sum(COALESCE(g.win, 0)) AS 투숙중카지노매출, round(sum(COALESCE(g.win, 0)) / nullif(sum(k.amount), 0), 1) AS 배수 FROM hotel.reservation r JOIN customer.comp k USING (comp_id)
LEFT JOIN LATERAL (SELECT sum(casino_win) AS win FROM casino.play_session s WHERE s.customer_id = r.customer_id AND s.business_date BETWEEN r.arrival_date AND r.departure_date) g ON true WHERE r.arrival_date > common.fn_business_date() - 90 AND r.reservation_status IN ('02','03') GROUP BY 1;

-- [07-14] 장기 투숙과 미결 금액
-- 용도: 중간 정산을 부탁할 투숙객
SELECT rm.property_code AS 호텔, rm.room_no AS 객실, common.fn_business_date() - s.check_in_date AS 묵은일수, b.balance AS 미결금액 FROM hotel.stay s JOIN hotel.room rm USING (room_id) JOIN hotel.v_folio_balance b USING (stay_id) WHERE s.stay_status = '01' ORDER BY b.balance DESC LIMIT 10;

-- ============================================================================
--  casino 분석 샘플 쿼리 : 31. 호텔 분석
-- ============================================================================

-- [31-01] 요일·시즌별 점유율과 ADR
-- 용도: 요금표를 정하는 기준
SELECT d.season_name AS 시즌, CASE WHEN extract(isodow FROM h.business_date) IN (5, 6) THEN '금·토' ELSE '일~목' END AS 요일, h.property_code AS 호텔, count(*) AS 일수, round(avg(h.occupancy_rate), 1) AS "점유율(%)", round(sum(h.room_revenue) / nullif(sum(h.rooms_sold), 0)) AS ADR, round(sum(h.room_revenue) / sum(h.rooms_total - h.rooms_out)) AS RevPAR
FROM hotel.hotel_day h JOIN dw.dim_date d ON d.date_key = h.business_date WHERE h.business_date > common.fn_business_date() - 365 GROUP BY 1, 2, 3 ORDER BY 3, 1, 2;

-- [31-02] 점유율을 1%p 올리는 것과 요금을 1% 올리는 것
-- 용도: 1년 객실매출이 얼마나 달라지는지
SELECT property_code AS 호텔, sum(room_revenue) AS 객실매출, round(sum((rooms_total - rooms_out) * 0.01) * sum(room_revenue) / sum(rooms_sold)) AS "점유율+1%p", round(sum(room_revenue) * 0.01) AS "요금+1%" FROM hotel.hotel_day WHERE business_date > common.fn_business_date() - 365 GROUP BY 1 ORDER BY 1;

-- [31-03] 예약 속도
-- 용도: 다음 30일 도착 예약이 작년 같은 시점보다 빠른지
SELECT r.property_code AS 호텔, count(*) FILTER (WHERE r.arrival_date BETWEEN b.d AND b.d + 29 AND r.booked_at < b.d) AS "올해 예약", count(*) FILTER (WHERE r.arrival_date BETWEEN b.d - 365 AND b.d - 336 AND r.booked_at < b.d - 365) AS "작년 같은 시점", count(*) FILTER (WHERE r.arrival_date BETWEEN b.d - 365 AND b.d - 336 AND r.reservation_status IN ('02','03')) AS "작년 최종"
FROM hotel.reservation r CROSS JOIN (SELECT common.fn_business_date() AS d) b WHERE r.reservation_status <> '04' GROUP BY 1 ORDER BY 1;

-- [31-04] 채널별 순매출
-- 용도: 온라인여행사 수수료 15%, 여행사 할인 12% 를 빼고 남는 1박 매출
SELECT common.fn_code_name('RESERVATION_CHANNEL', channel_code) AS 채널, count(*) AS 예약, round(avg(room_amount / (departure_date - arrival_date))) AS "1박요금", round(avg(room_amount / (departure_date - arrival_date) * CASE channel_code WHEN '03' THEN 0.85 ELSE 1 END)) AS 수수료뺀요금 FROM hotel.reservation WHERE arrival_date > common.fn_business_date() - 365 AND reservation_status IN ('02','03') AND comp_id IS NULL GROUP BY channel_code ORDER BY 4 DESC;

-- [31-05] 투숙객이 부대업장에서 쓰는 돈
-- 용도: 1박에 객실료 말고 얼마를 더 쓰는지
SELECT s.property_code AS 호텔, common.fn_code_name('RESERVATION_CHANNEL', r.channel_code) AS 채널, count(DISTINCT s.stay_id) AS 투숙, round(sum(l.net_amount) FILTER (WHERE l.line_type IN ('02','03')) / count(*) FILTER (WHERE l.line_type = '01')) AS "1박당 부대이용" FROM hotel.stay s JOIN hotel.reservation r USING (reservation_id) JOIN hotel.folio f ON f.stay_id = s.stay_id JOIN hotel.folio_line l ON l.folio_id = f.folio_id
WHERE s.check_in_date > common.fn_business_date() - 180 AND l.business_date > common.fn_business_date() - 180 AND l.line_type IN ('01','02','03') GROUP BY 1, r.channel_code ORDER BY 1, 4 DESC;

-- [31-06] 초과예약을 받아도 되는지
-- 용도: 도착일 전날 예약 가운데 실제로 오지 않은 비율(취소와 노쇼)
SELECT property_code AS 호텔, common.fn_code_name('RESERVATION_CHANNEL', channel_code) AS 채널, count(*) AS 예약, round(100.0 * count(*) FILTER (WHERE reservation_status = '05' OR (reservation_status = '04' AND cancelled_at >= arrival_date - 1)) / count(*), 2) AS "안온비율(%)" FROM hotel.reservation WHERE arrival_date BETWEEN common.fn_business_date() - 180 AND common.fn_business_date() - 1 AND NOT (reservation_status = '04' AND cancelled_at < arrival_date - 1) GROUP BY 1, channel_code ORDER BY 1, 4 DESC;

-- [31-07] 콤프 객실의 기회비용
-- 용도: 가득 찬 날 콤프로 내준 객실이 팔렸다면
SELECT h.property_code AS 호텔, count(*) AS "점유율 95% 이상인 날", sum(h.rooms_comp) AS 콤프객실, round(sum(h.rooms_comp * h.adr)) AS 놓친매출 FROM hotel.hotel_day h WHERE h.business_date > common.fn_business_date() - 365 AND h.occupancy_rate >= 95 GROUP BY 1 ORDER BY 1;

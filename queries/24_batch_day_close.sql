-- ============================================================================
--  casino 업무 샘플 트랜잭션 : 24. 영업일 마감 배치
--
--  카지노 마감 → 야간감사 → 카드 매입 → CTR·의심거래 → 기금 → 서베일런스 → 전표 → DW → 배치 로그. 순서대로 실행한다.
--  화면의 '영업일 마감'(casino serve)은 이 단계를 하나씩 저장하고, 마지막에 다음 영업일까지 연다.
--  마지막이 ROLLBACK 이라 데이터는 바뀌지 않는다. 저장하려면 COMMIT 으로 바꾼다.
-- ============================================================================
BEGIN;
SET LOCAL casino.user_id = 'DEMO';
CREATE TEMP TABLE tx ON COMMIT DROP AS SELECT common.fn_business_date() AS d, clock_timestamp() AS started;

-- 1) 카지노: 남은 영업 시간, 마감 입력, 확정
CALL sim.casino_play(common.fn_business_date(), common.fn_business_date(), 9, 24);
CALL sim.count_casino(common.fn_business_date(), common.fn_business_date());
SELECT casino.fn_confirm_day(d, d, NULL, 'SYSTEM') AS 확정한사업장 FROM tx;
SELECT property_code AS 사업장, visitor_count AS 입장객, table_drop + booth_drop AS 드롭, total_win AS 총매출액 FROM tx JOIN casino.casino_day c ON c.business_date = tx.d ORDER BY 1;

-- 2) 호텔 야간감사: 남은 퇴실과 입실, 노쇼, 객실료 전기, 잔액 이월
CALL sim.hotel_depart(common.fn_business_date(), 1);
CALL sim.settle_folios(common.fn_business_date(), common.fn_business_date());
CALL sim.clean_rooms(common.fn_business_date(), 1);
CALL sim.hotel_arrive(common.fn_business_date(), 1);
CALL sim.facility_sales(common.fn_business_date(), common.fn_business_date());
SELECT hotel.fn_process_no_shows(d) AS 노쇼, hotel.fn_post_room_charges(d, d) AS 객실료 FROM tx;
SELECT hotel.fn_complete_audit(d, d, NULL, 'NIGHT_AUDIT') AS 감사완료 FROM tx;
SELECT a.property_code AS 호텔, s.step_no AS 단계, s.step_name AS 이름, common.fn_code_name('AUDIT_STEP_RESULT', s.step_result) AS 결과, s.message AS 내용 FROM tx JOIN hotel.night_audit a ON a.business_date = tx.d JOIN hotel.night_audit_step s USING (audit_id) ORDER BY 1, 2;

-- 3) 카드 매입 요청과 입금일이 된 매입대금
SELECT integration.fn_build_card_settlement(d, d) AS 매입요청 FROM tx;

-- 4) 고액현금거래보고 대상과 의심거래 탐지
SELECT compliance.fn_build_ctr(d, d) AS "CTR 대상", compliance.fn_scan_aml(d, d) AS 의심거래탐지 FROM tx;

-- 5) 관광진흥개발기금과 개별소비세 적립
SELECT compliance.fn_accrue_levy(d, d) AS 적립행 FROM tx;

-- 6) 근무, 머신 이벤트, 녹화물 보관과 파기
CALL sim.work_days(common.fn_business_date(), common.fn_business_date());
CALL sim.machine_events(common.fn_business_date(), common.fn_business_date());
CALL sim.recordings(common.fn_business_date(), common.fn_business_date());
CALL sim.surveillance_alerts(common.fn_business_date(), common.fn_business_date());
SELECT surveillance.fn_dispose_recordings(d + 1) AS 파기묶음 FROM tx;

-- 7) 전표와 DW
SELECT accounting.fn_post_day(d, d) AS 전표줄, dw.fn_load(d, d) AS 적재행, dw.fn_check_quality(d) AS 품질점검 FROM tx;
SELECT journal_no AS 전표, sum(debit_amount) AS 차변, sum(credit_amount) AS 대변 FROM tx JOIN accounting.journal_entry j ON j.entry_date = tx.d GROUP BY 1 ORDER BY 1;
SELECT check_code AS 번호, check_name AS 점검, error_count AS 건수 FROM tx JOIN dw.dq_result r ON r.check_date = tx.d ORDER BY 1;

-- 8) 배치 로그와 다음 분기 파티션
INSERT INTO common.batch_job_log (job_name, business_date, started_at, ended_at, job_status, processed_count) SELECT 'BAT_DAY_CLOSE_DEMO', d, started, clock_timestamp(), '01', 1 FROM tx;
SELECT job_name AS 배치, business_date AS 기준일, common.fn_code_name('JOB_STATUS', job_status) AS 결과, round(extract(epoch FROM ended_at - started_at)::numeric, 1) AS 초 FROM common.batch_job_log WHERE job_name = 'BAT_DAY_CLOSE_DEMO';
SELECT * FROM common.fn_ensure_future_partitions(3);
ROLLBACK;   -- 저장하려면 COMMIT;

-- 9) 월 매출 구체화 뷰 갱신: 조회를 막지 않는 CONCURRENTLY. 원장이 바뀌지 않았으면 결과도 그대로다
REFRESH MATERIALIZED VIEW CONCURRENTLY dw.mv_revenue_month;
SELECT month_start AS 월, sum(gross_amount) AS 매출 FROM dw.mv_revenue_month GROUP BY 1 ORDER BY 1 DESC LIMIT 3;

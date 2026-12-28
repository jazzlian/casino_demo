-- ============================================================================
--  casino 정합성 점검 : 40. 업무 원장 사이의 대사
--  모든 항목의 건수(또는 차이)가 0 이어야 정상이다. 영업일 마감 뒤나 데이터를 고친 뒤에 실행한다.
--  기본 구축 검증은 sql/08_verify.sql, 이 파일은 업무 규칙 점검이다.
-- ============================================================================

-- [40-01] 카지노 마감
-- 용도: 칩스와 드롭이 날마다 이어지는지, 계수 절차를 지켰는지, 게임기록이 테이블 한도와 시간에 맞는지
SELECT 1 AS 번호, '개시칩스 ≠ 전날 마감칩스' AS 점검항목, count(*) AS 건수 FROM casino.table_day d JOIN casino.table_day y ON y.table_id = d.table_id AND y.business_date = d.business_date - 1 WHERE d.opening_amount <> y.closing_amount
UNION ALL SELECT 2, '마감칩스 ≠ 액면별 수량 합계', count(*) FROM casino.table_day d LEFT JOIN (SELECT table_id, business_date, sum(amount) AS amt FROM casino.table_day_chip GROUP BY 1, 2) c USING (table_id, business_date) WHERE d.day_status >= '02' AND d.closing_amount <> COALESCE(c.amt, 0)
UNION ALL SELECT 3, '필·회수 합계 ≠ 칩스전표 합계', count(*) FROM casino.table_day d LEFT JOIN (SELECT table_id, business_date, sum(amount) FILTER (WHERE slip_type = '01') AS f, sum(amount) FILTER (WHERE slip_type = '02') AS r FROM casino.chip_slip WHERE slip_status = '01' GROUP BY 1, 2) s USING (table_id, business_date)
      WHERE d.day_status = '04' AND (d.fill_amount <> COALESCE(s.f, 0) OR d.credit_amount <> COALESCE(s.r, 0))
UNION ALL SELECT 4, '사업장 집계 ≠ 테이블 합계', count(*) FROM casino.casino_day c JOIN (SELECT property_code, business_date, sum(drop_amount) AS dropped, sum(win_amount) AS win FROM casino.table_day GROUP BY 1, 2) t USING (property_code, business_date) WHERE c.close_status = '03' AND (c.table_drop <> t.dropped OR c.table_win <> t.win)
UNION ALL SELECT 5, '사업장 집계 ≠ 머신 합계', count(*) FROM casino.casino_day c JOIN (SELECT property_code, business_date, sum(win_amount) AS win FROM casino.machine_day GROUP BY 1, 2) m USING (property_code, business_date) WHERE c.close_status = '03' AND c.machine_win <> m.win
UNION ALL SELECT 6, '계수 집계표 합계 ≠ 줄 합계', count(*) FROM casino.count_session s JOIN (SELECT count_id, sum(expected_amount) AS e, sum(counted_amount) AS c FROM casino.count_line GROUP BY 1) l USING (count_id) WHERE s.expected_amount <> l.e OR s.counted_amount <> l.c
UNION ALL SELECT 7, '계수한 세 사람이 서로 다르지 않음', count(*) FROM casino.count_session WHERE counter_user_id = recorder_user_id OR recorder_user_id = supervisor_user_id OR counter_user_id = supervisor_user_id OR removal_key_user_id IN (counter_user_id, recorder_user_id, supervisor_user_id)
UNION ALL SELECT 8, '확정한 날에 사유 없는 계수 차이', count(*) FROM casino.variance v JOIN casino.casino_day c USING (property_code, business_date) WHERE c.close_status = '03' AND v.diff_amount <> 0 AND v.reason_code IS NULL
UNION ALL SELECT 9, '머신 누적 미터가 전날에서 이어지지 않음', count(*) FROM casino.machine_day d JOIN casino.machine_day y ON y.machine_id = d.machine_id AND y.business_date = d.business_date - 1 WHERE d.coin_in_meter <> y.coin_in_meter + d.coin_in OR d.coin_out_meter <> y.coin_out_meter + d.coin_out
UNION ALL SELECT 10, '마감한 영업일에 확정하지 않은 사업장', count(*) FROM common.business_day b CROSS JOIN resort.property p LEFT JOIN casino.casino_day c ON c.property_code = p.property_code AND c.business_date = b.business_date WHERE b.day_status = '02' AND COALESCE(c.close_status, '01') <> '03'
UNION ALL SELECT 11, '테이블 한도를 벗어난 평균 베팅', count(*) FROM casino.play_session s JOIN casino.gaming_table t USING (table_id) WHERE s.avg_bet NOT BETWEEN t.min_bet AND t.max_bet
UNION ALL SELECT 12, '한 사람이 동시에 두 자리에서 한 게임', count(*) FROM (SELECT started_at, lag(ended_at) OVER (PARTITION BY business_date, admission_id ORDER BY started_at) AS before_end FROM casino.play_session) x WHERE started_at < before_end
ORDER BY 1;

-- [40-02] 케이지 · 크레딧 · 티켓
-- 용도: 시재 이월, 거래 합계, 한도, 티켓 지급
SELECT 1 AS 번호, '개시현금 ≠ 전날 실사현금' AS 점검항목, count(*) AS 건수 FROM cage.cage_day d JOIN cage.cage_day y ON y.property_code = d.property_code AND y.business_date = d.business_date - 1 WHERE d.opening_cash <> y.counted_cash OR d.opening_chip <> y.counted_chip
UNION ALL SELECT 2, '실사금액 ≠ 권종별 합계', count(*) FROM cage.cage_day d JOIN (SELECT property_code, business_date, sum(amount) FILTER (WHERE item_type = '01') AS cash, sum(amount) FILTER (WHERE item_type = '02') AS chip FROM cage.cage_count GROUP BY 1, 2) c USING (property_code, business_date) WHERE d.counted_cash <> c.cash OR d.counted_chip <> COALESCE(c.chip, 0)
UNION ALL SELECT 3, '케이지 입출금 ≠ 거래 합계', count(*) FROM cage.cage_day d JOIN (SELECT property_code, business_date, sum(cash_in) AS ci, sum(cash_out) AS co FROM cage.cage_transaction WHERE txn_status = '01' GROUP BY 1, 2) t USING (property_code, business_date) WHERE d.day_status = '04' AND (d.cash_in <> t.ci OR d.cash_out <> t.co)
UNION ALL SELECT 4, '크레딧 상환액 ≠ 상환 거래 합계', count(*) FROM cage.marker m LEFT JOIN (SELECT reference_id, sum(cash_in) AS paid FROM cage.cage_transaction WHERE txn_type = '06' AND txn_status = '01' GROUP BY 1) t ON t.reference_id = m.marker_id WHERE m.settled_amount <> COALESCE(t.paid, 0)
UNION ALL SELECT 5, '크레딧 한도를 넘긴 고객', count(*) FROM cage.credit_line l JOIN (SELECT customer_id, sum(amount - settled_amount) AS used FROM cage.marker WHERE marker_status <> '02' GROUP BY 1) m USING (customer_id) WHERE m.used > l.limit_amount
UNION ALL SELECT 6, '케이지·무인교환기 회수 티켓 ≠ 지급 거래', count(*) FROM (SELECT ticket_id, amount FROM tito.ticket WHERE redeem_type IN ('01','02')) k FULL JOIN (SELECT reference_id, sum(cash_out) AS paid, count(*) AS n FROM cage.cage_transaction WHERE txn_type = '04' AND txn_status = '01' GROUP BY 1) t ON t.reference_id = k.ticket_id WHERE k.amount IS DISTINCT FROM t.paid OR t.n > 1
UNION ALL SELECT 7, '유효기간이 지나 지급한 티켓', count(*) FROM tito.ticket WHERE redeemed_date > valid_until
UNION ALL SELECT 8, '검사숫자가 틀린 티켓', count(*) FROM tito.ticket WHERE right(validation_no, 1) <> tito.fn_check_digit17(left(validation_no, 17)::bigint)::text
UNION ALL SELECT 9, '잭팟 지급 거래가 없는 잭팟', count(*) FROM casino.jackpot j WHERE j.jackpot_status = '02' AND NOT EXISTS (SELECT 1 FROM cage.cage_transaction t WHERE t.txn_type = '08' AND t.reference_id = j.session_id AND t.cash_out = j.amount AND t.business_date >= j.business_date)
UNION ALL SELECT 10, '고객이 가진 칩스가 음수인 사업장', count(*) FROM casino.v_chip_position WHERE outstanding_chip < 0
UNION ALL SELECT 11, '갚을 날이 지난 크레딧이 있는데 더 내준 크레딧', count(*) FROM cage.marker m WHERE EXISTS (SELECT 1 FROM cage.marker o WHERE o.customer_id = m.customer_id AND o.marker_id <> m.marker_id AND o.due_date < m.issued_date AND COALESCE(o.settled_date, DATE 'infinity') > m.issued_date)
ORDER BY 1;

-- [40-03] 호텔
-- 용도: 객실, 고객계정, 야간감사
SELECT 1 AS 번호, '투숙중인데 객실 상태가 투숙이 아님' AS 점검항목, count(*) AS 건수 FROM hotel.stay s JOIN hotel.room r USING (room_id) WHERE s.stay_status = '01' AND r.room_status <> '03'
UNION ALL SELECT 2, '객실 상태는 투숙인데 투숙객이 없음', count(*) FROM hotel.room r WHERE r.room_status = '03' AND NOT EXISTS (SELECT 1 FROM hotel.stay s WHERE s.room_id = r.room_id AND s.stay_status = '01')
UNION ALL SELECT 3, '한 객실에 투숙이 겹침', count(*) FROM hotel.stay a JOIN hotel.stay b ON b.room_id = a.room_id AND b.stay_id > a.stay_id AND a.check_in_date < COALESCE(b.check_out_date, DATE 'infinity') AND b.check_in_date < COALESCE(a.check_out_date, DATE 'infinity') AND b.check_in_date > common.fn_business_date() - 60 AND a.check_in_date > common.fn_business_date() - 60
UNION ALL SELECT 4, '정산을 마친 계정의 잔액', count(*) FROM hotel.folio f JOIN (SELECT folio_id, sum(amount) AS balance FROM hotel.folio_line GROUP BY 1) l USING (folio_id) WHERE f.folio_status = '02' AND l.balance <> 0
UNION ALL SELECT 5, '야간감사 전일 잔액 ≠ 전날 당일 잔액', count(*) FROM hotel.night_audit d JOIN hotel.night_audit y ON y.property_code = d.property_code AND y.business_date = d.business_date - 1 WHERE d.opening_ledger <> y.closing_ledger
UNION ALL SELECT 6, '묵었는데 객실료가 없는 밤', count(*) FROM hotel.stay s JOIN hotel.folio f ON f.stay_id = s.stay_id CROSS JOIN LATERAL generate_series(s.check_in_date::timestamp, (COALESCE(s.check_out_date, common.fn_business_date()) - 1)::timestamp, interval '1 day') d
      WHERE s.check_in_date > common.fn_business_date() - 60 AND NOT EXISTS (SELECT 1 FROM hotel.folio_line l WHERE l.folio_id = f.folio_id AND l.business_date = d::date AND l.line_type = '01')
UNION ALL SELECT 7, '객실료를 두 번 올린 밤', count(*) FROM (SELECT folio_id, business_date FROM hotel.folio_line WHERE line_type = '01' GROUP BY 1, 2 HAVING count(*) > 1) x
UNION ALL SELECT 8, '객실후불 전표 ≠ 고객계정', count(*) FROM (SELECT business_date, property_code, sum(net_amount + vat_amount) AS a FROM resort.facility_sale WHERE payment_method = '03' AND sale_status = '01' GROUP BY 1, 2) s FULL JOIN (SELECT business_date, property_code, sum(amount) AS b FROM hotel.folio_line WHERE line_type IN ('02','03') GROUP BY 1, 2) l USING (business_date, property_code) WHERE a IS DISTINCT FROM b
UNION ALL SELECT 9, '객실보다 많이 받은 예약', count(*) FROM (SELECT r.room_type_id, d FROM generate_series(common.fn_business_date(), common.fn_business_date() + 60, interval '1 day') d JOIN hotel.reservation r ON r.reservation_status IN ('01','02') AND r.arrival_date <= d AND r.departure_date > d GROUP BY 1, 2
      HAVING count(*) > (SELECT count(*) FROM hotel.room x WHERE x.room_type_id = r.room_type_id AND x.room_status <> '04')) x
UNION ALL SELECT 10, '일일 실적 객실매출 ≠ 객실료 합계', count(*) FROM hotel.hotel_day h LEFT JOIN (SELECT property_code, business_date, sum(net_amount) AS net FROM hotel.folio_line WHERE line_type = '01' GROUP BY 1, 2) l USING (property_code, business_date) WHERE h.room_revenue <> COALESCE(l.net, 0)
ORDER BY 1;

-- [40-04] 회계 대사 (업무 원장 합계 - 전표 합계)
-- 용도: 마감한 날까지의 업무 잔액과 회계 잔액
WITH d AS (SELECT max(business_date) AS closed FROM common.business_day WHERE day_status = '02'),
gl AS (SELECT account_code, sum(debit_amount - credit_amount) AS bal FROM accounting.journal_entry GROUP BY 1),
x AS (
SELECT 1 AS 번호, '테이블매출' AS 항목, (SELECT sum(table_win) FROM casino.casino_day WHERE close_status = '03' AND business_date <= closed) AS 업무원장, -(SELECT bal FROM gl WHERE account_code = '4010') AS 전표 FROM d
UNION ALL SELECT 2, '머신매출', (SELECT sum(machine_win) FROM casino.casino_day WHERE close_status = '03' AND business_date <= closed), -(SELECT bal FROM gl WHERE account_code = '4020') FROM d
UNION ALL SELECT 3, '객실매출', (SELECT sum(room_revenue) FROM hotel.hotel_day WHERE business_date <= closed), -(SELECT bal FROM gl WHERE account_code = '4030') FROM d
UNION ALL SELECT 4, '부대업장매출', (SELECT sum(net_amount) FROM resort.facility_sale WHERE sale_status = '01' AND business_date <= closed), -(SELECT sum(bal) FROM gl WHERE account_code IN ('4040','4050')) FROM d
UNION ALL SELECT 5, '칩스부채(고객 보유 칩스)', (SELECT sum(outstanding_chip) FROM casino.v_chip_position WHERE business_date = closed), -(SELECT bal FROM gl WHERE account_code = '2010') FROM d
UNION ALL SELECT 6, '티켓부채(미사용 티켓)', (SELECT sum(amount) FROM tito.ticket k WHERE business_date <= closed AND (redeemed_date IS NULL OR redeemed_date > closed) AND NOT (ticket_status = '03' AND valid_until < closed)
       AND NOT (ticket_status = '04' AND EXISTS (SELECT 1 FROM tito.ticket_event e WHERE e.ticket_id = k.ticket_id AND e.event_type = '05' AND e.event_at < closed + 1))), -(SELECT bal FROM gl WHERE account_code = '2020') FROM d
UNION ALL SELECT 7, '크레딧 채권(미상환)', (SELECT sum(chip_out) FILTER (WHERE txn_type = '05') - COALESCE(sum(cash_in) FILTER (WHERE txn_type = '06'), 0) FROM cage.cage_transaction WHERE txn_status = '01' AND business_date <= closed), (SELECT bal FROM gl WHERE account_code = '1110') FROM d
UNION ALL SELECT 8, '투숙객 미수금(미결잔액)', (SELECT sum(closing_ledger) FROM hotel.night_audit WHERE business_date = closed), (SELECT bal FROM gl WHERE account_code = '1120') FROM d
UNION ALL SELECT 9, '카드 미수금(입금 전)', (SELECT sum(approval_amount) FROM integration.card_settlement WHERE business_date <= closed AND (deposit_date IS NULL OR deposit_date > closed)), (SELECT bal FROM gl WHERE account_code = '1130') FROM d
UNION ALL SELECT 10, '케이지 현금 증가', (SELECT sum(c.counted_cash) FROM cage.cage_day c WHERE c.business_date = closed) - (SELECT sum(standard_cash) FROM resort.property), (SELECT bal FROM gl WHERE account_code = '1010') FROM d
UNION ALL SELECT 11, '차변 합계 - 대변 합계', 0, (SELECT sum(bal) FROM gl) FROM d)
SELECT 번호, 항목, 업무원장, 전표, COALESCE(업무원장, 0) - COALESCE(전표, 0) AS 차이 FROM x ORDER BY 1;

-- [40-05] 준법 · 서베일런스
-- 용도: 법에서 막은 입장, 보고 누락, 영상 보존
SELECT 1 AS 번호, '입장시킨 내국인' AS 점검항목, count(*) AS 건수 FROM casino.admission a JOIN customer.customer c USING (customer_id) WHERE a.decision = '01' AND c.resident_type = '03'
UNION ALL SELECT 2, '입장시킨 19세 미만', count(*) FROM casino.admission a JOIN customer.customer c USING (customer_id) WHERE a.decision = '01' AND c.birth_date > a.business_date - interval '19 years'
UNION ALL SELECT 3, '제한 기간에 입장한 출입제한자', count(*) FROM casino.admission a JOIN customer.exclusion e ON e.customer_id = a.customer_id AND a.business_date > e.start_date AND a.business_date <= COALESCE(e.end_date, DATE 'infinity') AND (e.property_code IS NULL OR e.property_code = a.property_code) AND e.exclusion_status = '01' WHERE a.decision = '01'
UNION ALL SELECT 4, '고액현금거래 보고 누락', count(*) FROM (SELECT p.company_code, v.customer_id, v.business_date, v.flow_type FROM compliance.v_customer_cash v JOIN resort.property p USING (property_code) WHERE v.business_date IN (SELECT business_date FROM common.business_day WHERE day_status = '02' AND business_date > common.fn_business_date() - 120)
      GROUP BY 1, 2, 3, 4 HAVING sum(v.amount) >= (SELECT common.fn_param('CTR_AMOUNT'))) x WHERE NOT EXISTS (SELECT 1 FROM compliance.ctr_report r WHERE r.company_code = x.company_code AND r.customer_id = x.customer_id AND r.business_date = x.business_date AND r.flow_type = x.flow_type)
UNION ALL SELECT 5, '접수된 보고에 접수번호가 없음', (SELECT count(*) FROM compliance.ctr_report WHERE report_status = '03' AND receipt_no IS NULL) + (SELECT count(*) FROM compliance.str_report WHERE report_status = '03' AND receipt_no IS NULL)
UNION ALL SELECT 6, '3영업일을 넘겨 낸 의심거래보고', count(*) FROM compliance.str_report WHERE submitted_at::date > due_date
UNION ALL SELECT 7, '확인하지 않고 처리한 기준금액 이상 거래', count(*) FROM cage.cage_transaction WHERE kyc_checked_yn = 'N' AND (GREATEST(chip_in, chip_out) >= (SELECT common.fn_param('KYC_CHIP_AMOUNT')) OR usd_amount >= (SELECT common.fn_param('KYC_FX_USD')))
UNION ALL SELECT 8, '보존기간 안인데 원본이 없는 사건 영상', count(*) FROM surveillance.evidence e WHERE e.evidence_status = '01' AND NOT EXISTS (SELECT 1 FROM surveillance.recording r WHERE r.camera_id = e.camera_id AND r.business_date = e.business_date)
UNION ALL SELECT 9, '최소 보관기간 전에 파기한 녹화물', count(*) FROM surveillance.recording_disposal WHERE disposed_date - recorded_date < (SELECT common.fn_param('CCTV_COUNT_DAYS'))
UNION ALL SELECT 10, '사건으로 넘긴 알림에 사건이 없음', count(*) FROM surveillance.alert a WHERE a.alert_status = '03' AND NOT EXISTS (SELECT 1 FROM surveillance.incident i WHERE i.alert_id = a.alert_id)
UNION ALL SELECT 11, '자금세탁 위험으로 출입을 막았는데 위험등급이 낮은 고객', count(*) FROM customer.exclusion e JOIN customer.customer c USING (customer_id) WHERE e.exclusion_type = '04' AND e.exclusion_status = '01' AND c.risk_grade <> '03'
ORDER BY 1;

-- [40-06] 고객 · 예약 · 인사 · 단가
-- 용도: 포인트 잔액, 콤프 한도와 승인, 급여 산식, 겹친 계약단가, 예약 채널과 정원, 가입 나이
SELECT 1 AS 번호, '포인트 잔액 ≠ 원장 합계' AS 점검항목, count(*) AS 건수 FROM customer.membership m LEFT JOIN (SELECT customer_id, sum(point_amount) AS pt FROM customer.point_ledger GROUP BY 1) l USING (customer_id) WHERE m.point_balance <> COALESCE(l.pt, 0)
UNION ALL SELECT 2, '총괄 승인 없이 한도를 넘긴 콤프', count(*) FROM customer.comp WHERE amount > (SELECT common.fn_param('COMP_HOST_LIMIT')) AND approved_by IS NULL
UNION ALL SELECT 3, '실지급액 ≠ 지급 - 공제', count(*) FROM hr.payroll WHERE net_pay <> base_pay + overtime_pay + night_pay - deduction_amount
UNION ALL SELECT 4, '기간이 겹친 계약단가', count(*) FROM pricing.price_agreement a JOIN pricing.price_agreement b ON b.item_id = a.item_id AND b.supplier_id = a.supplier_id AND b.agreement_id > a.agreement_id AND a.valid_from <= COALESCE(b.valid_to, DATE 'infinity') AND b.valid_from <= COALESCE(a.valid_to, DATE 'infinity')
UNION ALL SELECT 5, '발주금액 ≠ 수량 × 단가', count(*) FROM pricing.purchase_order_line WHERE line_amount <> round(quantity * order_price)
UNION ALL SELECT 6, '홀로 신청하고 홀로 승인한 단가변경', count(*) FROM pricing.price_change WHERE change_status = '02' AND decided_by = requested_by
UNION ALL SELECT 7, '예약보다 먼저 취소한 예약', count(*) FROM hotel.reservation WHERE cancelled_at < booked_at
UNION ALL SELECT 8, '온라인 회원이 아닌 홈페이지 예약', count(*) FROM hotel.reservation r WHERE r.channel_code = '01' AND NOT EXISTS (SELECT 1 FROM digital.online_account a WHERE a.customer_id = r.customer_id)
UNION ALL SELECT 9, '가입할 때 19세가 안 된 고객', count(*) FROM customer.customer WHERE birth_date + interval '19 years' > registered_date
UNION ALL SELECT 10, '객실 정원을 넘긴 예약', count(*) FROM hotel.reservation r JOIN hotel.room_type t USING (room_type_id) WHERE r.guest_count > t.max_guests
UNION ALL SELECT 11, '남은 콤프 한도를 넘겼는데 총괄 승인이 없음', count(*) FROM (SELECT amount, approved_by, theo_basis, COALESCE(sum(amount) OVER (PARTITION BY customer_id ORDER BY issued_date RANGE BETWEEN interval '89 days' PRECEDING AND interval '1 day' PRECEDING), 0) AS given FROM customer.comp WHERE comp_status <> '03') k
      WHERE approved_by IS NULL AND amount > theo_basis * (SELECT max(comp_rate) FROM customer.tier) - given
UNION ALL SELECT 12, '출입제한 중에 발급한 콤프', count(*) FROM customer.comp k JOIN customer.exclusion e USING (customer_id) WHERE k.issued_date > e.start_date AND k.issued_date <= COALESCE(e.end_date, DATE 'infinity') AND k.issued_date < COALESCE(e.released_at::date, DATE 'infinity') AND (e.property_code IS NULL OR e.property_code = k.property_code)
ORDER BY 1;

-- [40-07] 외부 연동 · 참조 무결성
-- 용도: 전문과 업무 상태가 맞는지, FK 가 없는 파티션 테이블의 논리적 참조
SELECT 1 AS 번호, '접수한 CTR 에 성공 전문이 없음' AS 점검항목, count(*) AS 건수 FROM compliance.ctr_report r WHERE r.report_status = '03' AND NOT EXISTS (SELECT 1 FROM integration.message m WHERE m.interface_code = 'FIU-CTR' AND m.source_id = r.ctr_id AND m.message_status = '02')
UNION ALL SELECT 2, '같은 열쇠로 두 번 만든 전문', count(*) FROM (SELECT interface_code, message_key FROM integration.message GROUP BY 1, 2 HAVING count(*) > 1) x
UNION ALL SELECT 3, '시도 횟수 ≠ 시도 이력', count(*) FROM integration.message m LEFT JOIN (SELECT message_id, count(*) AS n FROM integration.message_attempt GROUP BY 1) a USING (message_id) WHERE m.attempt_count <> COALESCE(a.n, 0)
UNION ALL SELECT 4, '게임기록→입장', count(*) FROM casino.play_session s WHERE NOT EXISTS (SELECT 1 FROM casino.admission a WHERE a.admission_id = s.admission_id AND a.business_date = s.business_date)
UNION ALL SELECT 5, '케이지거래→고객', count(*) FROM cage.cage_transaction t WHERE NOT EXISTS (SELECT 1 FROM customer.customer c WHERE c.customer_id = t.customer_id)
UNION ALL SELECT 6, '고객계정내역→고객계정', count(*) FROM hotel.folio_line l WHERE NOT EXISTS (SELECT 1 FROM hotel.folio f WHERE f.folio_id = l.folio_id)
UNION ALL SELECT 7, '전표→계정과목', count(*) FROM accounting.journal_entry j WHERE NOT EXISTS (SELECT 1 FROM accounting.gl_account g WHERE g.account_code = j.account_code)
UNION ALL SELECT 8, '전표별 차변 ≠ 대변', count(*) FROM (SELECT journal_no FROM accounting.journal_entry GROUP BY 1 HAVING sum(debit_amount) <> sum(credit_amount)) x
ORDER BY 1;

-- [40-08] 영업일 이후 날짜로 기록된 업무 데이터 (참고)
-- 용도: 0 이 아니어도 된다. 앞으로 도착할 예약과 미리 만든 요금만 있어야 한다
SELECT '앞으로 도착할 예약' AS 구분, count(*) AS 건수 FROM hotel.reservation WHERE arrival_date > common.fn_business_date()
UNION ALL SELECT '카지노 입장', count(*) FROM casino.admission WHERE business_date > common.fn_business_date()
UNION ALL SELECT '케이지 거래', count(*) FROM cage.cage_transaction WHERE business_date > common.fn_business_date()
UNION ALL SELECT '고객계정 내역', count(*) FROM hotel.folio_line WHERE business_date > common.fn_business_date()
UNION ALL SELECT '전표', count(*) FROM accounting.journal_entry WHERE entry_date > common.fn_business_date();

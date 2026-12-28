-- 데이터 품질·정합성 검증. 원천(OLTP)과 DW, 시스템 간 금액을 대사한다.
DELETE FROM dw.dq_result;
WITH lim AS (SELECT max(date_key) d FROM dw.dim_date),
c(code, name, s, t, v) AS (
  SELECT 'DQ-01', '테이블 매출: CMS 마감 = DW', (SELECT sum(win_amount) FROM cms.table_daily), (SELECT sum(win_amount) FROM dw.fact_table_daily), 0::bigint
  UNION ALL SELECT 'DQ-02', '머신 매출: CMS 미터 = DW', (SELECT sum(win_amount) FROM cms.machine_daily), (SELECT sum(win_amount) FROM dw.fact_machine_daily), 0
  UNION ALL SELECT 'DQ-03', '드롭액 = 카운트룸 계산금액', (SELECT sum(drop_amount) FROM cms.table_daily), (SELECT sum(counted_amount) FROM cms.drop_count),
    (SELECT count(*) FROM cms.table_daily t JOIN cms.drop_count k USING (table_id, biz_date) WHERE t.drop_amount <> k.counted_amount)
  UNION ALL SELECT 'DQ-04', '티켓 발행액: TITO = 머신 미터', (SELECT sum(amount) FROM tito.ticket, lim WHERE issue_biz_date <= d), (SELECT sum(ticket_out) FROM cms.machine_daily),
    (SELECT count(*) FROM (SELECT issue_machine_id m, issue_biz_date b, sum(amount) a FROM tito.ticket, lim WHERE issue_biz_date <= d GROUP BY 1, 2) x
      FULL JOIN cms.machine_daily y ON y.machine_id = x.m AND y.biz_date = x.b WHERE coalesce(x.a, 0) <> coalesce(y.ticket_out, 0))
  UNION ALL SELECT 'DQ-05', '티켓 투입액: TITO = 머신 미터', (SELECT sum(amount) FROM tito.ticket, lim WHERE redeem_channel = 'MACHINE' AND redeem_biz_date <= d), (SELECT sum(ticket_in) FROM cms.machine_daily),
    (SELECT count(*) FROM (SELECT redeem_ref m, redeem_biz_date b, sum(amount) a FROM tito.ticket, lim WHERE redeem_channel = 'MACHINE' AND redeem_biz_date <= d GROUP BY 1, 2) x
      FULL JOIN cms.machine_daily y ON y.machine_id = x.m AND y.biz_date = x.b WHERE coalesce(x.a, 0) <> coalesce(y.ticket_in, 0))
  UNION ALL SELECT 'DQ-06', '객실 매출: PMS 폴리오 = DW', (SELECT sum(net_amount) FROM pms.folio_item, lim WHERE item_kind = 'ROOM' AND biz_date <= d), (SELECT sum(room_revenue) FROM dw.fact_hotel_daily), 0
  UNION ALL SELECT 'DQ-07', '퇴실 고객 폴리오 잔액 0원', 0, (SELECT coalesce(sum(b), 0) FROM (SELECT sum(net_amount + vat_amount) b FROM pms.folio_item JOIN pms.stay USING (stay_id) WHERE checkout_at IS NOT NULL GROUP BY stay_id) x),
    (SELECT count(*) FROM (SELECT 1 FROM pms.folio_item JOIN pms.stay USING (stay_id) WHERE checkout_at IS NOT NULL GROUP BY stay_id HAVING sum(net_amount + vat_amount) <> 0) x)
  UNION ALL SELECT 'DQ-08', '객실 콤프: CMS = PMS 콤프결제', (SELECT coalesce(sum(c.amount), 0) FROM cms.comp c JOIN pms.reservation r USING (reservation_id) WHERE r.status = 'CHECKED_OUT'),
    (SELECT coalesce(-sum(net_amount), 0) FROM pms.folio_item WHERE pay_method = 'COMP'), 0
  UNION ALL SELECT 'DQ-09', '개시칩스 = 전일 마감칩스', 0, 0,
    (SELECT count(*) FROM (SELECT opening_chips o, lag(closing_chips) OVER (PARTITION BY table_id ORDER BY biz_date) p FROM cms.table_daily) x WHERE p IS NOT NULL AND o <> p)
  UNION ALL SELECT 'DQ-10', '필·콜렉션: 수불부 = 테이블 마감', (SELECT sum(amount) FROM cms.chip_move), (SELECT sum(fill_amount + collection_amount) FROM cms.table_daily), 0
  UNION ALL SELECT 'DQ-11', '거래일시와 영업일자(06시 경계) 일치', 0, 0,
    (SELECT count(*) FROM cms.cage_txn, lim WHERE biz_date <= d AND (txn_at AT TIME ZONE 'Asia/Seoul' - interval '6 hours')::date <> biz_date)
  UNION ALL SELECT 'DQ-12', '300만원 이상 칩스 거래 고객확인 누락', 0, 0,
    (SELECT count(*) FROM cms.cage_txn t WHERE t.txn_type LIKE 'CHIP%' AND t.krw_amount >= 3000000
      AND NOT EXISTS (SELECT 1 FROM cmp.kyc_record k WHERE k.customer_id = t.customer_id AND t.biz_date BETWEEN k.verified_on AND k.next_due_on))
  UNION ALL SELECT 'DQ-13', '총매출: 경영마트 = 부문 합계', (SELECT sum(total_revenue) FROM dw.mart_ir_daily),
    (SELECT sum(win_amount) FROM dw.fact_table_daily) + (SELECT sum(win_amount) FROM dw.fact_machine_daily) + (SELECT sum(room_revenue + other_revenue) FROM dw.fact_hotel_daily) + (SELECT sum(net_amount) FROM dw.fact_facility_daily), 0
)
INSERT INTO dw.dq_result (check_code, check_name, source_value, target_value, violation_cnt, passed_yn)
SELECT code, name, s, t, greatest(v, CASE WHEN s <> t THEN 1 ELSE 0 END), s = t AND v = 0 FROM c;

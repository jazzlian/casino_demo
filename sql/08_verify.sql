-- ============================================================================
--  casino : 복합리조트 업무 테스트용 데모 데이터베이스
--  08. 검증 리포트 (행수 / 용량 / 파티션 / 정합성 / 샘플 업무 쿼리)
-- ============================================================================
\set ON_ERROR_STOP on
SET client_min_messages = warning;
SET timezone TO 'Asia/Seoul';
\pset footer off

\echo ''
\echo '=== 1. 데이터베이스 전체 용량 ==='
SELECT current_database() AS database, pg_size_pretty(pg_database_size(current_database())) AS total_size;

\echo ''
\echo '=== 2. 스키마별 용량 ==='
SELECT n.nspname AS schema_name,
       count(*) FILTER (WHERE c.relkind IN ('r','p') AND NOT c.relispartition) AS tables,
       count(*) FILTER (WHERE c.relkind = 'r' AND c.relispartition) AS partitions,
       pg_size_pretty(sum(pg_total_relation_size(c.oid)) FILTER (WHERE c.relkind IN ('r','m'))) AS total_size
FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
WHERE c.relkind IN ('r','p','m') AND n.nspname IN ('common','resort','customer','casino','cage','tito','hotel','pricing','hr','compliance','surveillance','integration','accounting','dw','audit','digital')
GROUP BY n.nspname ORDER BY sum(pg_total_relation_size(c.oid)) FILTER (WHERE c.relkind IN ('r','m')) DESC NULLS LAST;

\echo ''
\echo '=== 3. 테이블별 행수(통계 추정) / 용량 (파티션 합산, 큰 순서로 40개) ==='
SELECT n.nspname || '.' || c.relname AS table_name, CASE WHEN c.relkind = 'p' THEN 'partitioned' ELSE 'table' END AS kind,
       to_char(sum(GREATEST(l.reltuples, 0)), 'FM999,999,999,999') AS est_rows, pg_size_pretty(sum(pg_relation_size(l.oid))) AS heap_size,
       pg_size_pretty(sum(pg_total_relation_size(l.oid)) - sum(pg_relation_size(l.oid))) AS index_toast_size, pg_size_pretty(sum(pg_total_relation_size(l.oid))) AS total_size
FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
JOIN pg_class l ON l.relkind = 'r' AND (l.oid = c.oid OR (l.relispartition AND pg_partition_root(l.oid) = c.oid))
WHERE c.relkind IN ('r','p') AND NOT c.relispartition AND n.nspname IN ('common','resort','customer','casino','cage','tito','hotel','pricing','hr','compliance','surveillance','integration','accounting','dw','audit','digital')
GROUP BY n.nspname, c.relname, c.relkind ORDER BY sum(pg_total_relation_size(l.oid)) DESC LIMIT 40;

\echo ''
\echo '=== 4. 파티션 테이블 현황 ==='
SELECT p.oid::regclass AS partitioned_table, pg_get_partkeydef(p.oid) AS partition_key, count(*) AS partitions,
       min(c.relname) FILTER (WHERE c.relname ~ '_y[0-9]{4}m[0-9]{2}$') AS first_partition, max(c.relname) FILTER (WHERE c.relname ~ '_y[0-9]{4}m[0-9]{2}$') AS last_partition
FROM pg_class p JOIN pg_inherits i ON i.inhparent = p.oid JOIN pg_class c ON c.oid = i.inhrelid WHERE p.relkind = 'p' AND NOT p.relispartition GROUP BY p.oid ORDER BY 1;

\echo ''
\echo '=== 5. 핵심 테이블 정확한 행수 ==='
SELECT 'customer.customer' AS table_name, count(*) AS rows FROM customer.customer
UNION ALL SELECT 'casino.admission', count(*) FROM casino.admission
UNION ALL SELECT 'casino.play_session', count(*) FROM casino.play_session
UNION ALL SELECT 'casino.table_day', count(*) FROM casino.table_day
UNION ALL SELECT 'cage.cage_transaction', count(*) FROM cage.cage_transaction
UNION ALL SELECT 'tito.ticket', count(*) FROM tito.ticket
UNION ALL SELECT 'hotel.reservation', count(*) FROM hotel.reservation
UNION ALL SELECT 'hotel.folio_line', count(*) FROM hotel.folio_line
UNION ALL SELECT 'resort.facility_sale', count(*) FROM resort.facility_sale
UNION ALL SELECT 'compliance.ctr_report', count(*) FROM compliance.ctr_report
UNION ALL SELECT 'surveillance.alert', count(*) FROM surveillance.alert
UNION ALL SELECT 'integration.message', count(*) FROM integration.message
UNION ALL SELECT 'hr.work_schedule', count(*) FROM hr.work_schedule
UNION ALL SELECT 'accounting.journal_entry', count(*) FROM accounting.journal_entry;

\echo ''
\echo '=== 6. 업무 분포 ==='
SELECT p.short_name AS property, count(*) AS days, sum(d.visitor_count) AS visits, round(sum(d.table_drop + d.booth_drop) / 1e8) AS "drop(억원)", round(100 * sum(d.table_win) / sum(d.table_drop + d.booth_drop), 1) AS "hold(%)", round(sum(d.total_win) / 1e8) AS "win(억원)"
FROM casino.casino_day d JOIN resort.property p USING (property_code) WHERE d.close_status = '03' GROUP BY p.property_code ORDER BY p.sort_order;

SELECT p.short_name AS hotel, round(avg(h.occupancy_rate), 1) AS "occupancy(%)", round(sum(h.room_revenue) / nullif(sum(h.rooms_sold), 0)) AS adr, round(sum(h.room_revenue) / sum(h.rooms_total - h.rooms_out)) AS revpar, sum(h.no_show_count) AS no_shows
FROM hotel.hotel_day h JOIN resort.property p USING (property_code) GROUP BY p.property_code ORDER BY p.sort_order;

SELECT common.fn_code_name('ALERT_TYPE', alert_type) AS surveillance_alert, count(*) AS alerts, count(*) FILTER (WHERE alert_status = '03') AS to_incident, count(*) FILTER (WHERE alert_status IN ('01','02')) AS open FROM surveillance.alert GROUP BY alert_type ORDER BY alert_type;

SELECT interface_code, count(*) AS messages, count(*) FILTER (WHERE message_status = '02') AS done, count(*) FILTER (WHERE message_status IN ('01','03')) AS waiting, count(*) FILTER (WHERE message_status = '04') AS stopped FROM integration.message GROUP BY 1 ORDER BY 1;

\echo ''
\echo '=== 7. 논리 참조 정합성 (파티션 테이블은 FK 없이 논리 참조) — 모두 0 이어야 함 ==='
SELECT '입장→고객' AS check_name, count(*) AS orphans FROM casino.admission a WHERE a.customer_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM customer.customer c WHERE c.customer_id = a.customer_id)
UNION ALL SELECT '게임기록→입장', count(*) FROM casino.play_session s WHERE NOT EXISTS (SELECT 1 FROM casino.admission a WHERE a.admission_id = s.admission_id AND a.business_date = s.business_date)
UNION ALL SELECT '케이지거래→고객', count(*) FROM cage.cage_transaction t WHERE NOT EXISTS (SELECT 1 FROM customer.customer c WHERE c.customer_id = t.customer_id)
UNION ALL SELECT '케이지거래→출납원', count(*) FROM cage.cage_transaction t WHERE NOT EXISTS (SELECT 1 FROM common.app_user u WHERE u.user_id = t.cashier_user_id)
UNION ALL SELECT '티켓이력→티켓', count(*) FROM tito.ticket_event e WHERE e.ticket_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM tito.ticket k WHERE k.ticket_id = e.ticket_id)
UNION ALL SELECT '고객계정내역→고객계정', count(*) FROM hotel.folio_line l WHERE NOT EXISTS (SELECT 1 FROM hotel.folio f WHERE f.folio_id = l.folio_id)
UNION ALL SELECT '포인트원장→고객', count(*) FROM customer.point_ledger p WHERE NOT EXISTS (SELECT 1 FROM customer.customer c WHERE c.customer_id = p.customer_id)
UNION ALL SELECT '연동시도→전문', count(*) FROM integration.message_attempt a WHERE NOT EXISTS (SELECT 1 FROM integration.message m WHERE m.message_id = a.message_id)
UNION ALL SELECT '전표→계정과목', count(*) FROM accounting.journal_entry j WHERE NOT EXISTS (SELECT 1 FROM accounting.gl_account g WHERE g.account_code = j.account_code)
UNION ALL SELECT '차대변이 다른 전표', count(*) FROM (SELECT journal_no FROM accounting.journal_entry GROUP BY 1 HAVING sum(debit_amount) <> sum(credit_amount)) x
UNION ALL SELECT '기본 파티션에 들어간 행', (SELECT count(*) FROM casino.admission_default) + (SELECT count(*) FROM casino.play_session_default) + (SELECT count(*) FROM cage.cage_transaction_default) + (SELECT count(*) FROM hotel.folio_line_default) + (SELECT count(*) FROM integration.message_default);

\echo ''
\echo '=== 8. 샘플 업무 쿼리 (파티션 프루닝) ==='
\timing on
-- 최근 3개월 사업장별 테이블 홀드율
SELECT to_char(date_trunc('month', business_date), 'YYYY-MM') AS month, property_code, round(sum(table_drop + booth_drop) / 1e8, 1) AS "drop(억원)", round(100 * sum(table_win) / sum(table_drop + booth_drop), 1) AS "hold(%)"
FROM casino.casino_day WHERE business_date >= DATE '2026-10-01' AND close_status = '03' GROUP BY 1, 2 ORDER BY 1, 2;

-- 케이지: 하루치 거래만 읽는다
EXPLAIN (COSTS OFF)
SELECT txn_type, count(*), sum(cash_out) FROM cage.cage_transaction WHERE business_date = DATE '2026-12-26' AND property_code = 'ICN' GROUP BY 1;
\timing off

\echo ''
\echo '=== 검증 완료 ==='

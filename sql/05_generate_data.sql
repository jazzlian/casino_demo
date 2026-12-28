-- ============================================================================
--  casino : 복합리조트 업무 테스트용 데모 데이터베이스
--  05. 고객과 2년치 영업 데이터 생성
--
--  psql -v sf=0.1 -f 05_generate_data.sql
--    sf : 04 에서 쓴 규모 배수와 같아야 한다. 고객 50만 × sf, 입장 연 110만 × sf
--
--  구성
--    1~5   영업 시뮬레이터(schema sim)의 절차를 만든다. 업무화면의 영업일 마감도 같은 절차로 하루를 보낸다
--    6     고객을 만들고, 절차를 2025-01-01 부터 어제까지 돌린 뒤, 오늘 오후 3시까지 영업한 상태로 맞춘다
--  난수는 행 번호를 해시한 값이라 몇 번을 다시 만들어도 같은 데이터가 나온다
-- ============================================================================
\set ON_ERROR_STOP on
\if :{?sf}
\else
\set sf 0.1
\endif
\timing on
SET client_min_messages = warning;
SET timezone TO 'Asia/Seoul';
SET work_mem = '256MB';
SET maintenance_work_mem = '512MB';
SET synchronous_commit = off;
SET jit = off;

-- ============================================================================
-- 1. 시뮬레이터 설정
-- ============================================================================
\echo '1. 시뮬레이터 설정'
CREATE TABLE sim.property_cfg (property_code char(3) PRIMARY KEY, pidx int, visitors int, money float8, occupancy float8, casino_guest float8, sales_facility int);
COMMENT ON TABLE sim.property_cfg IS '사업장별 하루 입장객(SF 1), 씀씀이, 객실점유율, 투숙객 가운데 카지노 고객 비율';
INSERT INTO sim.property_cfg VALUES ('ICN',1,1500,1.10,0.76,0.42,4),('SEL',2,1000,1.05,0,0,11),('PUS',3,330,0.85,0.71,0.16,14),('CJU',4,250,0.80,0,0,18);
CREATE TABLE sim.tier_cfg (tier int PRIMARY KEY, buy_in float8, machine_buy float8, unit numeric, comp_rate float8);
INSERT INTO sim.tier_cfg VALUES (1,800000,120000,10000,0),(2,2000000,300000,10000,0),(3,5500000,700000,100000,0.20),(4,18000000,1500000,1000000,0.45),(5,70000000,3000000,1000000,0.70);

-- 게임별로 앉을 수 있는 테이블. 그 게임이 없는 사업장은 바카라로 돌린다
CREATE TABLE sim.table_pool AS
WITH want AS (SELECT p.property_code, g.game_code, z.zone FROM resort.property p CROSS JOIN (SELECT game_code FROM casino.game WHERE game_class = '01') g CROSS JOIN (VALUES ('01'), ('02')) z(zone)),
cand AS (SELECT w.*, t.table_id, CASE WHEN t.game_code = w.game_code AND t.zone_code = w.zone THEN 1 WHEN t.game_code = w.game_code THEN 2 WHEN t.game_code = 'BAC' AND t.zone_code = '01' THEN 3 ELSE 9 END AS fit
           FROM want w JOIN casino.gaming_table t USING (property_code)),
best AS (SELECT c.*, min(fit) OVER (PARTITION BY property_code, game_code, zone) AS best_fit FROM cand c)
SELECT property_code, game_code AS want_game, zone, table_id FROM best WHERE fit = best_fit;
CREATE INDEX ON sim.table_pool (property_code, want_game, zone);

-- 배당률이 이론값과 다른 머신 세 대(점검 화면에서 찾아낼 이상 징후)
CREATE TABLE sim.machine_drift AS SELECT machine_id, (ARRAY[-8.0, 7.5, -8.5])[row_number() OVER (ORDER BY machine_id)]::float8 AS drift FROM casino.gaming_machine WHERE property_code = 'ICN' AND machine_no IN ('M004','M007','M012');
CREATE UNIQUE INDEX ON sim.machine_drift (machine_id);

-- 06시부터 24시간의 도착 분포(누적)
CREATE OR REPLACE FUNCTION sim.arrival_hour(p float8) RETURNS int LANGUAGE sql IMMUTABLE PARALLEL SAFE AS
$$ SELECT width_bucket(p, ARRAY[0.01,0.02,0.035,0.055,0.085,0.12,0.16,0.21,0.265,0.32,0.375,0.43,0.49,0.56,0.64,0.72,0.795,0.86,0.91,0.945,0.97,0.985,0.995]::float8[]) $$;

-- ============================================================================
-- 2. 카지노 영업: 환율 → 입장 → 게임 → 티켓·케이지·포인트·콤프
--    p_h_lo, p_h_hi 는 06시부터 센 시간이다. 오늘은 0~9(오후 3시까지)만 돌려 두고, 마감할 때 9~24 를 돌린다.
--    오후 3시에 아직 안에 있는 손님은 입장 기록만 있고, 게임과 정산은 나가는 때(마감)에 만든다
-- ============================================================================
CREATE OR REPLACE PROCEDURE sim.fx_rates(p_from date, p_to date) LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO cage.fx_rate (rate_date, currency_code, base_rate, buy_rate, sell_rate)
    SELECT d, currency_code, b, round(b * 0.9825, 4), round(b * 1.0175, 4)
      FROM (SELECT d::date AS d, c.currency_code, round((COALESCE(last.base_rate, c.base) * exp(sum(0.0032 * sim.z(((d::date - DATE '2020-01-01') * 10 + c.idx)::bigint, 11)) OVER (PARTITION BY c.idx ORDER BY d)))::numeric, 4) AS b
              FROM generate_series(p_from, p_to, interval '1 day') d
              CROSS JOIN (VALUES ('USD', 1385.0, 1), ('JPY', 9.25, 2), ('CNY', 192.0, 3), ('HKD', 177.0, 4), ('TWD', 43.5, 5), ('EUR', 1570.0, 6)) c(currency_code, base, idx)
              LEFT JOIN cage.fx_rate last ON last.rate_date = p_from - 1 AND last.currency_code = c.currency_code) x
    ON CONFLICT DO NOTHING;
END $$;

-- 확인 기한이 지난 고객이 기준 금액 이상을 거래하려 하면 그 자리에서 다시 확인한다. 사이트의 케이지 화면은 확인을 마칠 때까지 거래를 막는다
CREATE OR REPLACE PROCEDURE sim.renew_kyc(p_from date, p_to date) LANGUAGE sql AS $$
    WITH due AS (
        SELECT DISTINCT ON (x.customer_id) x.customer_id, x.d, x.property_code, c.risk_grade, (x.d + make_interval(months => CASE c.risk_grade WHEN '03' THEN 12 WHEN '02' THEN 24 ELSE 36 END))::date AS next_date
          FROM (SELECT customer_id, business_date AS d, property_code FROM cage.cage_transaction WHERE business_date BETWEEN p_from AND p_to AND kyc_checked_yn = 'Y'
                UNION ALL SELECT customer_id, business_date, property_code FROM casino.play_session WHERE business_date BETWEEN p_from AND p_to AND table_id IS NOT NULL AND cash_in >= (SELECT common.fn_param('KYC_CHIP_AMOUNT'))) x
          JOIN customer.customer c USING (customer_id) WHERE c.next_kyc_date < x.d ORDER BY x.customer_id, x.d
    ), renewed AS (
        UPDATE customer.customer c SET next_kyc_date = due.next_date, updated_at = now() FROM due WHERE c.customer_id = due.customer_id RETURNING c.customer_id
    )
    INSERT INTO compliance.kyc_review (customer_id, review_type, reviewed_date, next_review_date, risk_grade, fund_source, reviewed_by)
    SELECT customer_id, CASE WHEN risk_grade = '03' THEN '02' ELSE '01' END, d, next_date, risk_grade, CASE WHEN risk_grade = '03' THEN '사업소득' END, sim.staff('COMPLIANCE', property_code, customer_id) FROM due JOIN renewed USING (customer_id) ORDER BY d, customer_id;
$$;

CREATE OR REPLACE PROCEDURE sim.casino_play(p_from date, p_to date, p_h_lo int DEFAULT 0, p_h_hi int DEFAULT 24, p_property text DEFAULT NULL) LANGUAGE plpgsql AS $$
DECLARE v_sf numeric := (SELECT sf FROM sim.setting); v_one boolean := p_from = p_to;
BEGIN
    DROP TABLE IF EXISTS _pool, _day, _v, _late, _tp, _ts, _ms, _tix;
    CREATE TEMP TABLE _pool ON COMMIT DROP AS
    SELECT d::date AS d, t.tier, (SELECT max(rn) FROM sim.player_pool p WHERE p.tier = t.tier AND p.registered_date <= d) AS m FROM generate_series(p_from, p_to, interval '1 day') d CROSS JOIN sim.tier_cfg t;
    CREATE TEMP TABLE _day ON COMMIT DROP AS
    SELECT c.calendar_date AS d, p.property_code, p.pidx, p.money, b.base,
           GREATEST(3, round(p.visitors * v_sf * c.demand_index * (1 + 0.10 * (c.calendar_date - DATE '2025-01-01') / 730.0) * (0.93 + 0.14 * sim.u(b.base, 1))::numeric))::int AS n
      FROM common.calendar c CROSS JOIN sim.property_cfg p CROSS JOIN LATERAL (SELECT (to_char(c.calendar_date, 'YYMMDD')::bigint * 10 + p.pidx) * 100000 AS base) b
     WHERE c.calendar_date BETWEEN p_from AND p_to AND (p_property IS NULL OR p.property_code = p_property);

    -- 입장: 번호는 연월일 + 사업장 + 순번. 하루에 두 번 온 고객은 첫 입장만 남긴다. fin 은 정산까지 마치는 시각(06시부터 센 분)이다
    CREATE TEMP TABLE _v ON COMMIT DROP AS
    SELECT DISTINCT ON (x.d, pp.customer_id) x.k AS aid, x.d, x.property_code, x.pidx, x.money, pp.customer_id, x.tier, c.nationality_code, c.resident_type,
           (x.d + interval '6 hours' + make_interval(mins => w.arr))::timestamptz AS admitted_at, w.stay_min, w.arr + GREATEST(w.stay_min + 20, 105) AS fin,
           CASE WHEN sim.u(x.k, 8) < 0.68 THEN 'T' WHEN sim.u(x.k, 8) < 0.88 THEN 'M' ELSE 'B' END AS kind
      FROM (SELECT d.*, d.base + i AS k, sim.arrival_hour(sim.u(d.base + i, 5)) AS h, 1 + width_bucket(sim.u(d.base + i, 2), ARRAY[0.62,0.84,0.94,0.985]::float8[]) AS tier FROM _day d CROSS JOIN LATERAL generate_series(1, d.n) i) x
      -- 머신을 하고 테이블로 옮기는 손님(kind B)은 적어도 140분 머문다
      CROSS JOIN LATERAL (SELECT x.h * 60 + (sim.u(x.k, 6) * 60)::int AS arr, GREATEST((70 + 330 * power(sim.u(x.k, 7), 1.2) + 25 * x.tier)::int, CASE WHEN sim.u(x.k, 8) >= 0.88 THEN 140 ELSE 0 END) AS stay_min) w
      JOIN _pool q ON q.d = x.d AND q.tier = x.tier
      JOIN sim.player_pool pp ON pp.tier = x.tier AND pp.rn = 1 + floor(sim.u(x.k, 3) * q.m)::int
      JOIN customer.customer c ON c.customer_id = pp.customer_id
     WHERE x.h < p_h_hi AND (p_h_lo = 0 OR w.arr + GREATEST(w.stay_min + 20, 105) >= p_h_lo * 60) AND c.customer_status = '01'
       AND NOT (v_one AND EXISTS (SELECT 1 FROM casino.admission a WHERE a.business_date = p_from AND a.customer_id = pp.customer_id AND (a.admission_id <> x.k OR a.left_at IS NOT NULL)))
       AND NOT (v_one AND EXISTS (SELECT 1 FROM customer.exclusion e WHERE e.customer_id = pp.customer_id AND e.exclusion_status = '01' AND e.start_date <= p_from AND COALESCE(e.end_date, DATE 'infinity') >= p_from))
       AND NOT (v_one AND EXISTS (SELECT 1 FROM casino.casino_day z WHERE z.property_code = x.property_code AND z.business_date = p_from AND z.close_status = '03'))
     ORDER BY x.d, pp.customer_id, x.k;
    CREATE INDEX ON _v (aid);
    ANALYZE _v;
    INSERT INTO casino.admission (admission_id, business_date, property_code, admitted_at, customer_id, nationality_code, document_type, decision, left_at, checked_by)
    SELECT aid, d, property_code, admitted_at, customer_id, nationality_code, CASE WHEN resident_type = '02' THEN '03' WHEN sim.u(aid, 9) < 0.93 THEN '01' ELSE '02' END, '01', CASE WHEN p_h_hi >= 24 OR fin < p_h_hi * 60 THEN admitted_at + make_interval(mins => stay_min) END, sim.nth(sp.users, aid / 100000 + aid % 3)
      FROM _v JOIN sim.staff_pool sp USING (property_code) WHERE sp.role_code = 'ENTRY' ORDER BY aid
    ON CONFLICT (admission_id, business_date) DO UPDATE SET left_at = EXCLUDED.left_at;
    IF p_h_hi < 24 THEN DELETE FROM _v WHERE fin >= p_h_hi * 60; END IF;
    -- 영업을 마칠 때까지 퇴장을 기록하지 않은 손님은 영업일이 바뀌는 오전 6시에 나간 것으로 본다
    IF v_one AND p_h_hi >= 24 THEN
        UPDATE casino.admission SET left_at = (p_from + interval '1 day 6 hours')::timestamptz WHERE business_date = p_from AND decision = '01' AND left_at IS NULL AND (p_property IS NULL OR property_code = p_property);
    END IF;

    -- 거절: 내국인, 신분 미확인, 미성년, 출입제한자, 종사원
    INSERT INTO casino.admission (admission_id, business_date, property_code, admitted_at, customer_id, nationality_code, document_type, decision, deny_reason, checked_by)
    SELECT k, d, property_code, (d + interval '6 hours' + make_interval(hours => h, mins => (sim.u(k, 6) * 60)::int))::timestamptz, CASE WHEN reason = '04' THEN ex.customer_id END,
           CASE reason WHEN '02' THEN 'KOR' WHEN '05' THEN 'KOR' WHEN '04' THEN ex.nationality_code ELSE sim.pick(ARRAY['CHN','JPN','TWN','VNM','THA','USA'], k, 13) END, CASE WHEN reason = '01' THEN NULL ELSE '01' END, '02',
           CASE WHEN reason = '04' AND ex.customer_id IS NULL THEN '01' ELSE reason END, sim.staff('ENTRY', property_code, k / 100000 + k % 3)
      FROM (SELECT d.d, d.property_code, d.base + 90000 + i AS k, sim.arrival_hour(sim.u(d.base + 90000 + i, 5)) AS h,
                   (ARRAY['02','01','03','04','05'])[1 + width_bucket(sim.u(d.base + 90000 + i, 12), ARRAY[0.46,0.76,0.90,0.97]::float8[])] AS reason
              FROM _day d CROSS JOIN LATERAL generate_series(1, floor(d.n * 0.009 + sim.u(d.base, 14))::int) i) x
      LEFT JOIN LATERAL (SELECT e.customer_id, c.nationality_code FROM customer.exclusion e JOIN customer.customer c USING (customer_id) WHERE x.reason = '04' AND e.start_date <= x.d AND COALESCE(e.end_date, DATE 'infinity') >= x.d AND e.registered_by <> 'KIOSK' ORDER BY hashint8extended(e.exclusion_id, x.k) LIMIT 1) ex ON true
     WHERE x.h >= p_h_lo AND x.h < p_h_hi AND NOT (v_one AND EXISTS (SELECT 1 FROM casino.casino_day z WHERE z.property_code = x.property_code AND z.business_date = p_from AND z.close_status = '03'));

    -- 앉을 수 있는 테이블. 하루만 돌릴 때는 이미 마감한 테이블을 뺀다
    CREATE TEMP TABLE _tp ON COMMIT DROP AS
    SELECT property_code, want_game, zone, table_id, row_number() OVER w AS rn, count(*) OVER (PARTITION BY property_code, want_game, zone) AS cnt
      FROM sim.table_pool t WHERE NOT (v_one AND EXISTS (SELECT 1 FROM casino.table_day d WHERE d.table_id = t.table_id AND d.business_date = p_from AND d.day_status <> '01')) WINDOW w AS (PARTITION BY property_code, want_game, zone ORDER BY table_id);

    -- 기한이 지나도록 갚지 않은 크레딧이 있는 고객. 끝내 갚지 않는 3% 는 settle_markers 와 같은 난수로 가린다. 이들에게는 더 내주지 않는다
    CREATE TEMP TABLE _late ON COMMIT DROP AS
    SELECT customer_id, min(due_date) AS due_date FROM (
        SELECT v.customer_id, v.d + 30 AS due_date FROM _v v WHERE v.tier >= 4 AND v.kind IN ('T','B') AND sim.u(v.aid, 22) < 0.30 AND sim.u(v.aid, 60) >= 0.62 AND sim.u(v.aid, 66) < 0.03
        UNION ALL SELECT m.customer_id, m.due_date FROM cage.marker m WHERE m.marker_status <> '02' AND (v_one OR sim.u(m.marker_id, 66) < 0.03)) x GROUP BY 1;

    -- 테이블 게임. 바꾼 칩스 가운데 평균 (1 - 기준홀드율) 만큼을 들고 나간다: 20% 는 모두 잃고, 나머지는 고르게 흩어진다
    CREATE TEMP TABLE _ts ON COMMIT DROP AS
    WITH plan AS (
        SELECT v.*, t.unit, 1 + (v.kind = 'T' AND sim.u(aid, 20) < 0.38)::int + (v.kind = 'T' AND sim.u(aid, 20) < 0.09)::int AS n, GREATEST(t.unit * 5, round((t.buy_in * v.money * exp(0.5 * sim.z(aid, 21) - 0.125))::numeric / t.unit) * t.unit) AS buy,
               CASE WHEN v.tier >= 4 AND sim.u(aid, 22) < 0.30 AND EXISTS (SELECT 1 FROM cage.credit_line l WHERE l.customer_id = v.customer_id AND l.line_status = '01')
                         AND NOT EXISTS (SELECT 1 FROM _late x WHERE x.customer_id = v.customer_id AND x.due_date < v.d) THEN 0.5 ELSE 0 END AS marker_share,
               CASE WHEN v.tier <= 3 AND v.d >= DATE '2025-03-10' AND sim.u(aid, 23) < 0.12 THEN 0.4 ELSE 0 END AS booth_share
          FROM _v v JOIN sim.tier_cfg t ON t.tier = v.tier WHERE v.kind IN ('T','B')
    ), amt AS (
        SELECT p.*, round(buy * marker_share / 1000000) * 1000000 AS marker, round(buy * booth_share::numeric / unit) * unit AS booth, s, aid * 10 + s AS sid
          FROM plan p CROSS JOIN LATERAL generate_series(1, p.n) s
    ), seat AS (
        SELECT a.*, CASE WHEN s = 1 THEN GREATEST(round(buy / n / unit) * unit - marker - booth, 0) ELSE round(buy / n / unit) * unit END AS cash, CASE WHEN s = 1 THEN marker + booth ELSE 0 END AS carried,
               CASE WHEN tier >= 4 THEN (ARRAY['BAC','BJ','ROU','POK'])[1 + width_bucket(sim.u(sid, 24), ARRAY[0.88,0.96,0.98]::float8[])] ELSE (ARRAY['BAC','BJ','ROU','SIC','POK'])[1 + width_bucket(sim.u(sid, 24), ARRAY[0.62,0.76,0.86,0.94]::float8[])] END AS game,
               CASE WHEN tier >= 4 AND sim.u(sid, 25) < 0.85 THEN '02' ELSE '01' END AS zone FROM amt a
    )
    SELECT s.aid, s.sid, s.s, s.d, s.property_code, s.pidx, s.customer_id, s.tier, s.admitted_at, s.stay_min, s.n, s.cash, s.carried, CASE WHEN s.s = 1 THEN s.marker ELSE 0 END AS marker, CASE WHEN s.s = 1 THEN s.booth ELSE 0 END AS booth, t.table_id, gt.game_code, gt.min_bet, gt.max_bet, g.house_edge,
           s.admitted_at + make_interval(mins => GREATEST(12 + ((s.s - 1) * (s.stay_min - 30) / s.n)::int, CASE WHEN s.kind = 'B' THEN 65 + 35 * (sim.u(s.aid, 40) < 0.42)::int ELSE 0 END)) AS started_at, s.admitted_at + make_interval(mins => 6 + (s.s * (s.stay_min - 30) / s.n)::int) AS ended_at,
           round(((s.cash + s.carried) * CASE WHEN sim.u(s.sid, 26) < 0.20 THEN 0 ELSE 0.2 + (2 * (1 - g.expected_hold) / 0.8 - 0.4) * sim.u(s.sid, 27) END)::numeric / 10000) * 10000 AS chips_out,
           GREATEST(round(((s.cash + s.carried) * g.expected_hold / g.house_edge * exp(0.3 * sim.z(s.sid, 28) - 0.045))::numeric, -4), 10000) AS turnover, g.decisions_per_hour
      FROM seat s JOIN (SELECT DISTINCT property_code, want_game, zone, cnt FROM _tp) c ON c.property_code = s.property_code AND c.want_game = s.game AND c.zone = s.zone
      JOIN _tp t ON t.property_code = s.property_code AND t.want_game = s.game AND t.zone = s.zone AND t.rn = 1 + floor(sim.u(s.sid, 29) * c.cnt)::int
      JOIN casino.gaming_table gt ON gt.table_id = t.table_id JOIN casino.game g ON g.game_code = gt.game_code;

    -- 머신 게임. 앞 머신에서 받은 티켓을 다음 머신에 넣기도 한다
    CREATE TEMP TABLE _ms ON COMMIT DROP AS
    WITH plan AS (
        SELECT v.*, t.machine_buy, 1 + (sim.u(aid, 40) < 0.42)::int AS n FROM _v v JOIN sim.tier_cfg t ON t.tier = v.tier WHERE v.kind IN ('M','B')
    ), seat AS (
        SELECT p.*, s, aid * 10 + 4 + s AS sid, GREATEST(10000, round((machine_buy * money * exp(0.5 * sim.z(aid * 10 + 4 + s, 41) - 0.125))::numeric, -4)) AS cash FROM plan p CROSS JOIN LATERAL generate_series(1, p.n) s
    ), pick AS (
        SELECT s.*, m.machine_id, m.game_code, m.theo_payout_rate, g.house_edge, 5 + 5 * sim.u(s.sid, 43) AS mult, f.drift
          FROM seat s JOIN (SELECT property_code, count(*) AS cnt FROM casino.gaming_machine WHERE machine_status = '01' GROUP BY 1) c USING (property_code)
          JOIN (SELECT x.*, row_number() OVER (PARTITION BY property_code ORDER BY machine_id) AS rn FROM casino.gaming_machine x WHERE machine_status = '01') m ON m.property_code = s.property_code AND m.rn = 1 + floor(sim.u(s.sid, 42) * c.cnt)::int
          JOIN casino.game g ON g.game_code = m.game_code LEFT JOIN sim.machine_drift f ON f.machine_id = m.machine_id
    ), first AS (
        SELECT p.*, round((cash * mult)::numeric, -3) AS coin_in FROM pick p WHERE s = 1
    ), first_out AS (
        SELECT f.*, 0::numeric AS ticket_in, sim.machine_left(sid, cash, mult, theo_payout_rate::float8 + COALESCE(drift, 0)) AS ticket_out FROM first f
    ), second AS (
        SELECT p.*, CASE WHEN o.ticket_out > 0 AND sim.u(p.sid, 44) < 0.5 THEN o.ticket_out ELSE 0 END AS ticket_in FROM pick p JOIN first_out o ON o.aid = p.aid WHERE p.s = 2
    )
    SELECT aid, sid, s, d, property_code, pidx, customer_id, tier, admitted_at, stay_min, n, machine_id, game_code, house_edge, cash, ticket_in, coin_in, ticket_out,
           CASE WHEN sim.u(sid, 45) < 0.0035 THEN round((3000000 + 9000000 * power(sim.u(sid, 46), 3))::numeric, -4) ELSE 0 END AS jackpot FROM first_out
    UNION ALL
    SELECT aid, sid, s, d, property_code, pidx, customer_id, tier, admitted_at, stay_min, n, machine_id, game_code, house_edge, cash, ticket_in, round(((cash + ticket_in) * mult)::numeric, -3), sim.machine_left(sid, cash + ticket_in, mult, theo_payout_rate::float8 + COALESCE(drift, 0)),
           CASE WHEN sim.u(sid, 45) < 0.0035 THEN round((3000000 + 9000000 * power(sim.u(sid, 46), 3))::numeric, -4) ELSE 0 END FROM second;

    INSERT INTO casino.play_session (session_id, business_date, property_code, admission_id, customer_id, game_code, table_id, machine_id, started_at, ended_at, avg_bet, turnover, cash_in, chips_in, chips_out, jackpot_amount, theo_win, point_earned)
    SELECT sid, d, property_code, aid, customer_id, game_code, table_id, NULL::int, started_at, ended_at, LEAST(GREATEST(round(turnover / GREATEST(decisions_per_hour * extract(epoch FROM ended_at - started_at) / 3600, 5), -3), min_bet), max_bet), turnover, cash, carried, chips_out, 0,
           round(turnover * house_edge), floor(turnover * house_edge * 0.05)::int FROM _ts
    UNION ALL
    SELECT sid, d, property_code, aid, customer_id, game_code, NULL, machine_id, admitted_at + make_interval(mins => 15 + (s - 1) * 35), admitted_at + make_interval(mins => 45 + (s - 1) * 35), round(coin_in / 300, -1), coin_in, cash, ticket_in, ticket_out, jackpot,
           round(coin_in * house_edge), floor(coin_in * house_edge * 0.05)::int FROM _ms
    ORDER BY 1;

    -- 티켓: 다음 머신에 넣거나, 무인교환기나 케이지에서 현금으로 바꾼다. 3% 는 잊고 간다
    CREATE TEMP TABLE _tix ON COMMIT DROP AS
    SELECT m.*, m.admitted_at + make_interval(mins => 45 + (m.s - 1) * 35) AS issued_at, n2.machine_id AS next_machine, CASE WHEN n2.sid IS NOT NULL THEN '03' WHEN sim.u(m.sid, 50) < 0.03 THEN NULL WHEN m.ticket_out <= 1000000 AND sim.u(m.sid, 51) < 0.6 THEN '02' ELSE '01' END AS redeem
      FROM _ms m LEFT JOIN _ms n2 ON n2.aid = m.aid AND n2.s = m.s + 1 AND n2.ticket_in > 0 WHERE m.ticket_out > 0;
    INSERT INTO tito.ticket (ticket_id, validation_no, property_code, machine_id, business_date, issued_at, session_id, customer_id, amount, valid_until, ticket_status, redeem_type, redeem_device_id, redeemed_at, redeemed_date)
    SELECT t.sid, tito.fn_validation_no(t.pidx, t.d, (t.sid * 1000003 + 104729) % 999999999989), t.property_code, t.machine_id, t.d, t.issued_at, t.sid, t.customer_id, t.ticket_out, t.d + 180, CASE WHEN redeem IS NULL THEN '01' ELSE '02' END, redeem,
           CASE redeem WHEN '03' THEN t.next_machine WHEN '02' THEN k.kiosk_id END, CASE WHEN redeem IS NOT NULL THEN t.issued_at + make_interval(mins => 4 + (sim.u(t.sid, 52) * 15)::int) END, CASE WHEN redeem IS NOT NULL THEN t.d END
      FROM _tix t LEFT JOIN LATERAL (SELECT kiosk_id FROM tito.kiosk k WHERE k.property_code = t.property_code ORDER BY hashint8extended(k.kiosk_id, t.sid) LIMIT 1) k ON true ORDER BY t.sid;
    INSERT INTO tito.ticket_event (event_at, ticket_id, validation_no, event_type, device_type, device_id, user_id, message)
    SELECT e.at, k.ticket_id, k.validation_no, e.ev, e.dev, e.dev_id, e.usr, NULL FROM _tix t JOIN tito.ticket k ON k.ticket_id = t.sid JOIN sim.staff_pool sp ON sp.role_code = 'CAGE' AND sp.property_code = k.property_code
     CROSS JOIN LATERAL (VALUES (k.issued_at, '01', '01', k.machine_id::bigint, NULL::text), (k.redeemed_at, CASE k.redeem_type WHEN '03' THEN '03' ELSE '02' END, CASE k.redeem_type WHEN '01' THEN '02' WHEN '02' THEN '03' ELSE '01' END, k.redeem_device_id, CASE k.redeem_type WHEN '01' THEN sim.nth(sp.users, k.ticket_id) WHEN '02' THEN 'KIOSK' END)) e(at, ev, dev, dev_id, usr)
     WHERE e.at IS NOT NULL ORDER BY 1, 2;

    -- 크레딧
    INSERT INTO cage.marker (marker_id, marker_no, customer_id, property_code, issued_date, amount, due_date, settled_amount, settled_date, marker_status, issued_by, approved_by)
    SELECT aid, 'MK' || property_code || aid, customer_id, property_code, d, marker, d + 30, CASE WHEN paid THEN marker ELSE 0 END, CASE WHEN paid THEN d END, CASE WHEN paid THEN '02' ELSE '01' END, sim.staff('CAGE', property_code, aid), sim.staff('CASINO_MANAGER', property_code, aid)
      FROM (SELECT t.*, sim.u(aid, 60) < 0.62 AS paid FROM _ts t WHERE marker > 0) x ORDER BY aid;

    -- 케이지 거래: 번호는 입장번호 × 100 + 순서
    INSERT INTO cage.cage_transaction (txn_id, business_date, property_code, txn_at, txn_type, customer_id, admission_id, currency_code, foreign_amount, fx_rate, usd_amount, cash_in, cash_out, chip_in, chip_out, reference_id, kyc_checked_yn, cashier_user_id)
    WITH need AS (
        SELECT v.aid, v.d, v.property_code, v.customer_id, v.tier, v.nationality_code, v.admitted_at, v.stay_min, COALESCE(t.cash, 0) + COALESCE(m.cash, 0) AS cash, COALESCE(t.marker, 0) AS marker, COALESCE(t.booth, 0) AS booth, COALESCE(t.chips, 0) AS chips
          FROM _v v LEFT JOIN (SELECT aid, sum(cash) + sum(booth) AS cash, sum(marker) AS marker, sum(booth) AS booth, sum(chips_out) AS chips FROM _ts GROUP BY 1) t USING (aid) LEFT JOIN (SELECT aid, sum(cash) AS cash FROM _ms GROUP BY 1) m USING (aid)
    ), fx AS (
        SELECT n.*, r.currency_code, r.base_rate, r.buy_rate, r.sell_rate, us.base_rate AS usd_rate, CASE r.currency_code WHEN 'JPY' THEN 1000 WHEN 'TWD' THEN 500 WHEN 'CNY' THEN 100 WHEN 'HKD' THEN 100 ELSE 50 END AS step
          FROM need n JOIN common.country c ON c.country_code = n.nationality_code
          JOIN cage.fx_rate r ON r.rate_date = n.d AND r.currency_code = CASE WHEN c.exchange_yn = 'Y' THEN c.currency_code ELSE 'USD' END JOIN cage.fx_rate us ON us.rate_date = n.d AND us.currency_code = 'USD'
    ), rows AS (
        SELECT aid * 100 + 1 AS id, f.*, '01' AS ty, amt.fa AS famt, f.buy_rate AS rate, 0::numeric AS ci, round(amt.fa * f.buy_rate, -3) AS co, 0::numeric AS chi, 0::numeric AS cho, NULL::bigint AS ref, 4 AS at_min
          FROM fx f CROSS JOIN LATERAL (SELECT round((f.cash * (0.7 + 0.3 * sim.u(aid, 61)))::numeric / f.buy_rate / f.step) * f.step AS fa) amt WHERE sim.u(aid, 62) < 0.72 AND amt.fa > 0
        UNION ALL SELECT aid * 100 + 2, f.*, '05', NULL, NULL, 0, 0, 0, marker, aid, 8 FROM fx f WHERE marker > 0
        UNION ALL SELECT aid * 100 + 3, f.*, '07', NULL, NULL, booth, 0, 0, booth, NULL, 9 FROM fx f WHERE booth > 0
        UNION ALL SELECT aid * 100 + 4, f.*, '03', NULL, NULL, 0, chips, chips, 0, NULL, stay_min - 12 FROM fx f WHERE chips > 0 AND sim.u(aid, 63) >= 0.003   -- 0.3% 는 칩스를 들고 나간다
        UNION ALL SELECT aid * 100 + 5, f.*, '06', NULL, NULL, marker, 0, 0, 0, aid, stay_min - 10 FROM fx f WHERE marker > 0 AND sim.u(aid, 60) < 0.62
        UNION ALL SELECT aid * 100 + 9, f.*, '02', amt.fa, f.sell_rate, round(amt.fa * f.sell_rate, -3), 0, 0, 0, NULL, stay_min - 5
          FROM fx f CROSS JOIN LATERAL (SELECT floor((chips * 0.8)::numeric / f.sell_rate / f.step) * f.step AS fa) amt WHERE chips >= 300000 AND marker = 0 AND sim.u(aid, 64) < 0.25 AND amt.fa > 0
    )
    SELECT id, d, property_code, admitted_at + make_interval(mins => at_min), ty, customer_id, aid, CASE WHEN famt IS NULL THEN 'KRW' ELSE currency_code END, famt, rate, round(famt * base_rate / usd_rate, 2), ci, co, chi, cho, ref,
           CASE WHEN GREATEST(chi, cho) >= 3000000 OR famt * base_rate / usd_rate >= 10000 THEN 'Y' ELSE 'N' END, sim.nth(sp.users, id) FROM rows JOIN sim.staff_pool sp USING (property_code) WHERE sp.role_code = 'CAGE'
    UNION ALL
    SELECT t.aid * 100 + 5 + t.s, t.d, t.property_code, k.redeemed_at, '04', t.customer_id, t.aid, 'KRW', NULL, NULL, NULL, 0, t.ticket_out, 0, 0, t.sid, 'N', CASE t.redeem WHEN '02' THEN 'KIOSK' ELSE sim.nth(sp.users, t.sid) END
      FROM _tix t JOIN tito.ticket k ON k.ticket_id = t.sid JOIN sim.staff_pool sp ON sp.role_code = 'CAGE' AND sp.property_code = t.property_code WHERE t.redeem IN ('01','02')
    UNION ALL
    SELECT aid * 100 + 10 + s, d, property_code, admitted_at + make_interval(mins => 70 + (s - 1) * 35), '08', customer_id, aid, 'KRW', NULL, NULL, NULL, 0, jackpot, 0, 0, sid, 'Y', sim.staff('CAGE', property_code, sid) FROM _ms WHERE jackpot > 0
    ORDER BY 1;
    INSERT INTO casino.jackpot (jackpot_id, property_code, machine_id, business_date, occurred_at, session_id, customer_id, amount, paid_at, paid_by, verified_by, jackpot_status)
    SELECT sid, property_code, machine_id, d, admitted_at + make_interval(mins => 45 + (s - 1) * 35), sid, customer_id, jackpot, admitted_at + make_interval(mins => 70 + (s - 1) * 35), sim.staff('CAGE', property_code, sid), sim.staff('CASINO_MANAGER', property_code, sid), '02' FROM _ms WHERE jackpot > 0 ORDER BY sid;

    -- 포인트: 입장마다 한 번 적립하고, 8% 는 그중 절반을 식음업장에서 쓴다
    INSERT INTO customer.point_ledger (business_date, customer_id, property_code, entry_type, point_amount, source_type, source_id, created_at)
    SELECT v.d, v.customer_id, v.property_code, e.ty, e.pt, 'ADMISSION', v.aid, v.admitted_at + make_interval(mins => v.stay_min)
      FROM _v v JOIN (SELECT admission_id, sum(point_earned) AS pt FROM casino.play_session WHERE business_date BETWEEN p_from AND p_to GROUP BY 1) s ON s.admission_id = v.aid
      CROSS JOIN LATERAL (VALUES ('01', s.pt::int), ('03', CASE WHEN s.pt >= 4000 AND sim.u(v.aid, 70) < 0.12 THEN -(floor(s.pt * 0.5 / 1000) * 1000)::int ELSE 0 END)) e(ty, pt) WHERE e.pt <> 0 ORDER BY v.aid, e.ty;
    INSERT INTO resort.facility_sale (sale_id, business_date, property_code, facility_id, sold_at, customer_id, guest_count, payment_method, net_amount, vat_amount)
    SELECT v.aid * 10 + 8, v.d, v.property_code, c.sales_facility, v.admitted_at + make_interval(mins => v.stay_min + 20), v.customer_id, 1, '04', round(-l.point_amount / 1.1), -l.point_amount - round(-l.point_amount / 1.1)
      FROM _v v JOIN customer.point_ledger l ON l.source_id = v.aid AND l.business_date = v.d AND l.entry_type = '03' AND l.business_date BETWEEN p_from AND p_to JOIN sim.property_cfg c ON c.property_code = v.property_code;
    UPDATE customer.membership m SET point_balance = m.point_balance + x.pt
      FROM (SELECT l.customer_id, sum(l.point_amount) AS pt FROM customer.point_ledger l JOIN _v v ON v.aid = l.source_id AND v.d = l.business_date WHERE l.business_date BETWEEN p_from AND p_to GROUP BY 1) x WHERE m.customer_id = x.customer_id;

    -- 식음·교통 콤프: 골드 이상
    INSERT INTO customer.comp (comp_id, comp_no, customer_id, property_code, comp_type, issued_date, amount, theo_basis, issued_by, approved_by, comp_status, used_date)
    SELECT aid, 'CP' || aid, customer_id, property_code, ty, d, amt, basis, sim.staff('HOST', property_code, aid), CASE WHEN amt > 500000 THEN sim.staff('CASINO_MANAGER', property_code, aid) END, '02', d
      FROM (SELECT v.*, CASE WHEN sim.u(aid, 72) < 0.72 THEN '02' WHEN sim.u(aid, 72) < 0.90 THEN '03' ELSE '04' END AS ty, round(((40000 + 60000 * v.tier) * (0.6 + 0.9 * sim.u(aid, 73)))::numeric, -4) AS amt, h.basis
              FROM _v v JOIN sim.tier_cfg t ON t.tier = v.tier
              JOIN (SELECT customer_id, d, sum(theo) OVER (PARTITION BY customer_id ORDER BY d RANGE BETWEEN interval '90 days' PRECEDING AND CURRENT ROW) AS basis
                      FROM (SELECT customer_id, business_date AS d, sum(theo_win) AS theo FROM casino.play_session WHERE business_date BETWEEN p_from - 90 AND p_to AND customer_id IN (SELECT customer_id FROM _v WHERE tier >= 3) GROUP BY 1, 2) q) h ON h.customer_id = v.customer_id AND h.d = v.d
             WHERE v.tier >= 3 AND sim.u(aid, 71) < t.comp_rate) x ORDER BY aid;
    INSERT INTO resort.facility_sale (sale_id, business_date, property_code, facility_id, sold_at, customer_id, guest_count, payment_method, net_amount, vat_amount)
    SELECT v.aid * 10 + 9, v.d, v.property_code, c.sales_facility, v.admitted_at + make_interval(mins => v.stay_min + 10), v.customer_id, 2, '05', round(k.amount / 1.1), k.amount - round(k.amount / 1.1)
      FROM _v v JOIN customer.comp k ON k.comp_id = v.aid AND k.comp_type = '02' JOIN sim.property_cfg c ON c.property_code = v.property_code;
    CALL sim.renew_kyc(p_from, p_to);
END $$;
COMMENT ON PROCEDURE sim.casino_play(date, date, int, int, text) IS '카지노 영업 시뮬레이션(입장, 게임, 티켓, 케이지, 포인트, 콤프)';

-- 시뮬레이터가 만든 콤프의 근거와 승인자. 사이트와 같은 규칙이다: 90일 이론매출 × 등급 콤프율에서 이미 준 콤프를 뺀 금액이나 호스트 한도를 넘으면 카지노 총괄이 승인한다.
-- 사이트에서 발급한 콤프(번호에 - 가 있다)는 건드리지 않는다
CREATE OR REPLACE PROCEDURE sim.approve_comps(p_from date, p_to date) LANGUAGE sql AS $$
    WITH event AS (
        SELECT customer_id, business_date AS d, sum(theo_win) AS theo, NULL::bigint AS comp_id, 0::numeric AS amount FROM casino.play_session
         WHERE business_date > p_from - 90 AND business_date <= p_to AND customer_id IN (SELECT customer_id FROM customer.comp WHERE issued_date BETWEEN p_from AND p_to) GROUP BY 1, 2
        UNION ALL SELECT customer_id, issued_date, 0, comp_id, amount FROM customer.comp WHERE issued_date > p_from - 90 AND issued_date <= p_to AND comp_status <> '03'
    ), room AS (
        SELECT customer_id, comp_id, d, sum(theo) OVER w AS theo_90, sum(amount) OVER w - sum(amount) OVER (PARTITION BY customer_id, d ORDER BY comp_id ROWS BETWEEN CURRENT ROW AND UNBOUNDED FOLLOWING) AS given
          FROM event WINDOW w AS (PARTITION BY customer_id ORDER BY d RANGE BETWEEN interval '89 days' PRECEDING AND CURRENT ROW)
    )
    UPDATE customer.comp c SET theo_basis = r.theo_90,
           approved_by = CASE WHEN c.approved_by IS NULL AND (c.amount > h.host_limit OR c.amount > r.theo_90 * t.comp_rate - r.given) THEN sim.staff('CASINO_MANAGER', c.property_code, c.comp_id) ELSE c.approved_by END
      FROM (SELECT common.fn_param('COMP_HOST_LIMIT') AS host_limit) h CROSS JOIN room r JOIN customer.membership m USING (customer_id) JOIN customer.tier t USING (tier_code)
     WHERE c.comp_id = r.comp_id AND r.d BETWEEN p_from AND p_to AND c.comp_no NOT LIKE '%-%';
$$;

-- 머신에 남은 크레딧(발권 금액). 투입액 × 회전수 × (1 - 배당률) 만큼 잃는 것이 평균이고 35% 는 모두 잃는다
CREATE OR REPLACE FUNCTION sim.machine_left(k bigint, stake numeric, mult float8, payout float8) RETURNS numeric LANGUAGE sql IMMUTABLE PARALLEL SAFE AS $$
    SELECT CASE WHEN sim.u(k, 47) < 0.35 THEN 0 ELSE round((stake * (GREATEST(LEAST(0.1, m), 0) + GREATEST(2 * m - 0.2, 0) * sim.u(k, 48)))::numeric, -3) END FROM (SELECT (1 - mult * (1 - payout / 100)) / 0.65 AS m) x
$$;

-- 상환하지 않은 크레딧: 3~24일 뒤 현금으로 갚는다. 3% 는 기한을 넘긴다
CREATE OR REPLACE PROCEDURE sim.settle_markers(p_from date, p_to date) LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO cage.cage_transaction (txn_id, business_date, property_code, txn_at, txn_type, customer_id, cash_in, reference_id, kyc_checked_yn, cashier_user_id)
    SELECT m.marker_id * 100 + 50, x.d, m.property_code, (x.d + interval '10 hours' + make_interval(mins => (sim.u(m.marker_id, 67) * 280)::int))::timestamptz, '06', m.customer_id, m.amount, m.marker_id, 'Y', sim.staff('CAGE', m.property_code, m.marker_id)
      FROM cage.marker m CROSS JOIN LATERAL (SELECT m.issued_date + 3 + floor(sim.u(m.marker_id, 65) * 22)::int AS d) x
     WHERE m.marker_status = '01' AND x.d BETWEEN p_from AND p_to AND sim.u(m.marker_id, 66) >= 0.03 ORDER BY x.d, m.marker_id;
    UPDATE cage.marker m SET settled_amount = amount, settled_date = t.business_date, marker_status = '02' FROM cage.cage_transaction t
     WHERE t.business_date BETWEEN p_from AND p_to AND t.txn_type = '06' AND t.reference_id = m.marker_id AND m.marker_status = '01';
    UPDATE cage.marker SET marker_status = '03' WHERE marker_status = '01' AND due_date < p_to;
    CALL sim.renew_kyc(p_from, p_to);
END $$;

-- 유효기간이 지난 티켓
CREATE OR REPLACE PROCEDURE sim.expire_tickets(p_from date, p_to date) LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO tito.ticket_event (event_at, ticket_id, validation_no, event_type, device_type, user_id, message)
    SELECT (valid_until + 1)::timestamptz, ticket_id, validation_no, '04', '04', 'SYSTEM', '유효기간 경과' FROM tito.ticket WHERE ticket_status = '01' AND valid_until + 1 BETWEEN p_from AND p_to ORDER BY 1, 2;
    UPDATE tito.ticket SET ticket_status = '03' WHERE ticket_status = '01' AND valid_until + 1 BETWEEN p_from AND p_to;
END $$;

-- ============================================================================
-- 3. 카지노 마감: 사람이 입력할 값을 대신 채운다. 이미 입력한 테이블은 건드리지 않는다
-- ============================================================================
CREATE OR REPLACE PROCEDURE sim.count_casino(p_from date, p_to date, p_property text DEFAULT NULL) LANGUAGE plpgsql AS $$
BEGIN
    DROP TABLE IF EXISTS _tray;
    -- 칩스 트레이: 현금을 받고 칩스를 내준 만큼 줄고, 카지노가 딴 만큼 는다. 기준보유액 아래로 내려가면 단위 금액으로 채운다
    CREATE TEMP TABLE _tray ON COMMIT DROP AS
    WITH play AS (SELECT table_id, business_date AS d, sum(cash_in) AS dropped, sum(casino_win) AS win FROM casino.play_session WHERE business_date BETWEEN p_from AND p_to AND table_id IS NOT NULL GROUP BY 1, 2),
    slip AS (SELECT table_id, business_date AS d, sum(CASE slip_type WHEN '01' THEN amount ELSE -amount END) AS net FROM casino.chip_slip WHERE business_date BETWEEN p_from AND p_to AND slip_status = '01' GROUP BY 1, 2),
    base AS (
        SELECT t.table_id, t.property_code, x::date AS d, t.standard_float AS std, CASE t.zone_code WHEN '02' THEN 50000000 ELSE 10000000 END::numeric AS unit, COALESCE(p.dropped, 0) AS dropped, COALESCE(p.win, 0) AS win, COALESCE(s.net, 0) AS manual, COALESCE(y.closing_amount, t.standard_float) AS first_open, COALESCE(td.day_status, '01') AS st
          FROM casino.gaming_table t CROSS JOIN generate_series(p_from, p_to, interval '1 day') x LEFT JOIN play p ON p.table_id = t.table_id AND p.d = x LEFT JOIN slip s ON s.table_id = t.table_id AND s.d = x
          LEFT JOIN casino.table_day y ON y.table_id = t.table_id AND y.business_date = p_from - 1 LEFT JOIN casino.table_day td ON td.table_id = t.table_id AND td.business_date = x
         WHERE t.table_status <> '03' AND (p_property IS NULL OR t.property_code = p_property)
    ), run AS (SELECT b.*, first_open + sum(manual + win - dropped) OVER w AS bare FROM base b WHERE st = '01' WINDOW w AS (PARTITION BY table_id ORDER BY d)),
    fill AS (SELECT r.*, ceil((std - bare) / unit) * unit AS total_fill FROM run r)
    SELECT f.*, bare + total_fill AS closing, total_fill - COALESCE(lag(total_fill) OVER w, 0) AS slip_net, COALESCE(lag(bare + total_fill) OVER w, first_open) AS opening,
           (table_id::bigint * 100000 + (d - DATE '2020-01-01')) AS k FROM fill f WINDOW w AS (PARTITION BY table_id ORDER BY d);
    ANALYZE _tray;

    INSERT INTO casino.chip_slip (slip_no, business_date, property_code, table_id, slip_type, amount, issued_at, dealer_name, supervisor_user_id, cage_user_id)
    SELECT CASE WHEN slip_net > 0 THEN 'F' ELSE 'R' END || x.property_code || to_char(d, 'YYMMDD') || '-' || lpad((COALESCE(e.cnt, 0) + row_number() OVER (PARTITION BY x.property_code, d ORDER BY at, table_id, part))::text, 4, '0'),
           d, x.property_code, table_id, CASE WHEN slip_net > 0 THEN '01' ELSE '02' END, amt, at, sim.kname(k + part, 'M'), sim.staff('PIT', x.property_code, k + part), sim.staff('CAGE', x.property_code, k + part)
      FROM (SELECT t.*, part, CASE part WHEN 1 THEN half ELSE abs(slip_net) - half END AS amt, (d + interval '13 hours' + make_interval(mins => ((part - 1) * 300 + sim.u(k + part, 80) * 290)::int))::timestamptz AS at
              FROM (SELECT q.*, CASE WHEN abs(slip_net) >= 6 * unit THEN ceil(abs(slip_net) / unit / 2) * unit ELSE abs(slip_net) END AS half FROM _tray q WHERE slip_net <> 0) t CROSS JOIN generate_series(1, 2) part) x
      LEFT JOIN (SELECT property_code, business_date, count(*) AS cnt FROM casino.chip_slip WHERE business_date BETWEEN p_from AND p_to GROUP BY 1, 2) e ON e.property_code = x.property_code AND e.business_date = x.d
     WHERE amt > 0 ORDER BY d, x.property_code, at;

    -- 드롭 계수: 666번에 한 번쯤 세는 사람이 틀린다
    INSERT INTO casino.table_day AS td (table_id, business_date, property_code, opening_amount, closing_amount, drop_amount, rated_drop, day_status, closed_at, closed_by)
    SELECT table_id, d, property_code, opening, closing, dropped + diff, dropped, '03', (d + interval '1 day 5 hours 30 minutes')::timestamptz, sim.staff('PIT', property_code, k)
      FROM (SELECT t.*, CASE WHEN dropped >= 1000000 AND sim.u(k, 81) < 0.0015 THEN (ARRAY[-100000,-50000,50000,100000,-200000])[1 + floor(sim.u(k, 82) * 5)::int] ELSE 0 END AS diff FROM _tray t) x
    ON CONFLICT (table_id, business_date) DO UPDATE SET closing_amount = EXCLUDED.closing_amount, drop_amount = EXCLUDED.drop_amount, rated_drop = EXCLUDED.rated_drop, day_status = '03', closed_at = EXCLUDED.closed_at, closed_by = EXCLUDED.closed_by;
    IF p_from < p_to THEN ANALYZE casino.table_day; ANALYZE casino.chip_slip; END IF;   -- 여러 날을 한 번에 넣으면 통계가 없어 느린 계획이 나온다
    INSERT INTO casino.table_day_chip (table_id, business_date, chip_code, quantity, amount) SELECT t.table_id, t.d, c.chip_code, c.quantity, c.amount FROM _tray t CROSS JOIN LATERAL casino.fn_split_chips(t.closing) c WHERE c.quantity > 0 ON CONFLICT DO NOTHING;
    -- 화면에서 칩스만 마감해 둔 테이블은 드롭을 채운다
    UPDATE casino.table_day t SET drop_amount = COALESCE(t.drop_amount, x.cash), rated_drop = x.cash, day_status = '03'
      FROM (SELECT td.table_id, td.business_date, COALESCE(sum(s.cash_in), 0) AS cash FROM casino.table_day td LEFT JOIN casino.play_session s ON s.table_id = td.table_id AND s.business_date = td.business_date
             WHERE td.business_date BETWEEN p_from AND p_to AND td.day_status = '02' GROUP BY 1, 2) x WHERE t.table_id = x.table_id AND t.business_date = x.business_date AND (p_property IS NULL OR t.property_code = p_property);
    PERFORM casino.fn_refresh_table_day(p_from, p_to, p_property);

    PERFORM casino.fn_receive_meters(p_from, p_to, p_property);
    IF p_from < p_to THEN ANALYZE casino.machine_day; END IF;
    UPDATE casino.machine_day SET counted_cash = bill_in + CASE WHEN bill_in > 0 AND sim.u(machine_id::bigint * 100000 + (business_date - DATE '2020-01-01'), 83) < 0.0006 THEN -10000 ELSE 0 END, day_status = '03'
     WHERE business_date BETWEEN p_from AND p_to AND day_status = '01' AND (p_property IS NULL OR property_code = p_property);

    -- 계수: 계산, 집계표, 감독은 계산실 직원 세 명, 분리 열쇠는 카지노 총괄
    INSERT INTO casino.count_session (property_code, business_date, count_type, started_at, ended_at, counter_user_id, recorder_user_id, supervisor_user_id, removal_key_user_id, expected_amount, counted_amount, count_status)
    SELECT property_code, d, ty, (d + interval '1 day 6 hours 10 minutes' + CASE ty WHEN '02' THEN interval '1 hour' ELSE interval '0' END)::timestamptz, (d + interval '1 day 7 hours' + CASE ty WHEN '02' THEN interval '40 minutes' ELSE interval '0' END)::timestamptz,
           sim.staff('COUNT', property_code, d - DATE '2020-01-01', 0), sim.staff('COUNT', property_code, d - DATE '2020-01-01', 1), sim.staff('COUNT', property_code, d - DATE '2020-01-01', 2), sim.staff('CASINO_MANAGER', property_code, d - DATE '2020-01-01'), expected, counted, '02'
      FROM (SELECT property_code, business_date AS d, '01' AS ty, sum(rated_drop) AS expected, sum(drop_amount) AS counted FROM casino.table_day WHERE business_date BETWEEN p_from AND p_to GROUP BY 1, 2
            UNION ALL SELECT property_code, business_date, '02', sum(bill_in), sum(counted_cash) FROM casino.machine_day WHERE business_date BETWEEN p_from AND p_to GROUP BY 1, 2) x WHERE p_property IS NULL OR property_code = p_property ORDER BY d, property_code, ty
    ON CONFLICT (property_code, business_date, count_type) DO NOTHING;
    IF p_from < p_to THEN ANALYZE casino.count_session; END IF;
    INSERT INTO casino.count_line (count_id, line_no, table_id, machine_id, expected_amount, counted_amount)
    SELECT c.count_id, row_number() OVER (PARTITION BY c.count_id ORDER BY COALESCE(x.table_id, x.machine_id)), x.table_id, x.machine_id, x.expected, x.counted
      FROM casino.count_session c JOIN (SELECT property_code, business_date, '01' AS ty, table_id, NULL::int AS machine_id, rated_drop AS expected, drop_amount AS counted FROM casino.table_day WHERE business_date BETWEEN p_from AND p_to AND (rated_drop > 0 OR drop_amount > 0)
            UNION ALL SELECT property_code, business_date, '02', NULL, machine_id, bill_in, counted_cash FROM casino.machine_day WHERE business_date BETWEEN p_from AND p_to AND bill_in > 0) x ON x.property_code = c.property_code AND x.business_date = c.business_date AND x.ty = c.count_type
     WHERE c.business_date BETWEEN p_from AND p_to AND (p_property IS NULL OR c.property_code = p_property) AND NOT EXISTS (SELECT 1 FROM casino.count_line l WHERE l.count_id = c.count_id);

    -- 차이가 난 건은 사유를 적는다
    INSERT INTO casino.variance (property_code, business_date, variance_type, table_id, machine_id, expected_amount, actual_amount)
    SELECT c.property_code, c.business_date, c.count_type, l.table_id, l.machine_id, l.expected_amount, l.counted_amount FROM casino.count_line l JOIN casino.count_session c USING (count_id)
     WHERE c.business_date BETWEEN p_from AND p_to AND l.diff_amount <> 0 AND (p_property IS NULL OR c.property_code = p_property)
       AND NOT EXISTS (SELECT 1 FROM casino.variance v WHERE v.business_date = c.business_date AND v.variance_type = c.count_type AND v.table_id IS NOT DISTINCT FROM l.table_id AND v.machine_id IS NOT DISTINCT FROM l.machine_id) ORDER BY c.business_date, c.property_code;
    INSERT INTO casino.variance (property_code, business_date, variance_type, expected_amount, actual_amount)
    SELECT property_code, d, '03', 0, CASE WHEN sim.u(k, 85) < 0.5 THEN -1 ELSE 1 END * 10000 * (1 + floor(sim.u(k, 86) * 4)) FROM (SELECT p.property_code, x::date AS d, p.pidx * 100000 + (x::date - DATE '2020-01-01') AS k FROM sim.property_cfg p CROSS JOIN generate_series(p_from, p_to, interval '1 day') x) y
     WHERE sim.u(k, 84) < 0.008 AND (p_property IS NULL OR property_code = p_property) AND NOT EXISTS (SELECT 1 FROM cage.cage_day c WHERE c.property_code = y.property_code AND c.business_date = y.d AND c.day_status <> '01');
    UPDATE casino.variance v SET reason_code = CASE WHEN abs(diff_amount) >= 100000 THEN '09' WHEN variance_type = '02' THEN '04' ELSE (ARRAY['01','03'])[1 + v.variance_id % 2] END,
           explanation = CASE WHEN abs(diff_amount) >= 100000 THEN '재계수에서도 같은 차이. 서베일런스에 계수 영상 확인을 요청함' WHEN variance_type = '02' THEN '지폐 인식기가 한 장을 겹쳐 읽음' ELSE '1만원권과 5만원권을 섞어 분류함. 재계수로 확인' END,
           variance_status = CASE WHEN abs(diff_amount) >= 100000 THEN '03' ELSE '02' END, explained_by = sim.staff('CASINO_MANAGER', v.property_code, v.variance_id), explained_at = (v.business_date + interval '1 day 8 hours 20 minutes')::timestamptz
     WHERE v.business_date BETWEEN p_from AND p_to AND v.reason_code IS NULL AND (p_property IS NULL OR v.property_code = p_property);

    -- 케이지 실사
    IF p_from < p_to THEN ANALYZE casino.variance; END IF;
    PERFORM cage.fn_refresh_cage_day(p_from, p_to, p_property);
    UPDATE casino.variance v SET expected_amount = c.expected_cash, actual_amount = c.expected_cash + v.actual_amount FROM cage.cage_day c
     WHERE v.variance_type = '03' AND v.business_date BETWEEN p_from AND p_to AND v.expected_amount = 0 AND c.property_code = v.property_code AND c.business_date = v.business_date;
    UPDATE cage.cage_day c SET counted_cash = c.expected_cash + COALESCE(v.diff, 0), counted_chip = c.expected_chip, day_status = '02', counted_by = sim.staff('CAGE', c.property_code, c.business_date - DATE '2020-01-01'), verified_by = sim.staff('CASINO_MANAGER', c.property_code, c.business_date - DATE '2020-01-01'), counted_at = (c.business_date + interval '1 day 8 hours')::timestamptz
      FROM cage.cage_day k LEFT JOIN (SELECT property_code, business_date, sum(diff_amount) AS diff FROM casino.variance WHERE variance_type = '03' GROUP BY 1, 2) v USING (property_code, business_date)
     WHERE c.property_code = k.property_code AND c.business_date = k.business_date AND c.business_date BETWEEN p_from AND p_to AND c.day_status = '01' AND (p_property IS NULL OR c.property_code = p_property);
    INSERT INTO cage.cage_count (property_code, business_date, item_type, face_value, quantity, amount)
    SELECT c.property_code, c.business_date, '01', s.face_value, s.quantity, s.amount FROM cage.cage_day c CROSS JOIN LATERAL cage.fn_split_cash(c.counted_cash) s WHERE c.business_date BETWEEN p_from AND p_to AND s.quantity > 0 AND (p_property IS NULL OR c.property_code = p_property)
    UNION ALL
    SELECT c.property_code, c.business_date, '02', s.face_value, s.quantity, s.amount FROM cage.cage_day c CROSS JOIN LATERAL casino.fn_split_chips(c.counted_chip) s WHERE c.business_date BETWEEN p_from AND p_to AND s.quantity > 0 AND (p_property IS NULL OR c.property_code = p_property)
    ON CONFLICT DO NOTHING;
END $$;
COMMENT ON PROCEDURE sim.count_casino(date, date, text) IS '카지노 마감 입력을 대신한다(칩스전표, 마감칩스, 계수, 미터, 케이지 실사, 차이 사유)';

-- 새 영업일의 테이블과 케이지를 연다: 개시칩스는 전날 마감칩스 그대로다
CREATE OR REPLACE PROCEDURE sim.open_casino(p_date date) LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO casino.casino_day (property_code, business_date) SELECT property_code, p_date FROM resort.property ON CONFLICT DO NOTHING;
    INSERT INTO casino.table_day (table_id, business_date, property_code, opening_amount) SELECT t.table_id, p_date, t.property_code, COALESCE(y.closing_amount, t.standard_float)
      FROM casino.gaming_table t LEFT JOIN casino.table_day y ON y.table_id = t.table_id AND y.business_date = p_date - 1 WHERE t.table_status = '01' ON CONFLICT DO NOTHING;
    PERFORM cage.fn_refresh_cage_day(p_date, p_date);
END $$;

-- ============================================================================
-- 4. 호텔·부대업장: 예약 → 입실 → 이용 → 퇴실
-- ============================================================================
-- 도착일 하루의 예약을 목표 점유율까지 채운다. 먼 날짜일수록 덜 찬다(p_fill). p_today 는 모두 오늘 받은 예약으로 남긴다
-- 홈페이지에 가입한 고객인지. 가입 기록은 맨 뒤에 만들지만 누가 가입하는지는 고객번호로 정해져 있다
CREATE OR REPLACE FUNCTION sim.is_online(p_customer bigint) RETURNS boolean LANGUAGE sql IMMUTABLE PARALLEL SAFE AS $$ SELECT sim.u(p_customer, 310) < 0.28 $$;

CREATE OR REPLACE PROCEDURE sim.hotel_book(p_date date, p_fill float8 DEFAULT 1, p_today boolean DEFAULT false) LANGUAGE plpgsql AS $$
DECLARE v_now date := LEAST(p_date, common.fn_business_date()); v_future boolean := p_date > common.fn_business_date() AND p_fill < 1;
BEGIN
    DROP TABLE IF EXISTS _slot;
    CREATE TEMP TABLE _slot ON COMMIT DROP AS
    WITH cap AS MATERIALIZED (
        SELECT t.room_type_id, t.property_code, cfg.pidx, cfg.casino_guest, (SELECT count(*) FROM hotel.room r WHERE r.room_type_id = t.room_type_id AND r.room_status <> '04') AS rooms,
               LEAST(GREATEST(cfg.occupancy * power(c.demand_index::float8, 0.85) * (0.94 + 0.12 * sim.u((p_date - DATE '2020-01-01')::bigint * 100 + t.room_type_id, 100)), 0.30), 0.97) * p_fill AS want,
               (SELECT count(*) FROM hotel.reservation v WHERE v.room_type_id = t.room_type_id AND v.reservation_status IN ('01','02') AND v.arrival_date <= p_date AND v.departure_date > p_date) AS booked,
               (SELECT count(*) FROM hotel.reservation v WHERE v.room_type_id = t.room_type_id AND v.reservation_status IN ('01','02') AND v.arrival_date <= p_date + 1 AND v.departure_date > p_date + 1) AS booked_next
          FROM hotel.room_type t JOIN sim.property_cfg cfg USING (property_code) JOIN common.calendar c ON c.calendar_date = p_date
    )
    SELECT c.*, i, (to_char(p_date, 'YYMMDD')::bigint * 100 + c.room_type_id) * 10000 + booked + i AS k, i <= need AS keep
      FROM (SELECT c.*, GREATEST(LEAST(round(rooms * want), rooms) - booked, 0)::int AS need FROM cap c) c CROSS JOIN LATERAL generate_series(1, need + CASE WHEN v_future THEN 0 ELSE round(need * 0.09)::int END) i;
    IF NOT EXISTS (SELECT 1 FROM _slot) THEN RETURN; END IF;

    WITH visitor AS (   -- 그날 카지노에 온 고객. 이미 묵고 있거나 곧 묵을 사람은 뺀다
        SELECT a.property_code, a.customer_id, m.joined_date AS reg, m.tier_code::int AS tier, row_number() OVER (PARTITION BY a.property_code ORDER BY hashint8extended(a.admission_id, 101)) AS rn
          FROM casino.admission a JOIN customer.membership m USING (customer_id) WHERE a.business_date = p_date AND a.decision = '01' AND p_fill >= 1
           AND NOT EXISTS (SELECT 1 FROM hotel.reservation r WHERE r.customer_id = a.customer_id AND r.reservation_status IN ('01','02') AND r.arrival_date < p_date + 6 AND r.departure_date > p_date)
    ), num AS (
        SELECT s.*, 1 + floor(sim.u(k, 105) * (SELECT max(rn) FROM sim.guest_pool WHERE registered_date <= p_date))::int AS pos, count(*) OVER (PARTITION BY property_code) AS slots, row_number() OVER (PARTITION BY property_code ORDER BY hashint8extended(k, 102)) AS rn, sim.u(k, 103) AS u_los, sim.u(k, 104) AS u_ch FROM _slot s
    ), who AS (   -- 한 사람이 겹치는 날짜에 두 번 예약하지 않게, 이미 예약이 있으면 목록에서 그다음 손님을 고른다
        SELECT DISTINCT ON (COALESCE(v.customer_id, g.customer_id)) n.*, v.customer_id AS casino_customer, v.tier, COALESCE(v.customer_id, g.customer_id) AS customer_id, COALESCE(v.reg, g.registered_date) AS reg
          FROM (SELECT num.*, row_number() OVER (PARTITION BY pos ORDER BY k) - 1 AS shift FROM num) n LEFT JOIN visitor v ON v.property_code = n.property_code AND v.rn = n.rn AND n.rn <= n.casino_guest * n.slots
          JOIN LATERAL (SELECT p.customer_id, p.registered_date FROM sim.guest_pool p WHERE p.rn >= n.pos + n.shift AND p.registered_date <= p_date
                           AND NOT EXISTS (SELECT 1 FROM hotel.reservation r WHERE r.customer_id = p.customer_id AND r.reservation_status IN ('01','02') AND r.arrival_date < p_date + 6 AND r.departure_date > p_date) ORDER BY p.rn LIMIT 1) g ON true
         ORDER BY COALESCE(v.customer_id, g.customer_id), n.k
    ), plan AS (
        SELECT w.*, CASE WHEN booked_next >= rooms * 0.93 OR (v_future AND i > rooms * 0.93 - booked_next) THEN 1 WHEN v_future THEN 1 + (u_los < 0.5)::int ELSE 1 + width_bucket(u_los, ARRAY[0.48,0.78,0.92,0.97]::float8[]) END AS nights,
               -- 홈페이지 예약은 온라인 회원만 한다
               CASE WHEN tier >= 3 AND sim.u(k, 106) < 0.6 THEN '05' WHEN sim.is_online(customer_id) THEN CASE WHEN u_ch < 0.75 THEN '01' ELSE '03' END WHEN u_ch < 0.11 THEN '02' WHEN u_ch < 0.70 THEN '03' WHEN u_ch < 0.89 THEN '04' ELSE CASE WHEN v_future OR NOT keep THEN '03' ELSE '06' END END AS channel
          FROM who w
    ), priced AS (
        SELECT p.*, CASE channel WHEN '01' THEN COALESCE(t.room_discount_rate, 0) WHEN '02' THEN COALESCE(t.room_discount_rate, 0) WHEN '04' THEN 0.12 ELSE 0 END AS discount, x.amt, row_number() OVER (PARTITION BY p.property_code ORDER BY k) AS seq
          FROM plan p LEFT JOIN customer.membership m ON m.customer_id = p.customer_id LEFT JOIN customer.tier t ON t.tier_code = m.tier_code
          CROSS JOIN LATERAL (SELECT sum(round(rate_amount * (1 - CASE channel WHEN '01' THEN COALESCE(t.room_discount_rate, 0) WHEN '02' THEN COALESCE(t.room_discount_rate, 0) WHEN '04' THEN 0.12 ELSE 0 END), -2)) AS amt
                                FROM hotel.rate_calendar r WHERE r.room_type_id = p.room_type_id AND r.stay_date >= p_date AND r.stay_date < p_date + p.nights) x
    ), comped AS (
        INSERT INTO customer.comp (comp_id, comp_no, customer_id, property_code, comp_type, issued_date, amount, theo_basis, issued_by, approved_by, comp_status, used_date)
        SELECT k, 'CP' || k, customer_id, property_code, '01', p_date, amt + round(amt * 0.1), round(amt * 1.1 / 0.2, -3), sim.staff('HOST', property_code, k), CASE WHEN amt * 1.1 > 500000 THEN sim.staff('CASINO_MANAGER', property_code, k) END, '02', p_date FROM priced WHERE channel = '05' AND keep RETURNING comp_id
    )
    INSERT INTO hotel.reservation (reservation_no, property_code, room_type_id, customer_id, arrival_date, departure_date, guest_count, channel_code, room_amount, discount_rate, comp_id, booked_at, reservation_status, cancelled_at, external_no)
    SELECT property_code || to_char(p_date, 'YYMMDD') || '-' || lpad((seq + (SELECT count(*) FROM hotel.reservation r WHERE r.property_code = p.property_code AND r.arrival_date = p_date))::text, 4, '0'),
           property_code, room_type_id, customer_id, p_date, p_date + nights, LEAST(1 + width_bucket(sim.u(k, 107), ARRAY[0.22,0.80,0.93]::float8[]), (SELECT t.max_guests FROM hotel.room_type t WHERE t.room_type_id = p.room_type_id)), channel, amt, discount, CASE WHEN channel = '05' AND keep THEN k END, b.at,
           CASE WHEN keep THEN '01' ELSE '04' END, CASE WHEN NOT keep THEN GREATEST(LEAST(b.at + (p_date - b.at) * 0.7, p_date::timestamptz), b.at + interval '40 minutes') END, CASE WHEN channel = '03' THEN 'OTA' || k END
      FROM priced p CROSS JOIN LATERAL (SELECT GREATEST((v_now - CASE WHEN p_today OR channel = '06' THEN 0 WHEN channel = '05' THEN 1 WHEN channel = '02' THEN (sim.u(k, 108) * 12)::int ELSE (sim.u(k, 108) * 45)::int END)::timestamptz + make_interval(mins => 540 + (sim.u(k, 109) * 300)::int), reg::timestamptz + interval '10 hours') AS at) b ORDER BY k;
END $$;

-- 입실: 도착 예정 가운데 일부를 빈 객실에 배정한다. 1.8% 는 나타나지 않는다. 일부만 돌리면(p_share) 오후 3시 전의 이른 입실이다
CREATE OR REPLACE PROCEDURE sim.hotel_arrive(p_date date, p_share float8 DEFAULT 1, p_property text DEFAULT NULL) LANGUAGE plpgsql AS $$
BEGIN
    WITH due AS (
        SELECT r.*, row_number() OVER (PARTITION BY room_type_id ORDER BY reservation_id) AS rn FROM hotel.reservation r
         WHERE arrival_date = p_date AND reservation_status = '01' AND sim.u(reservation_id, 110) >= 0.018 AND sim.u(reservation_id, 111) < p_share AND (p_property IS NULL OR property_code = p_property)
    ), free AS (
        SELECT m.room_id, m.room_type_id, row_number() OVER (PARTITION BY m.room_type_id ORDER BY (m.room_status = '01') DESC, hashint8extended(m.room_id, p_date - DATE '2020-01-01')) AS rn FROM hotel.room m
         WHERE m.room_status IN ('01','02') AND NOT EXISTS (SELECT 1 FROM hotel.stay s WHERE s.room_id = m.room_id AND s.stay_status = '01')
    ), stayed AS (
        INSERT INTO hotel.stay (reservation_id, property_code, room_id, customer_id, check_in_date, planned_departure_date, check_in_at, stay_status, checked_in_by)
        SELECT d.reservation_id, d.property_code, f.room_id, d.customer_id, p_date, d.departure_date, (p_date + CASE WHEN p_share < 1 THEN interval '11 hours' + make_interval(mins => (sim.u(d.reservation_id, 112) * 235)::int) ELSE interval '15 hours' + make_interval(mins => (sim.u(d.reservation_id, 112) * 420)::int) END)::timestamptz, '01', sim.staff('FRONT', d.property_code, d.reservation_id)
          FROM due d JOIN free f ON f.room_type_id = d.room_type_id AND f.rn = d.rn ORDER BY d.reservation_id RETURNING stay_id, reservation_id, property_code, customer_id, room_id
    ), acct AS (
        INSERT INTO hotel.folio (folio_no, reservation_id, stay_id, property_code, customer_id, opened_date, folio_status) SELECT 'F' || r.reservation_no, s.reservation_id, s.stay_id, s.property_code, s.customer_id, p_date, '01' FROM stayed s JOIN hotel.reservation r USING (reservation_id) RETURNING 1
    ), occupied AS (
        UPDATE hotel.room m SET room_status = '03', status_changed_at = (p_date + interval '15 hours')::timestamptz FROM stayed s WHERE m.room_id = s.room_id RETURNING 1
    )
    UPDATE hotel.reservation r SET reservation_status = '02' FROM stayed s WHERE r.reservation_id = s.reservation_id;
END $$;

-- 퇴실: 청구를 모두 결제하고 객실 정비를 맡긴다
CREATE OR REPLACE PROCEDURE sim.hotel_depart(p_date date, p_share float8 DEFAULT 1, p_property text DEFAULT NULL) LANGUAGE plpgsql AS $$
BEGIN
    WITH gone AS (
        UPDATE hotel.stay s SET stay_status = '02', check_out_date = p_date, check_out_at = (p_date + CASE WHEN sim.u(stay_id, 114) < 0.85 THEN interval '8 hours' + make_interval(mins => (sim.u(stay_id, 113) * 210)::int) ELSE interval '15 hours 10 minutes' + make_interval(mins => (sim.u(stay_id, 113) * 150)::int) END)::timestamptz, checked_out_by = sim.staff('FRONT', property_code, stay_id)
         WHERE s.stay_status = '01' AND s.planned_departure_date <= p_date AND sim.u(stay_id, 114) < p_share AND (p_property IS NULL OR s.property_code = p_property) RETURNING stay_id, reservation_id, room_id, property_code
    ), a AS (UPDATE hotel.reservation r SET reservation_status = '03' FROM gone g WHERE r.reservation_id = g.reservation_id RETURNING 1),
    b AS (UPDATE hotel.folio f SET folio_status = '02', closed_date = p_date FROM gone g WHERE f.stay_id = g.stay_id RETURNING 1),
    c AS (UPDATE hotel.room m SET room_status = '02', status_changed_at = (p_date + interval '11 hours')::timestamptz FROM gone g WHERE m.room_id = g.room_id RETURNING 1)
    INSERT INTO hotel.housekeeping_task (room_id, business_date, task_type, assignee_name, task_status) SELECT room_id, p_date, '01', sim.kname(stay_id, 'F'), '01' FROM gone ORDER BY stay_id;
END $$;

CREATE OR REPLACE PROCEDURE sim.clean_rooms(p_date date, p_share float8 DEFAULT 1, p_property text DEFAULT NULL) LANGUAGE plpgsql AS $$
BEGIN
    WITH done AS (UPDATE hotel.housekeeping_task SET task_status = '02', completed_at = (business_date + CASE WHEN sim.u(task_id, 116) < 0.70 THEN interval '11 hours 30 minutes' ELSE interval '15 hours 10 minutes' END + make_interval(mins => (sim.u(task_id, 115) * 200)::int))::timestamptz
                   WHERE task_type = '01' AND task_status = '01' AND business_date BETWEEN p_date - 3 AND p_date AND sim.u(task_id, 116) < p_share
                     AND (p_property IS NULL OR room_id IN (SELECT room_id FROM hotel.room WHERE property_code = p_property)) RETURNING room_id)
    UPDATE hotel.room m SET room_status = '01', status_changed_at = (p_date + interval '14 hours')::timestamptz FROM done WHERE m.room_id = done.room_id AND m.room_status = '02';
END $$;

-- 퇴실한 투숙객의 계정을 결제한다. 콤프 투숙은 객실료를 콤프로 정산하고 나머지만 카드로 낸다
CREATE OR REPLACE PROCEDURE sim.settle_folios(p_from date, p_to date, p_property text DEFAULT NULL) LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO hotel.folio_line (business_date, folio_id, property_code, line_type, description, net_amount, posted_at, posted_by)
    SELECT x.d, x.folio_id, x.property_code, v.ty, v.note, -v.amt, x.at, x.usr
      FROM (SELECT s.check_out_date AS d, f.folio_id, f.property_code, s.check_out_at AS at, s.checked_out_by AS usr, sum(l.amount) FILTER (WHERE l.line_type = '01' AND r.comp_id IS NOT NULL) AS comp, sum(l.amount) FILTER (WHERE l.line_type <> '01' OR r.comp_id IS NULL) AS rest
              FROM hotel.stay s JOIN hotel.folio f USING (stay_id) JOIN hotel.reservation r ON r.reservation_id = s.reservation_id JOIN hotel.folio_line l ON l.folio_id = f.folio_id AND l.business_date BETWEEN s.check_in_date AND s.check_out_date AND l.business_date BETWEEN p_from - 60 AND p_to
             WHERE s.check_out_date BETWEEN p_from AND p_to AND (p_property IS NULL OR s.property_code = p_property) AND NOT EXISTS (SELECT 1 FROM hotel.folio_line z WHERE z.folio_id = f.folio_id AND z.line_type > '10' AND z.business_date = s.check_out_date AND p_from = p_to) GROUP BY 1, 2, 3, 4, 5) x
      CROSS JOIN LATERAL (VALUES ('13', '콤프 정산', COALESCE(x.comp, 0)), (CASE WHEN sim.u(x.folio_id, 117) < 0.09 THEN '12' ELSE '11' END, CASE WHEN sim.u(x.folio_id, 117) < 0.09 THEN '현금 결제' ELSE '카드 결제' END, COALESCE(x.rest, 0))) v(ty, note, amt)
     WHERE v.amt <> 0 ORDER BY x.d, x.folio_id, v.ty;
END $$;

-- 부대업장 매출. 객실후불은 그날 밤 묵는 투숙객에게 붙인다
CREATE OR REPLACE PROCEDURE sim.facility_sales(p_from date, p_to date, p_property text DEFAULT NULL) LANGUAGE plpgsql AS $$
DECLARE v_sf float8 := (SELECT sf FROM sim.setting);
BEGIN
    DROP TABLE IF EXISTS _night;
    CREATE TEMP TABLE _night ON COMMIT DROP AS
    SELECT s.property_code, d::date AS d, f.folio_id, s.customer_id, row_number() OVER w AS rn, count(*) OVER (PARTITION BY s.property_code, d) AS cnt
      FROM hotel.stay s JOIN hotel.folio f USING (stay_id) CROSS JOIN LATERAL generate_series(GREATEST(s.check_in_date, p_from)::timestamp, LEAST(COALESCE(s.check_out_date - 1, p_to), p_to)::timestamp, interval '1 day') d
     WHERE s.check_in_date <= p_to AND COALESCE(s.check_out_date, DATE 'infinity') > p_from AND (p_property IS NULL OR s.property_code = p_property) WINDOW w AS (PARTITION BY s.property_code, d ORDER BY s.stay_id);
    INSERT INTO resort.facility_sale (sale_id, business_date, property_code, facility_id, sold_at, customer_id, guest_count, payment_method, net_amount, vat_amount, folio_id)
    -- 전표번호에 5,000,000 을 더해, 같은 날 카지노에서 만든 라운지 전표(사업장 1~4 로 시작)와 겹치지 않게 한다
    SELECT x.k + 5000000, x.d, x.property_code, x.facility_id, (x.d + make_interval(mins => CASE x.facility_type WHEN '03' THEN 1260 + (300 * x.u1)::int WHEN '04' THEN 600 + (480 * x.u1)::int ELSE 540 + (760 * x.u1)::int END))::timestamptz, n.customer_id, x.guests,
           CASE WHEN n.folio_id IS NOT NULL THEN '03' WHEN x.u2 < 0.90 THEN '01' ELSE '02' END, x.net, round(x.net * 0.1), n.folio_id
      FROM (SELECT f.facility_id, f.property_code, f.facility_type, c.calendar_date AS d, k, sim.u(k, 120) AS u1, sim.u(k, 121) AS u2, 1 + (sim.u(k, 122) * 3)::int AS guests, sim.u(k, 123) AS u3,
                   GREATEST(round((b.price * exp(0.45 * sim.z(k, 124) - 0.10) * CASE WHEN f.facility_type = '04' THEN GREATEST(v_sf, 0.05) ELSE 1 END)::numeric, -2), 5000) AS net
              FROM resort.facility f JOIN common.calendar c ON c.calendar_date BETWEEN p_from AND p_to AND (p_property IS NULL OR f.property_code = p_property)
              JOIN (VALUES ('01', 150.0, 78000.0), ('02', 130.0, 64000.0), ('03', 95.0, 135000.0), ('04', 2.0, 38000000.0), ('05', 46.0, 165000.0), ('06', 100.0, 52000.0)) b(ty, cnt, price) ON b.ty = f.facility_type
              CROSS JOIN LATERAL (SELECT CASE WHEN f.facility_type = '03' AND c.weekday_no NOT IN (5, 6) THEN 0 WHEN f.facility_type = '04' THEN CASE WHEN sim.u((c.calendar_date - DATE '2020-01-01')::bigint * 100 + f.facility_id, 125) < 0.42 THEN 2 ELSE 0 END
                                               ELSE GREATEST(2, round((b.cnt * v_sf * c.demand_index * CASE WHEN f.property_code IN ('SEL','CJU') THEN 0.4 ELSE 1 END)::numeric)) END::int AS cnt) q
              CROSS JOIN LATERAL generate_series(1, q.cnt) i CROSS JOIN LATERAL (SELECT (to_char(c.calendar_date, 'YYMMDD')::bigint * 100 + f.facility_id) * 100000 + i AS k) z) x
      LEFT JOIN (SELECT DISTINCT property_code, d, cnt FROM _night) c ON c.property_code = x.property_code AND c.d = x.d AND x.facility_type IN ('01','02') AND x.u3 < 0.16
      LEFT JOIN _night n ON n.property_code = x.property_code AND n.d = x.d AND n.rn = 1 + floor(sim.u(x.k, 126) * c.cnt)::int ORDER BY x.k;
    INSERT INTO hotel.folio_line (business_date, folio_id, property_code, line_type, description, net_amount, vat_amount, posted_at, posted_by, source_id)
    SELECT s.business_date, s.folio_id, s.property_code, CASE f.facility_type WHEN '01' THEN '02' ELSE '03' END, f.facility_name, s.net_amount, s.vat_amount, s.sold_at, 'SYSTEM', s.sale_id
      FROM resort.facility_sale s JOIN resort.facility f USING (facility_id) WHERE s.business_date BETWEEN p_from AND p_to AND s.payment_method = '03' AND (p_property IS NULL OR s.property_code = p_property)
       AND NOT (p_from = p_to AND EXISTS (SELECT 1 FROM hotel.folio_line l WHERE l.folio_id = s.folio_id AND l.business_date = s.business_date AND l.source_id = s.sale_id)) ORDER BY s.sold_at, s.sale_id;

    -- 메뉴별 판매량과 표준원가: 업장 매출을 메뉴 비중으로 나눈다
    INSERT INTO pricing.menu_sales_day (menu_id, business_date, quantity, sales_amount, cost_amount)
    SELECT m.menu_id, s.d, q.qty, q.qty * m.sale_price, round(q.qty * c.cost)
      FROM (SELECT facility_id, business_date AS d, sum(net_amount) AS net FROM resort.facility_sale WHERE business_date BETWEEN p_from AND p_to AND sale_status = '01' AND (p_property IS NULL OR property_code = p_property) GROUP BY 1, 2) s
      JOIN pricing.menu m USING (facility_id) JOIN (SELECT facility_id, sum(sales_weight) AS w FROM pricing.menu GROUP BY 1) t USING (facility_id)
      CROSS JOIN LATERAL (SELECT round(s.net * m.sales_weight / t.w / m.sale_price)::int AS qty) q
      JOIN sim.menu_cost c ON c.menu_id = m.menu_id AND s.d >= c.valid_from AND s.d < c.valid_to WHERE q.qty > 0 ON CONFLICT DO NOTHING;
END $$;
COMMENT ON PROCEDURE sim.facility_sales(date, date, text) IS '부대업장 매출과 객실후불, 메뉴별 판매량';

-- ============================================================================
-- 5. 직원 근무, 서베일런스, 외부 연동
-- ============================================================================
CREATE OR REPLACE PROCEDURE sim.work_days(p_from date, p_to date) LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO hr.work_schedule (employee_id, work_date, property_code, shift_code, clock_in_at, clock_out_at, regular_minutes, overtime_minutes, night_minutes, attendance_status)
    SELECT employee_id, d, property_code, sh, CASE WHEN st IN ('01','02') THEN start_at + make_interval(mins => CASE st WHEN '02' THEN 12 ELSE -12 + (10 * u2)::int END) END, CASE WHEN st IN ('01','02') THEN start_at + make_interval(mins => 540 + ot + (8 * u2)::int) END,
           CASE WHEN st = '03' THEN 0 ELSE 480 END, CASE WHEN st IN ('01','02') THEN ot ELSE 0 END, CASE WHEN st NOT IN ('01','02') THEN 0 WHEN sh = '03' THEN 420 WHEN sh = '02' THEN 60 + ot ELSE 0 END, st
      FROM (SELECT x.*, (d + make_interval(hours => (ARRAY[6,14,22,9])[sh::int]))::timestamptz AS start_at, CASE WHEN hard THEN 150 WHEN sim.u(k, 131) < 0.13 THEN 30 * (1 + (sim.u(k, 132) * 3)::int) ELSE 0 END AS ot, sim.u(k, 133) AS u2,
                   CASE WHEN hard THEN '01' WHEN sim.u(k, 134) < 0.028 THEN '04' WHEN sim.u(k, 134) < 0.0305 THEN '03' WHEN sim.u(k, 134) < 0.045 THEN '02' ELSE '01' END AS st
              FROM (SELECT e.employee_id, e.property_code, c.calendar_date AS d, e.employee_id * 100000 + (c.calendar_date - DATE '2020-01-01') AS k, o.monday IS NOT NULL AS hard,
                           CASE WHEN dp.segment_code = '04' THEN '04' WHEN e.job_title IN ('조리사','하우스키핑') THEN (ARRAY['01','02'])[1 + e.employee_id % 2] ELSE (ARRAY['01','02','03'])[1 + ((e.employee_id + extract(month FROM c.calendar_date)::int) % 3)::int] END AS sh
                      FROM hr.employee e JOIN hr.department dp USING (department_id) CROSS JOIN common.calendar c LEFT JOIN sim.overwork o ON o.employee_id = e.employee_id AND c.calendar_date >= o.monday AND c.calendar_date < o.monday + 7
                     WHERE c.calendar_date BETWEEN p_from AND p_to AND e.hired_date <= c.calendar_date AND COALESCE(e.left_date, DATE 'infinity') > c.calendar_date
                       AND CASE WHEN dp.segment_code = '04' THEN c.weekday_no <= 5 AND c.holiday_name IS NULL WHEN o.monday IS NOT NULL THEN (c.weekday_no + e.employee_id) % 7 <> 6 ELSE (c.weekday_no + e.employee_id) % 7 < 5 END) x) y
    ON CONFLICT DO NOTHING;
END $$;

-- 머신 상태 변화. 새벽 현금함 회수는 작업번호가 있고, 가끔 작업번호 없이 문이 열린다
CREATE OR REPLACE PROCEDURE sim.machine_events(p_from date, p_to date) LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO integration.machine_event (event_at, business_date, property_code, machine_id, event_code, work_order_no)
    SELECT e.at, x.d, x.property_code, x.machine_id, e.code, e.wo
      FROM (SELECT m.machine_id, m.property_code, d::date AS d, m.machine_id::bigint * 100000 + (d::date - DATE '2020-01-01') AS k FROM casino.gaming_machine m CROSS JOIN generate_series(p_from, p_to, interval '1 day') d WHERE m.machine_status <> '03') x
      CROSS JOIN LATERAL (SELECT (x.d + interval '1 day 5 hours' + make_interval(mins => (x.machine_id % 50)::int))::timestamptz AS drop_at, (x.d + interval '7 hours' + make_interval(mins => (sim.u(x.k, 141) * 1300)::int))::timestamptz AS any_at, 'DROP-' || to_char(x.d, 'YYMMDD') AS drop_wo) t
      CROSS JOIN LATERAL (VALUES (t.drop_at, '11', t.drop_wo), (t.drop_at + interval '1 minute', '1B', t.drop_wo), (t.drop_at + interval '2 minutes', '1C', t.drop_wo), (t.drop_at + interval '3 minutes', '12', t.drop_wo),
              (CASE WHEN sim.u(x.k, 142) < 0.10 THEN t.any_at END, (ARRAY['28','61','27','60'])[1 + floor(sim.u(x.k, 143) * 4)::int], NULL),
              (CASE WHEN sim.u(x.k, 142) < 0.10 THEN t.any_at + interval '6 minutes' END, '11', 'SVC-' || x.k), (CASE WHEN sim.u(x.k, 142) < 0.10 THEN t.any_at + interval '11 minutes' END, '12', 'SVC-' || x.k),
              (CASE WHEN sim.u(x.k, 144) < 0.004 THEN t.any_at + interval '35 minutes' END, '11', NULL), (CASE WHEN sim.u(x.k, 144) < 0.004 THEN t.any_at + interval '37 minutes' END, '12', NULL)) e(at, code, wo)
     WHERE e.at IS NOT NULL ORDER BY 1, 4;
END $$;

-- 감시 알림: 다른 업무에서 일어난 일 가운데 확인이 필요한 것을 모은다
CREATE OR REPLACE PROCEDURE sim.surveillance_alerts(p_from date, p_to date, p_until timestamptz DEFAULT 'infinity') LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO surveillance.alert (property_code, business_date, alert_at, alert_type, severity, title, table_id, machine_id, camera_id, customer_id, source_id)
    SELECT property_code, d, at, ty, sev, title, table_id, machine_id, camera_id, customer_id, src FROM (
        SELECT a.property_code, a.business_date AS d, a.admitted_at AS at, '01' AS ty, '03' AS sev, '출입제한자가 입장을 시도했습니다' AS title, NULL::int AS table_id, NULL::int AS machine_id, (SELECT min(camera_id) FROM surveillance.camera c WHERE c.property_code = a.property_code AND c.scene_code = '01') AS camera_id, a.customer_id, a.admission_id AS src
          FROM casino.admission a WHERE a.business_date BETWEEN p_from AND p_to AND a.deny_reason = '04'
        UNION ALL
        SELECT t.property_code, t.business_date, (t.business_date + interval '1 day 8 hours 40 minutes')::timestamptz, '02', '02', g.table_no || ' 홀드율 ' || round(100 * t.win_amount / t.drop_amount) || '%', t.table_id, NULL, (SELECT camera_id FROM surveillance.camera_target c WHERE c.table_id = t.table_id AND c.primary_yn = 'Y' LIMIT 1), NULL, NULL
          FROM casino.table_day t JOIN casino.gaming_table g USING (table_id) WHERE t.business_date BETWEEN p_from AND p_to AND t.drop_amount >= 10000000 AND t.day_status >= '03' AND NOT (100 * t.win_amount / t.drop_amount BETWEEN common.fn_param('HOLD_ALERT_LOW', p_to) AND common.fn_param('HOLD_ALERT_HIGH', p_to))
        UNION ALL
        SELECT v.property_code, v.business_date, (v.business_date + CASE v.variance_type WHEN '02' THEN interval '1 day 7 hours 40 minutes' ELSE interval '1 day 7 hours' END)::timestamptz, '03', '03', '계수 차이 ' || to_char(v.diff_amount, 'FM999,999,999') || '원', v.table_id, v.machine_id, (SELECT min(camera_id) FROM surveillance.camera c WHERE c.property_code = v.property_code AND c.scene_code = '04'), NULL, v.variance_id
          FROM casino.variance v WHERE v.business_date BETWEEN p_from AND p_to AND v.variance_type IN ('01','02') AND abs(v.diff_amount) >= common.fn_param('VARIANCE_ALERT', p_to)
        UNION ALL
        SELECT e.property_code, e.business_date, e.event_at, '04', '02', m.machine_no || ' 문이 작업번호 없이 열렸습니다', NULL, e.machine_id, (SELECT camera_id FROM surveillance.camera_target c WHERE c.machine_id = e.machine_id LIMIT 1), NULL, e.event_id
          FROM integration.machine_event e JOIN casino.gaming_machine m USING (machine_id) WHERE e.business_date BETWEEN p_from AND p_to AND e.event_at >= p_from AND e.event_at < p_to + 3 AND e.event_code = '11' AND e.work_order_no IS NULL
        UNION ALL
        SELECT c.property_code, c.business_date, c.txn_at, '05', '01', '현금 ' || to_char(c.cash_out, 'FM999,999,999,999') || '원 지급', NULL, NULL, (SELECT min(camera_id) FROM surveillance.camera k WHERE k.property_code = c.property_code AND k.scene_code = '02'), c.customer_id, c.txn_id
          FROM cage.cage_transaction c WHERE c.business_date BETWEEN p_from AND p_to AND c.txn_type = '03' AND c.cash_out >= common.fn_param('LARGE_CASH_ALERT', p_to)
        UNION ALL
        SELECT k.property_code, o.business_date, o.started_at, '06', CASE WHEN k.scene_code IN ('03','04','02') THEN '02' ELSE '01' END, k.camera_no || ' 녹화가 끊겼습니다', NULL, NULL, o.camera_id, NULL, o.outage_id FROM surveillance.camera_outage o JOIN surveillance.camera k USING (camera_id) WHERE o.business_date BETWEEN p_from AND p_to AND o.cause_code <> '04'
        UNION ALL
        SELECT p.property_code, x.d, (x.d + interval '7 hours' + make_interval(mins => (sim.u(x.k, 151) * 1300)::int))::timestamptz, '07', (ARRAY['01','02','02','03'])[1 + floor(sim.u(x.k, 152) * 4)::int],
               (ARRAY['베팅이 끝난 뒤 칩스를 옮긴 것으로 보입니다','딜러가 당첨금을 더 준 것으로 보입니다','고객끼리 칩스를 주고받았습니다','바닥에서 칩스를 줍는 사람이 있습니다','고객이 쓰러졌습니다','큰 소리로 다투고 있습니다'])[1 + floor(sim.u(x.k, 153) * 6)::int], g.table_id, NULL, (SELECT camera_id FROM surveillance.camera_target c WHERE c.table_id = g.table_id AND c.primary_yn = 'Y' LIMIT 1), NULL, NULL
          FROM sim.property_cfg p CROSS JOIN LATERAL (SELECT d::date AS d, p.pidx * 1000000 + (d::date - DATE '2020-01-01') * 10 + n AS k FROM generate_series(p_from, p_to, interval '1 day') d CROSS JOIN generate_series(1, 2) n) x
          CROSS JOIN LATERAL (SELECT table_id FROM casino.gaming_table t WHERE t.property_code = p.property_code ORDER BY hashint8extended(t.table_id, x.k) LIMIT 1) g WHERE sim.u(x.k, 154) < CASE p.pidx WHEN 1 THEN 0.55 WHEN 2 THEN 0.40 ELSE 0.18 END) s
     WHERE at < p_until AND NOT (p_from = p_to AND EXISTS (SELECT 1 FROM surveillance.alert z WHERE z.business_date = p_from AND z.property_code = s.property_code AND z.alert_type = s.ty AND z.source_id IS NOT DISTINCT FROM s.src AND z.table_id IS NOT DISTINCT FROM s.table_id)) ORDER BY at;
END $$;

-- 녹화, 카메라 장애, 모니터링 일지
CREATE OR REPLACE PROCEDURE sim.recordings(p_from date, p_to date) LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO surveillance.camera_outage (camera_id, business_date, started_at, ended_at, cause_code, handled_by, remark)
    SELECT camera_id, d, at, at + make_interval(mins => 4 + (sim.u(k, 162) * 85)::int), cause, sim.staff('SURVEILLANCE', property_code, k), (ARRAY['스위치 포트를 바꿔 복구','전원 어댑터 교체','저장 채널을 옮겨 복구','렌즈 청소와 초점 조정'])[cause::int]
      FROM (SELECT c.camera_id, c.property_code, d::date AS d, k, (d::date + interval '6 hours' + make_interval(mins => (sim.u(k, 163) * 1380)::int))::timestamptz AS at, (ARRAY['01','01','02','03','04'])[1 + floor(sim.u(k, 164) * 5)::int] AS cause
              FROM surveillance.camera c CROSS JOIN generate_series(p_from, p_to, interval '1 day') d CROSS JOIN LATERAL (SELECT c.camera_id::bigint * 100000 + (d::date - DATE '2020-01-01') AS k) z WHERE sim.u(k, 161) < 0.0028) x ORDER BY at;
    INSERT INTO surveillance.watch_log (property_code, business_date, shift_code, observer_user_id, patrol_count, finding_count, summary)
    SELECT p.property_code, d::date, sh, sim.staff('SURVEILLANCE', p.property_code, (d::date - DATE '2020-01-01') * 3 + sh::int), 3 + (sim.u(k, 165) * 4)::int, f.n, CASE WHEN f.n = 0 THEN '특이사항 없음' ELSE (ARRAY['칩스 이동 확인 요청 후 이상 없음','VIP 룸 고액 베팅 집중 감시','단체 고객 입장으로 출입구 혼잡','고객 분쟁 영상 확인 지원'])[1 + floor(sim.u(k, 166) * 4)::int] END
      FROM sim.property_cfg p CROSS JOIN generate_series(p_from, p_to, interval '1 day') d CROSS JOIN (VALUES ('01'), ('02'), ('03')) s(sh) CROSS JOIN LATERAL (SELECT p.pidx * 10000000 + (d::date - DATE '2020-01-01') * 10 + sh::int AS k) z CROSS JOIN LATERAL (SELECT floor(power(sim.u(k, 167), 3) * 4)::int AS n) f
     ORDER BY 2, p.pidx, 3 ON CONFLICT DO NOTHING;
    INSERT INTO surveillance.recording (camera_id, business_date, control_no, size_gb, gap_minutes, expires_on)
    SELECT c.camera_id, d::date, c.camera_no || '-' || to_char(d, 'MMDD') || '0600-' || to_char(d, 'YYYY'), round(((CASE c.camera_type WHEN '02' THEN 58 WHEN '03' THEN 74 ELSE 42 END) * (0.92 + 0.16 * sim.u(c.camera_id::bigint * 100000 + (d::date - DATE '2020-01-01'), 168)))::numeric, 1),
           COALESCE((SELECT sum(extract(epoch FROM o.ended_at - o.started_at) / 60)::int FROM surveillance.camera_outage o WHERE o.camera_id = c.camera_id AND o.business_date = d::date), 0), d::date + c.retention_days
      FROM surveillance.camera c CROSS JOIN generate_series(GREATEST(p_from, p_to - 45), p_to, interval '1 day') d ON CONFLICT DO NOTHING;
END $$;

-- 외부 연동 전문. 지나간 날은 결과까지 만들고(4% 는 두 번째, 0.6% 는 세 번째에 성공), 오늘 것은 대기로 둔다
CREATE OR REPLACE PROCEDURE sim.past_messages(p_from date, p_to date) LANGUAGE plpgsql AS $$
BEGIN
    DROP TABLE IF EXISTS _msg;
    CREATE TEMP TABLE _msg ON COMMIT DROP AS
    SELECT row_number() OVER (ORDER BY at, code, key) AS n, z.* FROM (
        SELECT (rate_date + interval '8 hours 30 minutes')::timestamptz AS at, rate_date AS d, 'FX-RATE' AS code, NULL::text AS prop, 'FX-' || rate_date AS key, jsonb_object_agg(currency_code, base_rate) AS body, 'FX' AS src, NULL::bigint AS src_id, NULL::text AS rcpt FROM cage.fx_rate WHERE rate_date BETWEEN p_from AND p_to GROUP BY rate_date
        UNION ALL
        SELECT (business_date + interval '1 day 5 hours 55 minutes')::timestamptz, business_date, 'SLOT-METER', property_code, 'METER-' || property_code || '-' || business_date, jsonb_build_object('머신수', count(*), '코인인', sum(coin_in), '코인아웃', sum(coin_out), '지폐', sum(bill_in), '발권', sum(ticket_out)), 'METER', NULL, NULL FROM casino.machine_day WHERE business_date BETWEEN p_from AND p_to AND day_status = '04' GROUP BY 2, 4
        UNION ALL
        SELECT submitted_at, business_date, 'FIU-CTR', NULL, report_no, jsonb_build_object('보고번호', report_no, '보고기관', company_code, '거래일', business_date, '구분', CASE flow_type WHEN '01' THEN '영수' ELSE '지급' END, '금액', amount, '건수', txn_count), 'CTR', ctr_id, receipt_no FROM compliance.ctr_report WHERE submitted_at IS NOT NULL AND business_date BETWEEN p_from AND p_to
        UNION ALL
        SELECT submitted_at, decided_date, 'FIU-STR', NULL, report_no, jsonb_build_object('보고번호', report_no, '보고기관', company_code, '결정일', decided_date), 'STR', str_id, receipt_no FROM compliance.str_report WHERE submitted_at IS NOT NULL AND decided_date BETWEEN p_from AND p_to
        UNION ALL
        SELECT r.submitted_at, r.submitted_at::date, CASE p.supervisor_code WHEN '02' THEN 'REG-JEJU' ELSE 'REG-MONTHLY' END, r.property_code, 'REG-' || r.property_code || '-' || r.report_type || '-' || to_char(r.report_month, 'YYYYMM'), r.content, 'REPORT', r.report_id, r.receipt_no FROM compliance.regulatory_report r JOIN resort.property p USING (property_code) WHERE r.submitted_at IS NOT NULL AND r.submitted_at::date BETWEEN p_from AND p_to
        UNION ALL
        SELECT (business_date + interval '1 day 4 hours')::timestamptz, business_date, 'CARD-CAPTURE', property_code, 'CARD-' || property_code || '-' || business_date, jsonb_build_object('건수', approval_count, '금액', approval_amount), 'CARD', settlement_id, NULL FROM integration.card_settlement WHERE business_date BETWEEN p_from AND p_to
        UNION ALL
        SELECT booked_at, booked_at::date, 'OTA-BOOKING', property_code, external_no, jsonb_build_object('예약번호', external_no, '도착일', arrival_date, '출발일', departure_date, '객실유형', room_type_id), 'OTA', reservation_id, NULL FROM hotel.reservation WHERE channel_code = '03' AND booked_at::date BETWEEN p_from AND p_to
        UNION ALL
        SELECT (d + interval '1 day 4 hours 10 minutes')::timestamptz, d::date, 'OTA-INVENTORY', p.property_code, 'INV-' || p.property_code || '-' || d::date, jsonb_build_object('기간', d::date || '~' || (d::date + 365)), 'OTA', NULL, NULL FROM resort.property p CROSS JOIN generate_series(p_from, p_to, interval '1 day') d WHERE p.hotel_yn = 'Y') z;
    INSERT INTO integration.message (message_id, created_at, business_date, interface_code, property_code, message_key, payload, message_status, attempt_count, completed_at, response_code, response_message, receipt_no, source_type, source_id)
    SELECT m.id, m.at, m.d, m.code, m.prop, m.key, m.body, '02', m.tries, m.at + make_interval(mins => (m.tries - 1) * i.retry_minutes, secs => 0.2 + sim.u(m.id, 171) * 1.5), '0000', '정상 처리', m.rcpt, m.src, m.src_id
      FROM (SELECT x.*, to_char(at, 'YYMMDD')::bigint * 10000000 + n AS id, 1 + (sim.u(to_char(at, 'YYMMDD')::bigint * 10000000 + n, 170) < 0.046)::int + (sim.u(to_char(at, 'YYMMDD')::bigint * 10000000 + n, 170) < 0.006)::int AS tries FROM _msg x) m JOIN integration.interface i ON i.interface_code = m.code ORDER BY m.at, m.id;
    INSERT INTO integration.message_attempt (attempted_at, message_id, attempt_no, elapsed_ms, result_code, result_message)
    SELECT m.created_at + make_interval(mins => (a - 1) * i.retry_minutes), m.message_id, a, CASE WHEN a < m.attempt_count THEN i.timeout_ms ELSE 180 + (sim.u(m.message_id, 172) * 1500)::int END, CASE WHEN a < m.attempt_count THEN 'TIMEOUT' ELSE '0000' END, CASE WHEN a < m.attempt_count THEN '응답 시간을 넘겼습니다' ELSE '정상 처리' END
      FROM integration.message m JOIN _msg x ON m.message_id = to_char(x.at, 'YYMMDD')::bigint * 10000000 + x.n JOIN integration.interface i ON i.interface_code = m.interface_code CROSS JOIN LATERAL generate_series(1, m.attempt_count) a
     WHERE m.created_at >= p_from - 2 ORDER BY 1, 2;
END $$;

-- ============================================================================
-- 6. 고객
-- ============================================================================
\echo '2. 고객'
INSERT INTO common.business_day (business_date, day_status, opened_at, closed_at, closed_by)
SELECT d::date, CASE WHEN d < sim.as_of() THEN '02' ELSE '01' END, (d + interval '7 hours 30 minutes')::timestamptz, CASE WHEN d < sim.as_of() THEN (d + interval '1 day 8 hours 30 minutes')::timestamptz END, CASE WHEN d < sim.as_of() THEN 'SYSTEM' END
  FROM generate_series(DATE '2025-01-01', sim.as_of(), interval '1 day') d;

-- 여권 영문 이름
CREATE OR REPLACE FUNCTION sim.fname(nat text, k bigint) RETURNS text LANGUAGE sql IMMUTABLE PARALLEL SAFE AS $$
    SELECT CASE nat
        WHEN 'JPN' THEN sim.pick(ARRAY['SATO','SUZUKI','TAKAHASHI','TANAKA','ITO','WATANABE','YAMAMOTO','NAKAMURA','KOBAYASHI','KATO','YOSHIDA','YAMADA','SASAKI','MATSUMOTO'], k, 911) || ' ' || sim.pick(ARRAY['HARUTO','YUKI','SORA','REN','AOI','YUI','HINA','KENTA','MIO','RIKU','NANA','DAIKI','AKARI','TAKUMI','SAKURA','KAITO'], k, 912)
        WHEN 'MNG' THEN sim.pick(ARRAY['BATBAYAR','GANBOLD','ENKHTUYA','TSEREN','DORJ','BOLD','OYUN','MUNKH'], k, 911) || ' ' || sim.pick(ARRAY['TEMUULEN','SARNAI','BILGUUN','NOMIN','ANAND','ZOLBOO','UYANGA'], k, 912)
        WHEN 'VNM' THEN sim.pick(ARRAY['NGUYEN','TRAN','LE','PHAM','HOANG','VU','DANG'], k, 911) || ' ' || sim.pick(ARRAY['MINH ANH','VAN HUNG','THU TRANG','QUOC BAO','NGOC LAN','DUC ANH','THANH HA'], k, 912)
        WHEN 'THA' THEN sim.pick(ARRAY['SOMCHAI','SRISAI','WONGSA','CHAIYO','BOONMEE','RATTANA'], k, 911) || ' ' || sim.pick(ARRAY['NIRAN','ANONG','PRASERT','MALEE','KITTI','SUDA'], k, 912)
        WHEN 'PHL' THEN sim.pick(ARRAY['SANTOS','REYES','CRUZ','BAUTISTA','OCAMPO','GARCIA'], k, 911) || ' ' || sim.pick(ARRAY['MARIA','JOSE','ANGEL','MARK','GRACE','PAOLO'], k, 912)
        WHEN 'RUS' THEN sim.pick(ARRAY['IVANOV','PETROV','SMIRNOVA','VOLKOV','KUZNETSOVA'], k, 911) || ' ' || sim.pick(ARRAY['ALEXEI','ELENA','DMITRI','OLGA','SERGEI'], k, 912)
        WHEN 'USA' THEN sim.pick(ARRAY['SMITH','JOHNSON','MILLER','DAVIS','WILSON','ANDERSON','TAYLOR','CLARK'], k, 911) || ' ' || sim.pick(ARRAY['JAMES','EMMA','DAVID','OLIVIA','ROBERT','SOPHIA','DANIEL','GRACE'], k, 912)
        WHEN 'KOR' THEN sim.pick(ARRAY['KIM','LEE','PARK','CHOI','JUNG','KANG','CHO','YOON','JANG','LIM'], k, 911) || ' ' || sim.pick(ARRAY['MINJUN','SEOYEON','JIHOON','HAEUN','DONGHYUN','SUJIN','JAEWON','YUNA'], k, 912)
        ELSE sim.pick(ARRAY['WANG','LI','ZHANG','LIU','CHEN','YANG','HUANG','ZHAO','WU','ZHOU','XU','SUN','MA','ZHU','LIN','HE'], k, 911) || ' ' || sim.pick(ARRAY['WEI','JING','MIN','HUI','LEI','NA','TAO','MEI','HAO','YAN','JUN','XIN'], k, 912) || sim.pick(ARRAY['','MING','LING','YI','','HUA','FENG','','RONG'], k, 913) END
$$;

CREATE TABLE gen.cust AS
SELECT k, casino, tier, nat, CASE WHEN nat = 'KOR' THEN CASE WHEN casino THEN '02' ELSE '03' END ELSE '01' END AS resident, reg, dormant, excluded,
       CASE WHEN tier >= 4 AND casino THEN '03' WHEN tier = 3 AND casino THEN '02' WHEN sim.u(k, 7) < 0.02 AND casino OR excluded AND sim.u(k, 25) >= 0.86 THEN '03' ELSE '01' END AS risk,   -- 자금세탁 때문에 출입을 막은 고객도 고위험이다
       CASE WHEN sim.u(k, 8) < 0.56 THEN 'M' ELSE 'F' END AS gender
  FROM (SELECT x.*, CASE WHEN casino THEN 1 + width_bucket(sim.u(k, 2), ARRAY[0.82,0.95,0.986,0.997]::float8[]) ELSE 1 + (sim.u(k, 2) < 0.12)::int END AS tier,
               CASE WHEN NOT casino AND sim.u(k, 3) < 0.76 OR casino AND sim.u(k, 3) < 0.02 THEN 'KOR' ELSE (ARRAY['CHN','JPN','TWN','HKG','USA','MNG','THA','VNM','PHL','SGP','MYS','RUS'])[1 + width_bucket(sim.u(k, 4), ARRAY[0.44,0.68,0.76,0.82,0.86,0.89,0.92,0.945,0.96,0.975,0.99]::float8[])] END AS nat,
               casino AND sim.u(k, 5) < 0.03 AS dormant
          FROM (SELECT k, sim.u(k, 1) < 0.6 AS casino, CASE WHEN k <= n * 0.45 THEN DATE '2016-03-01' + (k / (n * 0.45) * 3227)::int ELSE DATE '2025-01-01' + ((k - n * 0.45) / (n * 0.55) * 724)::int END AS reg
                  FROM (SELECT (500000 * :sf)::bigint AS n) p CROSS JOIN LATERAL generate_series(1, n) k) x) y
 CROSS JOIN LATERAL (SELECT casino AND NOT dormant AND tier <= 2 AND sim.u(k, 6) < 0.0017 AS excluded) e;
INSERT INTO customer.customer (customer_id, customer_no, customer_name, nationality_code, resident_type, birth_date, gender, mobile_no, email, casino_yn, channel_code, registered_date, occupation, risk_grade, next_kyc_date, marketing_yn, customer_status, created_at, updated_at)
SELECT k, 'CB' || lpad(k::text, 8, '0'), CASE WHEN resident = '03' THEN sim.kname(k, gender) ELSE sim.fname(nat, k) END, nat, resident, b.birth, gender,
       -- 국번이 0·1 로 시작하는 010 번호는 실제로 쓰이지 않는다. 외국 번호도 없는 국번으로 만든다
       CASE WHEN resident = '03' THEN '010-' || lpad((sim.u(k, 11) * 1999)::int::text, 4, '0') || '-' || lpad((sim.u(k, 12) * 9999)::int::text, 4, '0') ELSE '+000 ' || lpad((sim.u(k, 11) * 9999999)::int::text, 8, '0') END,
       CASE WHEN sim.u(k, 13) < 0.7 THEN 'guest' || k || '@example.com' END, CASE WHEN casino THEN 'Y' ELSE 'N' END, CASE WHEN NOT casino THEN CASE WHEN sim.u(k, 14) < 0.5 THEN '03' ELSE '04' END WHEN sim.u(k, 14) < 0.55 THEN '01' WHEN sim.u(k, 14) < 0.85 THEN '02' ELSE '04' END,
       -- 카지노 고객 백 명에 한 명쯤은 직업을 묻지 못했다
       reg, CASE WHEN casino AND sim.u(k, 28) >= 0.01 THEN CASE WHEN j.job = '은퇴' AND b.birth > sim.as_of() - interval '55 years' THEN '회사원' ELSE j.job END END,
       risk, CASE WHEN dormant THEN sim.as_of() - 1 - (sim.u(k, 15) * 200)::int WHEN casino THEN CASE WHEN rounds >= 1 AND last_due >= sim.as_of() - 60 AND sim.u(k, 15) < 0.3 THEN last_due ELSE (reg + make_interval(months => cyc * (1 + rounds)))::date END END,
       CASE WHEN sim.u(k, 16) < 0.55 THEN 'Y' ELSE 'N' END, CASE WHEN dormant THEN '02' ELSE '01' END, reg + interval '11 hours', reg + interval '11 hours'
  FROM gen.cust CROSS JOIN LATERAL (SELECT CASE risk WHEN '03' THEN 12 WHEN '02' THEN 24 ELSE 36 END AS cyc) c
  -- 가입한 날에 19세가 넘어야 한다
  CROSS JOIN LATERAL (SELECT LEAST(DATE '2004-06-30' - (365.25 * 57 * (sim.u(k, 9) + sim.u(k, 10)) / 2)::int, (reg - make_interval(years => 19, days => (sim.u(k, 30) * 1500)::int))::date) AS birth) b
  CROSS JOIN LATERAL (SELECT sim.pick(ARRAY['사업가','회사원','자영업','전문직','임대업','공무원','은퇴','무직'], k, 29) AS job) j
  -- 마지막 정기 확인일이 두 달 안이면 열에 셋은 아직 확인하지 못했다
  CROSS JOIN LATERAL (SELECT (extract(year FROM age(sim.as_of(), reg)) * 12 + extract(month FROM age(sim.as_of(), reg)))::int / cyc AS rounds) r CROSS JOIN LATERAL (SELECT (reg + make_interval(months => cyc * rounds))::date AS last_due) q;
INSERT INTO customer.membership (customer_id, tier_code, joined_date, tier_valid_until, host_user_id)
SELECT k, lpad(tier::text, 2, '0'), reg, DATE '2027-03-31', CASE WHEN tier >= 4 THEN sim.staff('HOST', (ARRAY['ICN','SEL','ICN','PUS'])[1 + k % 4], k) END FROM gen.cust WHERE casino OR sim.is_online(k) OR sim.u(k, 17) < 0.24;
INSERT INTO customer.consent (customer_id, consent_type, consent_yn, consent_at, channel_code)
SELECT k, v.t, v.yn, reg + interval '11 hours', CASE WHEN casino THEN '01' ELSE '02' END FROM gen.cust CROSS JOIN LATERAL (VALUES ('01', 'Y'), ('02', CASE WHEN sim.u(k, 16) < 0.55 THEN 'Y' ELSE 'N' END), ('03', CASE WHEN sim.u(k, 18) < 0.3 THEN 'Y' END)) v(t, yn) WHERE v.yn IS NOT NULL ORDER BY k;
-- 신분증 번호는 여기서는 평문 표로만 만들고, 이어지는 '신분증 번호 암호화' 단계가 customer.identity_document 에 암호화해 넣는다. ZZ 로 시작하는 여권번호는 실제로 없다
CREATE TABLE gen.identity_plain AS
SELECT k AS customer_id, CASE WHEN resident = '02' THEN '03' WHEN sim.u(k, 19) < 0.93 THEN '01' ELSE '02' END AS document_type, nat AS issuing_country_code, 'ZZ' || lpad((k * 7368787 % 9999991)::text, 7, '0') AS document_no,
       sim.as_of() + 60 + (sim.u(k, 20) * 3200)::int AS expiry_date, (reg + interval '11 hours')::timestamptz AS verified_at, sim.staff('ENTRY', 'ICN', k) AS verified_by
  FROM gen.cust WHERE casino OR (nat <> 'KOR' AND sim.u(k, 21) < 0.3);
INSERT INTO compliance.kyc_review (customer_id, review_type, reviewed_date, next_review_date, risk_grade, fund_source, reviewed_by)
SELECT k, CASE WHEN risk = '03' THEN '02' ELSE '01' END, d::date, CASE WHEN dormant THEN x.next_kyc_date ELSE (d + make_interval(months => cyc))::date END, risk, CASE WHEN risk = '03' THEN sim.pick(ARRAY['사업소득','근로소득','투자수익','부동산 매각','상속'], k, 22) END, sim.nth(sp.users, k)
  FROM gen.cust g JOIN customer.customer x ON x.customer_id = g.k JOIN sim.staff_pool sp ON sp.role_code = 'COMPLIANCE' AND sp.property_code = 'ICN'
  CROSS JOIN LATERAL (SELECT CASE risk WHEN '03' THEN 12 WHEN '02' THEN 24 ELSE 36 END AS cyc) c CROSS JOIN LATERAL generate_series(reg::timestamp, CASE WHEN dormant THEN reg ELSE sim.as_of() END::timestamp, make_interval(months => cyc)) d WHERE casino AND (d::date <> x.next_kyc_date OR dormant) ORDER BY d, k;
INSERT INTO cage.credit_line (customer_id, limit_amount, approved_by, approved_date, review_date)
SELECT k, CASE tier WHEN 5 THEN 300000000 + round((sim.u(k, 24) * 12)::numeric) * 100000000 ELSE 50000000 + round((sim.u(k, 24) * 3)::numeric) * 50000000 END, sim.staff('CASINO_MANAGER', 'ICN', k), GREATEST(reg, DATE '2024-06-01'), DATE '2027-06-30' FROM gen.cust WHERE casino AND tier >= 4 AND NOT dormant AND sim.u(k, 23) < 0.55;
INSERT INTO customer.exclusion (customer_id, exclusion_type, property_code, start_date, end_date, reason, exclusion_status, registered_by, released_by, released_at)
SELECT k, ty, CASE WHEN ty = '03' AND sim.u(k, 27) < 0.4 THEN (ARRAY['ICN','SEL','PUS'])[1 + k % 3] END, s, e, (ARRAY['본인이 신청해 1년 동안 제한','배우자가 가족관계증명서를 내고 신청','직원에게 욕설하고 테이블을 파손','고객확인을 거부하고 다른 사람 명의로 거래'])[ty::int], CASE WHEN e < sim.as_of() THEN '02' ELSE '01' END,
       CASE ty WHEN '04' THEN sim.staff('COMPLIANCE', 'ICN', k) ELSE sim.staff('HOST', 'ICN', k) END, CASE WHEN e < sim.as_of() THEN 'SYSTEM' END, CASE WHEN e < sim.as_of() THEN (e + 1)::timestamptz END
  FROM (SELECT k, ty, s, CASE WHEN ty <> '04' THEN s + 365 END AS e FROM (SELECT k, lpad((1 + width_bucket(sim.u(k, 25), ARRAY[0.45,0.62,0.86]::float8[]))::text, 2, '0') AS ty, GREATEST(reg, DATE '2024-10-01') + (sim.u(k, 26) * (sim.as_of() - 5 - GREATEST(reg, DATE '2024-10-01')))::int AS s FROM gen.cust WHERE excluded) x) y ORDER BY s, k;

-- 등급마다 방문할 수 있는 고객 목록(등록 순). 휴면·출입제한 고객은 빠진다
CREATE TABLE sim.player_pool (tier int, rn int, customer_id bigint, registered_date date, PRIMARY KEY (tier, rn));
INSERT INTO sim.player_pool SELECT tier, row_number() OVER (PARTITION BY tier ORDER BY k), k, reg FROM gen.cust WHERE casino AND NOT dormant AND NOT excluded;
CREATE INDEX ON sim.player_pool (tier, registered_date, rn);
CREATE TABLE sim.guest_pool (rn int PRIMARY KEY, customer_id bigint, registered_date date);
INSERT INTO sim.guest_pool SELECT row_number() OVER (ORDER BY k), k, reg FROM gen.cust WHERE NOT casino;
CREATE INDEX ON sim.guest_pool (registered_date, rn);
ANALYZE customer.customer; ANALYZE customer.membership; ANALYZE customer.exclusion; ANALYZE cage.credit_line; ANALYZE sim.player_pool; ANALYZE sim.guest_pool;

-- ============================================================================
-- 7. 단가: 품목마다 공급사 두 곳, 반년마다 계약단가를 고친다
-- ============================================================================
\echo '3. 단가와 구매'
INSERT INTO pricing.price_agreement (item_id, supplier_id, unit_price, valid_from, valid_to, approved_by)
SELECT item_id, supplier_id, GREATEST(round((base_price * (1 + 0.05 * r) * exp(sum(0.05 * sim.u(k * 10 + n, 201) - 0.008) OVER (PARTITION BY item_id, r ORDER BY n)))::numeric, CASE WHEN base_price >= 10000 THEN -2 ELSE -1 END), 10), f, lead(f) OVER (PARTITION BY item_id, r ORDER BY n) - 1, sim.staff('PURCHASE', 'ICN', k)
  FROM (SELECT i.item_id, i.base_price, r, i.item_id * 100 + r AS k, (CASE i.cat WHEN '01' THEN ARRAY[1,2,3,4,16] WHEN '02' THEN ARRAY[5,6,16] WHEN '03' THEN ARRAY[7,16] WHEN '04' THEN ARRAY[8,16] WHEN '05' THEN ARRAY[9,10] WHEN '06' THEN ARRAY[11,12] ELSE ARRAY[13,14,15] END) AS sup FROM gen.item_src i CROSS JOIN generate_series(0, 1) r) x
  CROSS JOIN LATERAL (SELECT sup[1 + (item_id + r) % cardinality(sup)] AS supplier_id) s CROSS JOIN unnest(ARRAY['2024-07-01','2025-01-01','2025-07-01','2026-01-01','2026-07-01']::date[]) WITH ORDINALITY t(f, n) ORDER BY item_id, r, n;
CREATE TABLE sim.menu_cost AS
SELECT r.menu_id, a.valid_from, COALESCE(a.valid_to + 1, DATE 'infinity') AS valid_to, sum(r.quantity * a.unit_price) AS cost FROM pricing.recipe_line r
  JOIN LATERAL (SELECT DISTINCT ON (valid_from) valid_from, valid_to, unit_price FROM pricing.price_agreement p WHERE p.item_id = r.item_id ORDER BY valid_from, unit_price) a ON true GROUP BY 1, 2, 3;
CREATE UNIQUE INDEX ON sim.menu_cost (menu_id, valid_from);
INSERT INTO pricing.price_change (item_id, supplier_id, current_price, proposed_price, apply_from, reason, change_status, requested_by, requested_at, decided_by, decided_at, decision_note)
SELECT a.item_id, a.supplier_id, a.unit_price, GREATEST(round((a.unit_price * rate)::numeric, -1), a.unit_price * 0 + 10), d + 14, sim.pick(ARRAY['원자재 시세 상승','환율 변동 반영','연간 물량 계약 할인','경쟁 견적 비교 결과'], n, 212), st, u1, (d + interval '10 hours')::timestamptz, CASE WHEN st <> '01' THEN u2 END, CASE WHEN st <> '01' THEN (d + interval '2 days 15 hours')::timestamptz END,
       CASE st WHEN '02' THEN '시세표 확인' WHEN '03' THEN '인상 폭이 시세보다 큼. 다시 협의' END
  FROM (SELECT n, CASE WHEN n > 46 THEN sim.as_of() - (sim.u(n, 213) * 5)::int ELSE DATE '2025-01-10' + n * 14 END AS d, CASE WHEN n > 46 THEN '01' WHEN sim.u(n, 214) < 0.7 THEN '02' ELSE '03' END AS st, CASE WHEN n = 47 THEN 1.18 WHEN n = 48 THEN 1.13 ELSE 0.95 + 0.145 * sim.u(n, 215) END AS rate, sim.staff('PURCHASE', 'ICN', n) AS u1, sim.staff('PURCHASE', 'ICN', n, 1) AS u2 FROM generate_series(1, 52) n) x
  CROSS JOIN LATERAL (SELECT * FROM pricing.price_agreement p WHERE p.valid_from <= x.d AND COALESCE(p.valid_to, DATE 'infinity') >= x.d ORDER BY hashint8extended(p.agreement_id, x.n) LIMIT 1) a ORDER BY d, n;
CREATE TABLE gen.po AS
SELECT row_number() OVER (ORDER BY d, p.sort_order, n) AS po_id, d::date AS d, p.property_code, n, (to_char(d, 'YYMMDD')::bigint * 10 + p.sort_order) * 100 + n AS k FROM generate_series(DATE '2025-01-02', sim.as_of(), interval '1 day') d
  JOIN resort.property p ON true CROSS JOIN LATERAL generate_series(1, CASE p.property_code WHEN 'ICN' THEN 6 WHEN 'PUS' THEN 4 WHEN 'SEL' THEN 2 ELSE 1 END) n WHERE extract(isodow FROM d) <= 6;
INSERT INTO pricing.purchase_order (po_id, po_no, property_code, supplier_id, order_date, receive_date, po_status)
SELECT po_id, 'PO' || property_code || k, property_code, s.supplier_id, d, CASE WHEN d + 2 < sim.as_of() THEN d + 1 + (sim.u(k, 221) * 2)::int END, CASE WHEN d + 2 < sim.as_of() THEN '02' ELSE '01' END FROM gen.po CROSS JOIN LATERAL (SELECT supplier_id FROM pricing.price_agreement a WHERE a.valid_to IS NULL ORDER BY hashint8extended(a.agreement_id, k) LIMIT 1) s;
INSERT INTO pricing.purchase_order_line (po_id, line_no, item_id, quantity, order_price, contract_price)
SELECT o.po_id, row_number() OVER (PARTITION BY o.po_id ORDER BY a.item_id), a.item_id, GREATEST(1, round((250000 + 1900000 * sim.u(g.k * 100 + a.item_id, 222)) * GREATEST(:sf, 0.05)::float8 * 3 / a.unit_price::float8)), CASE WHEN sim.u(g.k * 100 + a.item_id, 223) < 0.008 THEN round((a.unit_price::float8 * (1.03 + 0.12 * sim.u(g.k * 100 + a.item_id, 224)))::numeric, -1) ELSE a.unit_price END, a.unit_price
  FROM pricing.purchase_order o JOIN gen.po g USING (po_id) CROSS JOIN LATERAL (SELECT item_id, unit_price FROM pricing.price_agreement p WHERE p.supplier_id = o.supplier_id AND p.valid_from <= o.order_date AND COALESCE(p.valid_to, DATE 'infinity') >= o.order_date ORDER BY hashint8extended(p.item_id, g.k) LIMIT 1 + (sim.u(g.k, 225) * 3)::int) a;

-- ============================================================================
-- 8. 카지노 2년
-- ============================================================================
\echo '4. 카지노 영업'
CALL sim.fx_rates(DATE '2025-01-01', sim.as_of());
CALL sim.casino_play(DATE '2025-01-01', sim.as_of() - 1);
ANALYZE casino.admission; ANALYZE casino.play_session; ANALYZE cage.cage_transaction; ANALYZE cage.marker; ANALYZE tito.ticket; ANALYZE customer.point_ledger; ANALYZE customer.comp; ANALYZE resort.facility_sale;

-- 탐지 규칙에 걸려야 할 고객: 사흘 연속 기준금액 바로 아래로 나눠 낸 다섯 명, 게임하지 않고 칩스를 바꾼 세 명
\echo '   의심 거래 심기'
CREATE TABLE gen.plant AS
SELECT j, n, p.pidx, p.property_code, c.customer_id, c.nationality_code, sim.as_of() - (2 + j + n) AS d, (to_char(sim.as_of() - (2 + j + n), 'YYMMDD')::bigint * 10 + p.pidx) * 100000 + 80000 + j * 10 + n AS aid
  FROM (SELECT customer_id, nationality_code, (row_number() OVER (ORDER BY hashint8extended(customer_id, 5)))::int AS j FROM sim.player_pool x JOIN customer.customer USING (customer_id) WHERE x.tier = 2 AND x.registered_date < DATE '2026-01-01' AND NOT EXISTS (SELECT 1 FROM casino.admission a WHERE a.customer_id = x.customer_id AND a.business_date >= sim.as_of() - 25)) c
  JOIN generate_series(0, 2) n ON true JOIN sim.property_cfg p ON p.pidx = 1 + (c.j % 2) WHERE j <= 8 AND (j <= 5 OR n = 0);
INSERT INTO casino.admission (admission_id, business_date, property_code, admitted_at, customer_id, nationality_code, document_type, decision, left_at, checked_by)
SELECT aid, d, property_code, (d + interval '13 hours')::timestamptz, customer_id, nationality_code, '01', '01', (d + interval '15 hours')::timestamptz, sim.staff('ENTRY', property_code, aid) FROM gen.plant;
INSERT INTO casino.play_session (session_id, business_date, property_code, admission_id, customer_id, game_code, table_id, started_at, ended_at, avg_bet, turnover, cash_in, chips_in, chips_out, theo_win, point_earned)
SELECT aid * 10 + 1, d, property_code, aid, customer_id, 'BAC', (SELECT min(table_id) FROM casino.gaming_table t WHERE t.property_code = p.property_code AND t.game_code = 'BAC'), (d + interval '13 hours 20 minutes')::timestamptz, (d + interval '14 hours 30 minutes')::timestamptz, 300000, 24000000, 9300000 + n * 200000, 0, 9000000 + n * 250000, 288000, 0 FROM gen.plant p WHERE j <= 5;
INSERT INTO cage.cage_transaction (txn_id, business_date, property_code, txn_at, txn_type, customer_id, admission_id, cash_in, cash_out, chip_in, chip_out, kyc_checked_yn, cashier_user_id)
SELECT aid * 100 + 4, d, property_code, (d + interval '14 hours 50 minutes')::timestamptz, '03', customer_id, aid, 0, 9000000 + n * 250000, 9000000 + n * 250000, 0, 'Y', sim.staff('CAGE', property_code, aid) FROM gen.plant WHERE j <= 5
UNION ALL SELECT aid * 100 + 3, d, property_code, (d + interval '13 hours 10 minutes')::timestamptz, '07', customer_id, aid, 30000000, 0, 0, 30000000, 'Y', sim.staff('CAGE', property_code, aid) FROM gen.plant WHERE j > 5
UNION ALL SELECT aid * 100 + 4, d, property_code, (d + interval '13 hours 45 minutes')::timestamptz, '03', customer_id, aid, 0, 29800000, 29800000, 0, 'Y', sim.staff('CAGE', property_code, aid) FROM gen.plant WHERE j > 5;
CALL sim.settle_markers(DATE '2025-01-01', sim.as_of() - 1);
CALL sim.expire_tickets(DATE '2025-01-01', sim.as_of() - 1);
\echo '   카지노 마감'
CALL sim.count_casino(DATE '2025-01-01', sim.as_of() - 1);
SELECT casino.fn_confirm_day(DATE '2025-01-01', sim.as_of() - 1, NULL, 'SYSTEM');
UPDATE casino.casino_day SET confirmed_by = sim.staff('CASINO_MANAGER', property_code, business_date - DATE '2020-01-01');
UPDATE casino.variance SET variance_status = '04', explanation = '계수 영상을 확인해 권종 분류 착오로 결론', reason_code = '01' WHERE variance_status = '03' AND business_date < sim.as_of() - 14;

-- ============================================================================
-- 9. 호텔 2년: 하루씩 퇴실 → 정비 → 예약 → 입실
-- ============================================================================
\echo '5. 호텔 투숙'
-- 이후 단계가 쓰는 인덱스를 먼저 만든다(06 과 이름이 같아 중복되지 않는다)
CREATE INDEX IF NOT EXISTS ix_reservation_room_type_id_arrival_date ON hotel.reservation (room_type_id, arrival_date) WHERE reservation_status IN ('01','02');
CREATE INDEX IF NOT EXISTS ix_reservation_property_code_arrival_date ON hotel.reservation (property_code, arrival_date);
CREATE UNIQUE INDEX IF NOT EXISTS ix_stay_room_id ON hotel.stay (room_id) WHERE stay_status = '01';
CREATE INDEX IF NOT EXISTS ix_folio_stay_id ON hotel.folio (stay_id);
CREATE INDEX IF NOT EXISTS ix_housekeeping_task_business_date_task_status ON hotel.housekeeping_task (business_date, task_status);
CREATE INDEX IF NOT EXISTS ix_reservation_customer_id ON hotel.reservation (customer_id);
DO $$ DECLARE d date; BEGIN
    FOR d IN SELECT generate_series(DATE '2025-01-01', sim.as_of() - 1, interval '1 day')::date LOOP
        CALL sim.hotel_depart(d); CALL sim.clean_rooms(d);
        IF d = sim.as_of() - 5 THEN   -- 닷새 전부터 손보고 있는 객실
            WITH broken AS (UPDATE hotel.room SET room_status = '04', status_changed_at = d::timestamptz WHERE room_id IN (SELECT DISTINCT ON (property_code) room_id FROM hotel.room WHERE room_status = '01' ORDER BY property_code, room_type_id, room_no DESC) RETURNING room_id)
            INSERT INTO hotel.housekeeping_task (room_id, business_date, task_type, assignee_name, task_status) SELECT room_id, d, '02', '시설관리', '01' FROM broken;
        END IF;
        CALL sim.hotel_book(d); CALL sim.hotel_arrive(d);
        PERFORM hotel.fn_process_no_shows(d);
        COMMIT;   -- 날마다 끊어야 지난 행 버전이 정리되어 뒤로 갈수록 느려지지 않는다
    END LOOP;
END $$;
CALL sim.approve_comps(DATE '2025-01-01', sim.as_of() - 1);
ANALYZE hotel.reservation; ANALYZE hotel.stay; ANALYZE hotel.folio;
\echo '   객실료와 부대업장'
SELECT hotel.fn_post_room_charges(DATE '2025-01-01', sim.as_of() - 1);
CALL sim.facility_sales(DATE '2025-01-01', sim.as_of() - 1);
ANALYZE hotel.folio_line; ANALYZE resort.facility_sale;
CALL sim.settle_folios(DATE '2025-01-01', sim.as_of() - 1);
ANALYZE hotel.folio_line;
\echo '   야간감사'
SELECT hotel.fn_complete_audit(DATE '2025-01-01', sim.as_of() - 1, NULL, 'NIGHT_AUDIT');
UPDATE hotel.night_audit SET auditor_user_id = sim.staff('NIGHT_AUDIT', property_code, business_date - DATE '2020-01-01');
SELECT integration.fn_build_card_settlement(DATE '2025-01-01', sim.as_of() - 1);

-- ============================================================================
-- 10. 인사
-- ============================================================================
\echo '6. 근무와 급여'
-- 주 52시간을 넘긴 열두 명
CREATE TABLE sim.overwork AS SELECT employee_id, date_trunc('week', sim.as_of())::date - 7 * (1 + (row_number() OVER (ORDER BY hashint8extended(employee_id, 3)) % 9))::int AS monday
  FROM (SELECT * FROM hr.employee e JOIN hr.department d USING (department_id) WHERE d.segment_code <> '04' AND e.employee_status = '01' ORDER BY hashint8extended(employee_id, 3) LIMIT 12) x;
CALL sim.work_days(DATE '2025-01-01', sim.as_of() - 1);
ANALYZE hr.work_schedule;
SELECT hr.fn_build_payroll(DATE '2025-01-01', (date_trunc('month', sim.as_of()) - interval '1 month')::date);
INSERT INTO hr.leave_request (employee_id, leave_type, start_date, end_date, leave_status, requested_at, decided_by)
SELECT employee_id, CASE WHEN sim.u(k, 231) < 0.86 THEN '01' WHEN sim.u(k, 231) < 0.95 THEN '02' ELSE '03' END, work_date, work_date, '02', (work_date - 3 - (sim.u(k, 232) * 12)::int + interval '10 hours')::timestamptz, sim.staff('HR', 'ICN', k)
  FROM (SELECT employee_id, work_date, employee_id * 100000 + (work_date - DATE '2020-01-01') AS k FROM hr.work_schedule WHERE attendance_status = '04') x ORDER BY work_date, employee_id;
INSERT INTO hr.leave_request (employee_id, leave_type, start_date, end_date, leave_status, requested_at) SELECT employee_id, '01', sim.as_of() + 5 + (employee_id % 20)::int, sim.as_of() + 5 + (employee_id % 20)::int + (employee_id % 3)::int, '01', (sim.as_of() - (employee_id % 4)::int + interval '11 hours')::timestamptz FROM hr.employee WHERE employee_status = '01' AND employee_id % 37 = 5;
INSERT INTO hr.training (employee_id, course_code, completed_date, valid_until)
SELECT e.employee_id, c.course, x.d, x.d + 365 FROM hr.employee e CROSS JOIN (VALUES ('01', true), ('02', true), ('03', false), ('04', false), ('05', false)) c(course, casino_only)
  CROSS JOIN LATERAL (SELECT e.employee_id * 10 + c.course::int AS k) z CROSS JOIN LATERAL (SELECT sim.as_of() - 365 * y - CASE WHEN sim.u(z.k, 241) < 0.05 AND y = 0 THEN 366 + (sim.u(z.k, 242) * 60)::int ELSE 5 + (sim.u(z.k * 10 + y, 243) * 345)::int END AS d FROM generate_series(0, 1) y WHERE NOT (sim.u(z.k, 241) < 0.05 AND y = 1)) x
 WHERE (NOT c.casino_only OR e.casino_staff_yn = 'Y') AND e.employee_status = '01' AND x.d >= e.hired_date ORDER BY x.d, e.employee_id ON CONFLICT DO NOTHING;

-- ============================================================================
-- 11. 준법: CTR, 의심거래, 기금, 감독기관 보고, 검사
-- ============================================================================
\echo '7. 준법 보고'
SELECT compliance.fn_build_ctr(DATE '2025-01-01', sim.as_of() - 1);
UPDATE compliance.ctr_report r SET report_status = '03', submitted_at = x.at, accepted_at = x.at + interval '3 seconds', receipt_no = 'KF' || to_char(x.at, 'YYMMDD') || lpad(ctr_id::text, 8, '0')
  FROM (SELECT ctr_id AS id, (business_date + 1 + (sim.u(ctr_id, 251) * 3)::int + interval '10 hours' + make_interval(mins => (sim.u(ctr_id, 252) * 400)::int))::timestamptz AS at FROM compliance.ctr_report) x WHERE x.id = r.ctr_id AND x.at < sim.as_of() - 1;
-- 반려 두 건: 고객 직업이 비어 있어 다시 보내야 한다. 처음 보고하는 고객 가운데서 고른다
UPDATE compliance.ctr_report SET report_status = '04', accepted_at = NULL, receipt_no = NULL WHERE ctr_id IN (SELECT r.ctr_id FROM compliance.ctr_report r WHERE r.report_status = '03' AND r.business_date >= sim.as_of() - 8
   AND NOT EXISTS (SELECT 1 FROM compliance.ctr_report x WHERE x.customer_id = r.customer_id AND x.ctr_id <> r.ctr_id) ORDER BY r.business_date DESC, r.ctr_id LIMIT 2);
-- 접수된 보고가 있는 고객은 직업을 이미 확인했다
UPDATE customer.customer c SET occupation = CASE WHEN r.sent_back THEN NULL ELSE '자영업' END FROM (SELECT customer_id, bool_or(report_status = '04') AS sent_back FROM compliance.ctr_report WHERE report_status IN ('03','04') GROUP BY 1) r
 WHERE r.customer_id = c.customer_id AND (r.sent_back OR c.occupation IS NULL);
SELECT compliance.fn_scan_aml(DATE '2025-01-01', sim.as_of() - 1);
UPDATE compliance.aml_alert a SET alert_status = CASE WHEN x.report THEN '02' ELSE '03' END, decided_by = sim.staff('COMPLIANCE', 'ICN', alert_id), decided_at = (business_date + 2 + (sim.u(alert_id, 262) * 4)::int + interval '15 hours')::timestamptz,
       decision_note = CASE WHEN x.report THEN '자금 출처 설명이 거래 규모와 맞지 않아 보고하기로 함' ELSE '사업소득 증빙을 확인했고 평소 거래 규모와 같음' END
  FROM (SELECT alert_id AS id, sim.u(alert_id, 261) < 0.38 OR row_number() OVER (ORDER BY business_date DESC, alert_id) = 1 AS report FROM compliance.aml_alert WHERE business_date < sim.as_of() - 12) x WHERE x.id = a.alert_id;
INSERT INTO compliance.str_report (report_no, alert_id, company_code, customer_id, decided_date, due_date, summary, report_status, submitted_at, accepted_at, receipt_no)
SELECT 'STR' || p.company_code || to_char(a.decided_at, 'YYMMDD') || '-' || lpad(a.alert_id::text, 5, '0'), a.alert_id, p.company_code, a.customer_id, a.decided_at::date, common.fn_add_business_days(a.decided_at::date, 3), a.detail, '03', a.decided_at + interval '20 hours', a.decided_at + interval '20 hours 3 seconds', 'KS' || to_char(a.decided_at, 'YYMMDD') || lpad(a.alert_id::text, 8, '0')
  FROM compliance.aml_alert a JOIN resort.property p USING (property_code) WHERE a.alert_status = '02' ORDER BY a.decided_at, a.alert_id;
SELECT compliance.fn_accrue_levy(DATE '2025-01-01', DATE '2025-12-31'), compliance.fn_accrue_levy(DATE '2026-01-01', sim.as_of() - 1);
SELECT compliance.fn_build_monthly_report(DATE '2025-01-01', (date_trunc('month', sim.as_of()) - interval '1 month')::date);
UPDATE compliance.regulatory_report SET report_status = '03', submitted_at = (report_month + interval '1 month 4 days 14 hours')::timestamptz, accepted_at = (report_month + interval '1 month 4 days 14 hours 2 seconds')::timestamptz, receipt_no = 'RG' || to_char(report_month, 'YYMM') || lpad(report_id::text, 6, '0');
INSERT INTO compliance.inspection (property_code, target_type, machine_id, inspected_date, valid_until, inspector_name, inspection_result, remark)
SELECT property_code, '01', machine_id, inspection_valid_until - 1096, inspection_valid_until, '카지노기구 검사기관(가상)', '01', NULL FROM casino.gaming_machine
UNION ALL SELECT property_code, '02', NULL, issued_date, valid_until, authority_name, '01', '전산시설 정기검사' FROM resort.license WHERE license_type = '04'
UNION ALL SELECT p.property_code, v.t, NULL, (m + interval '9 days')::date, (m + interval '6 months 8 days')::date, '자체 점검반', CASE WHEN p.property_code = 'PUS' AND v.t = '03' AND m = DATE '2026-07-01' THEN '03' ELSE '01' END, CASE WHEN p.property_code = 'PUS' AND v.t = '03' AND m = DATE '2026-07-01' THEN '새로 놓은 테이블 한 대를 비추는 카메라가 없음. 보완 예정' ELSE v.note END
  FROM resort.property p CROSS JOIN generate_series(DATE '2025-01-01', DATE '2026-07-01', interval '6 months') m CROSS JOIN (VALUES ('03', '카메라 화각과 녹화 상태'), ('04', '출입문 잠금장치, 투명 계산대, 녹화 장비')) v(t, note) ORDER BY 4, 1;

-- ============================================================================
-- 12. 오늘: 오후 3시까지 영업한 상태
-- ============================================================================
\echo '8. 오늘 영업'
CALL sim.expire_tickets(sim.as_of(), sim.as_of());
CALL sim.open_casino(sim.as_of());
CALL sim.casino_play(sim.as_of(), sim.as_of(), 0, 9);
CALL sim.settle_markers(sim.as_of(), sim.as_of());
CALL sim.hotel_depart(sim.as_of(), 0.85);
CALL sim.settle_folios(sim.as_of(), sim.as_of());
CALL sim.clean_rooms(sim.as_of(), 0.70);
CALL sim.hotel_book(sim.as_of());
CALL sim.approve_comps(sim.as_of(), sim.as_of());
CALL sim.hotel_arrive(sim.as_of(), 0.35);
SELECT hotel.fn_roll_ledger(sim.as_of(), sim.as_of());
SELECT casino.fn_refresh_table_day(sim.as_of(), sim.as_of());
SELECT cage.fn_refresh_cage_day(sim.as_of(), sim.as_of());
DO $$ BEGIN FOR i IN 1 .. 60 LOOP CALL sim.hotel_book(sim.as_of() + i, 0.86 * (1 - i / 72.0)); END LOOP; END $$;

-- ============================================================================
-- 13. 서베일런스
-- ============================================================================
\echo '9. 서베일런스'
CALL sim.machine_events(DATE '2025-01-01', sim.as_of() - 1);
CALL sim.recordings(DATE '2025-01-01', sim.as_of() - 1);
ANALYZE integration.machine_event; ANALYZE surveillance.camera_outage;
CALL sim.surveillance_alerts(DATE '2025-01-01', sim.as_of() - 1);
CALL sim.surveillance_alerts(sim.as_of(), sim.as_of(), (sim.as_of() + interval '15 hours')::timestamptz);
UPDATE surveillance.camera SET camera_status = '02' WHERE camera_id = (SELECT max(camera_id) FROM surveillance.camera WHERE scene_code = '05' AND property_code = 'ICN');
INSERT INTO surveillance.camera_outage (camera_id, business_date, started_at, cause_code, remark) SELECT camera_id, sim.as_of(), (sim.as_of() + interval '9 hours 12 minutes')::timestamptz, '01', '복구 중' FROM surveillance.camera WHERE camera_status = '02';
-- 지난 알림은 처리했고, 어제와 오늘 것은 남아 있다. 모니터링에서 찾은 것과 계수 차이는 사건으로 넘어가는 일이 많다
UPDATE surveillance.alert a SET alert_status = CASE WHEN sim.u(alert_id, 271) < CASE alert_type WHEN '07' THEN 0.42 WHEN '03' THEN 0.7 WHEN '01' THEN 0.12 WHEN '04' THEN 0.10 WHEN '02' THEN 0.03 ELSE 0 END THEN '03' ELSE '04' END,
       handled_by = sim.staff('SURVEILLANCE', property_code, alert_id), handled_at = alert_at + make_interval(mins => 3 + (sim.u(alert_id, 272) * 50)::int),
       handle_note = CASE alert_type WHEN '01' THEN '입장 전에 안내하고 돌려보냄' WHEN '02' THEN '영상 확인. 고액 고객 한 명의 결과로 정상' WHEN '03' THEN '계수 영상 확인' WHEN '04' THEN '정비 기사 확인, 작업번호 누락' WHEN '05' THEN '지급 절차 정상' WHEN '06' THEN '복구 확인' ELSE '영상 확인, 정상 진행' END
 WHERE a.business_date < sim.as_of() - 1;
INSERT INTO surveillance.incident (incident_no, property_code, business_date, occurred_at, incident_type, severity, alert_id, table_id, machine_id, customer_id, loss_amount, recovered_amount, summary, incident_status, assigned_to, police_reported_yn, closed_at, conclusion)
SELECT 'IC' || property_code || to_char(business_date, 'YYMMDD') || '-' || lpad((row_number() OVER (PARTITION BY property_code, business_date ORDER BY alert_id))::text, 2, '0'), property_code, business_date, alert_at, ty, severity, alert_id, table_id, machine_id, customer_id, loss,
       CASE WHEN sim.u(alert_id, 283) < 0.6 THEN loss WHEN sim.u(alert_id, 283) < 0.75 THEN round(loss / 2, -4) ELSE 0 END, title, CASE WHEN old THEN '03' WHEN sim.u(alert_id, 284) < 0.5 THEN '02' ELSE '01' END, sim.staff('SURVEILLANCE', property_code, alert_id), CASE WHEN ty IN ('01','02','06') AND sim.u(alert_id, 285) < 0.15 THEN 'Y' ELSE 'N' END,
       CASE WHEN old THEN alert_at + make_interval(days => 1 + (sim.u(alert_id, 286) * 9)::int) END, CASE WHEN old THEN CASE ty WHEN '01' THEN '영상에서 부정행위를 확인하지 못해 주의 고객으로만 등록' WHEN '02' THEN '칩스를 주운 고객이 돌려줌' WHEN '03' THEN '딜러 착오. 다시 교육함' WHEN '05' THEN '119 이송 후 회복' WHEN '06' THEN '양쪽 고객을 분리하고 퇴장 안내' WHEN '07' THEN '입장 차단' WHEN '08' THEN '계수 착오로 확인' ELSE '정비 절차 재안내' END END
  FROM (SELECT a.*, business_date < sim.as_of() - 12 AS old, CASE alert_type WHEN '01' THEN '07' WHEN '03' THEN '08' WHEN '04' THEN '09' WHEN '02' THEN '01' ELSE CASE WHEN title LIKE '베팅%' THEN '01' WHEN title LIKE '딜러%' THEN '03' WHEN title LIKE '고객끼리%' THEN '01' WHEN title LIKE '바닥%' THEN '02' WHEN title LIKE '고객이%' THEN '05' ELSE '06' END END AS ty,
               CASE WHEN alert_type = '07' AND (title LIKE '베팅%' OR title LIKE '딜러%' OR title LIKE '바닥%') THEN round((100000 + 4000000 * power(sim.u(alert_id, 281), 3))::numeric, -4) ELSE 0 END AS loss FROM surveillance.alert a WHERE alert_status = '03') x ORDER BY alert_at;
INSERT INTO surveillance.incident_action (incident_id, action_at, action_type, note, acted_by)
SELECT i.incident_id, i.occurred_at + v.after, v.ty, v.note, i.assigned_to FROM surveillance.incident i
 CROSS JOIN LATERAL (VALUES ('01', '사건을 접수함', interval '10 minutes', true), ('02', '해당 카메라 영상을 앞뒤 30분 확인', interval '40 minutes', i.incident_status <> '01'), ('04', '영상 구간을 보존함', interval '55 minutes', i.incident_status <> '01'), ('05', '관할 경찰서에 신고', interval '2 hours', i.police_reported_yn = 'Y' AND i.incident_status <> '01'), ('06', '조사를 마치고 종결', COALESCE(i.closed_at - i.occurred_at, interval '0'), i.incident_status = '03')) v(ty, note, after, yes) WHERE v.yes ORDER BY 2;
INSERT INTO surveillance.evidence (incident_id, camera_id, business_date, clip_from, clip_to, file_name, file_hash, hold_until, evidence_status, stored_by, stored_at)
SELECT i.incident_id, c.camera_id, i.business_date, i.occurred_at - interval '30 minutes', i.occurred_at + interval '30 minutes', i.incident_no || '_' || c.camera_no || '.mp4', encode(sha256((i.incident_no || c.camera_no)::bytea), 'hex'), i.business_date + 365, CASE WHEN i.business_date + 365 < sim.as_of() THEN '02' ELSE '01' END, i.assigned_to, i.occurred_at + interval '55 minutes'
  FROM surveillance.incident i JOIN surveillance.alert a USING (alert_id) JOIN surveillance.camera c ON c.camera_id = COALESCE(a.camera_id, (SELECT min(camera_id) FROM surveillance.camera z WHERE z.property_code = i.property_code)) WHERE i.incident_status <> '01' ORDER BY i.incident_id;
-- 사건에 묶인 녹화물과 지난 30일만 남긴다
INSERT INTO surveillance.recording (camera_id, business_date, control_no, size_gb, expires_on, recording_status)
SELECT DISTINCT ON (e.camera_id, e.business_date) e.camera_id, e.business_date, c.camera_no || '-' || to_char(e.business_date, 'MMDD') || '0600-' || to_char(e.business_date, 'YYYY'), 45, e.business_date + 30, '02' FROM surveillance.evidence e JOIN surveillance.camera c USING (camera_id) WHERE e.evidence_status = '01' ON CONFLICT (camera_id, business_date) DO UPDATE SET recording_status = '02';
DELETE FROM surveillance.recording WHERE recording_status = '01' AND expires_on < sim.as_of();
INSERT INTO surveillance.recording_disposal (property_code, disposed_date, recorded_date, recording_count, size_gb, disposed_by)
SELECT c.property_code, d::date + 30, d::date, count(*), round(count(*) * 48.5, 1), 'SYSTEM' FROM surveillance.camera c CROSS JOIN generate_series(DATE '2025-01-01', sim.as_of() - 31, interval '1 day') d GROUP BY 1, 2, 3;
INSERT INTO surveillance.footage_request (request_no, property_code, requester_type, requester_name, purpose, document_no, received_date, due_date, camera_id, footage_from, footage_to, masking_yn, request_status, provided_type, decided_by, decided_at, decision_reason)
SELECT 'FR' || to_char(d, 'YYMMDD') || '-' || lpad(n::text, 3, '0'), property_code, ty, CASE ty WHEN '01' THEN sim.fname('CHN', n) WHEN '02' THEN region_name || ' 경찰서' WHEN '03' THEN '감독기관 점검반' ELSE '내부감사팀' END, (ARRAY['잃어버린 가방이 찍힌 시각 확인','사건 수사에 필요한 영상 확보','영업준칙 이행 점검','계수 절차 확인'])[ty::int],
       CASE WHEN ty IN ('02','03') THEN '제' || to_char(d, 'YYYY') || '-' || (1000 + n * 7) || '호' END, d, d + 10, camera_id, (d - 2 + interval '14 hours')::timestamptz, (d - 2 + interval '15 hours')::timestamptz, CASE WHEN ty = '01' THEN 'Y' ELSE 'N' END, st, CASE WHEN st = '02' THEN CASE WHEN ty = '02' THEN '02' ELSE '01' END END,
       CASE WHEN st <> '01' THEN sim.staff('SURVEILLANCE', property_code, n) END, CASE WHEN st <> '01' THEN (d + 1 + (sim.u(n, 294) * 7)::int + interval '16 hours')::timestamptz END, CASE st WHEN '03' THEN '보관기간이 지나 파기한 영상' WHEN '02' THEN '본인과 근거 문서 확인' END
  FROM (SELECT n, sim.as_of() - (n * 2.8 * (0.6 + 0.8 * sim.u(n, 291)))::int AS d, (ARRAY['01','01','02','02','03','04'])[1 + floor(sim.u(n, 292) * 6)::int] AS ty, CASE WHEN n <= 4 THEN '01' WHEN sim.u(n, 293) < 0.12 THEN '03' ELSE '02' END AS st, (ARRAY['ICN','ICN','SEL','PUS','CJU'])[1 + n % 5] AS property_code FROM generate_series(1, 240) n) x
  JOIN resort.property p USING (property_code) CROSS JOIN LATERAL (SELECT camera_id FROM surveillance.camera c WHERE c.property_code = x.property_code ORDER BY hashint8extended(c.camera_id, x.n) LIMIT 1) c WHERE d >= DATE '2025-01-03' ORDER BY d, n;

-- ============================================================================
-- 14. 회계와 DW
-- ============================================================================
\echo '10. 전표와 DW'
SELECT accounting.fn_post_day(DATE '2025-01-01', sim.as_of() - 1);
ANALYZE accounting.journal_entry;
SELECT dw.fn_load(DATE '2025-01-01', sim.as_of() - 1);
SELECT dw.fn_build_labor_month(DATE '2025-01-01', (date_trunc('month', sim.as_of()) - interval '1 month')::date);
SELECT m::date AS month, dw.fn_build_customer_value(m::date) AS customers FROM generate_series(DATE '2025-12-01', date_trunc('month', sim.as_of()) - interval '1 month', interval '1 month') m;
INSERT INTO resort.kpi_target (property_code, target_month, kpi_code, target_value)
SELECT property_code, m, code, round((base * (0.96 + 0.13 * sim.u(k, 301)))::numeric, CASE WHEN code = 'VISITS' THEN -1 ELSE -6 END)
  FROM (SELECT p.property_code, m::date AS m, v.code, (to_char(m, 'YYMM')::bigint * 100 + p.sort_order * 10 + v.n) AS k,
               COALESCE((SELECT CASE v.code WHEN 'CASINO_WIN' THEN sum(gross_amount) FILTER (WHERE revenue_type IN ('01','02')) WHEN 'ROOM_REVENUE' THEN sum(gross_amount) FILTER (WHERE revenue_type = '03') WHEN 'FACILITY_SALES' THEN sum(gross_amount) FILTER (WHERE revenue_type IN ('04','05')) ELSE NULL END
                           FROM dw.fact_revenue_day f WHERE f.property_code = p.property_code AND f.date_key >= DATE '2025-12-01' AND f.date_key < DATE '2026-12-01') / 12,
                        (SELECT sum(visit_count) FROM dw.fact_visit_day f WHERE f.property_code = p.property_code AND f.date_key >= DATE '2025-12-01' AND f.date_key < DATE '2026-12-01') / 12.0) * (SELECT avg(demand_index) FROM common.calendar c WHERE date_trunc('month', c.calendar_date) = m)
               * CASE WHEN extract(year FROM m) = 2025 THEN 0.94 WHEN extract(year FROM m) = 2027 THEN 1.05 ELSE 1 END AS base
          FROM resort.property p CROSS JOIN generate_series(DATE '2025-01-01', DATE '2027-06-01', interval '1 month') m CROSS JOIN (VALUES ('CASINO_WIN', 1), ('ROOM_REVENUE', 2), ('FACILITY_SALES', 3), ('VISITS', 4)) v(code, n) WHERE v.code <> 'ROOM_REVENUE' OR p.hotel_yn = 'Y') x WHERE base IS NOT NULL;
DO $$ DECLARE d date; BEGIN FOR d IN SELECT generate_series(sim.as_of() - 60, sim.as_of() - 1, interval '1 day')::date LOOP PERFORM dw.fn_check_quality(d); END LOOP; END $$;

-- ============================================================================
-- 15. 외부 연동 이력. 재시도 중이거나 멈춘 전문을 몇 건 남긴다
-- ============================================================================
\echo '11. 외부 연동'
CALL sim.past_messages(DATE '2025-01-01', sim.as_of() - 1);
UPDATE integration.message SET message_status = '04', attempt_count = 1, completed_at = NULL, response_code = 'E102', response_message = '필수 항목 누락: 고객 직업', receipt_no = NULL WHERE interface_code = 'FIU-CTR' AND source_id IN (SELECT ctr_id FROM compliance.ctr_report WHERE report_status = '04');
UPDATE integration.message SET message_status = '04', attempt_count = 5, completed_at = NULL, response_code = 'TIMEOUT', response_message = '응답 시간을 넘겼습니다' WHERE message_key = 'CARD-PUS-' || (sim.as_of() - 1);
UPDATE integration.message SET message_status = '03', attempt_count = 2, completed_at = NULL, next_attempt_at = now(), response_code = 'E503', response_message = '상대 시스템 점검중' WHERE message_key = 'INV-ICN-' || (sim.as_of() - 1);
DELETE FROM integration.message_attempt a USING integration.message m WHERE a.message_id = m.message_id AND m.message_status <> '02';
INSERT INTO integration.message_attempt (attempted_at, message_id, attempt_no, elapsed_ms, result_code, result_message)
SELECT m.created_at + make_interval(mins => (n - 1) * i.retry_minutes), m.message_id, n, CASE m.response_code WHEN 'TIMEOUT' THEN i.timeout_ms ELSE 240 END, m.response_code, m.response_message FROM integration.message m JOIN integration.interface i USING (interface_code) CROSS JOIN LATERAL generate_series(1, m.attempt_count) n WHERE m.message_status <> '02';
CREATE INDEX IF NOT EXISTS ix_message_message_key ON integration.message (message_key);

-- ============================================================================
-- 16. 고객 사이트, 응대, 접근기록, 배치 이력
-- ============================================================================
\echo '12. 고객 사이트와 기록'
INSERT INTO digital.online_account (customer_id, login_id, joined_at, last_login_at)
SELECT k, 'guest' || k, j, j + (sim.as_of()::timestamptz - j) * sim.u(k, 312)
  -- 첫 홈페이지 예약보다 먼저 가입한 것으로 맞춘다
  FROM (SELECT k, LEAST((reg + CASE WHEN casino THEN (sim.u(k, 311) * (sim.as_of() - 1 - reg))::int ELSE 0 END + interval '20 hours')::timestamptz, b.first_booking) AS j
          FROM gen.cust LEFT JOIN (SELECT customer_id, min(booked_at) AS first_booking FROM hotel.reservation WHERE channel_code = '01' GROUP BY 1) b ON b.customer_id = k WHERE NOT dormant AND sim.is_online(k)) x ORDER BY j, k;
INSERT INTO digital.login_history (attempted_at, account_id, access_channel, client_ip, success_yn)
SELECT at, account_id, CASE WHEN sim.u(h, 322) < 0.72 THEN '02' ELSE '01' END, ('10.' || (h % 200) || '.' || (h % 251) || '.' || (h % 241))::inet, CASE WHEN sim.u(h, 323) < 0.03 THEN 'N' ELSE 'Y' END
  FROM (SELECT a.account_id, a.account_id * 100 + n AS h, GREATEST(a.joined_at, TIMESTAMPTZ '2025-01-01') + (sim.as_of()::timestamptz - GREATEST(a.joined_at, TIMESTAMPTZ '2025-01-01')) * sim.u(a.account_id * 100 + n, 321) AS at FROM digital.online_account a CROSS JOIN LATERAL generate_series(1, 1 + (26 * power(sim.u(a.account_id, 320), 2))::int) n) x ORDER BY at;
INSERT INTO digital.inquiry (customer_id, inquiry_category, title, body, asked_at, inquiry_status, answer, answered_at, answered_by)
SELECT customer_id, cat, t.title, t.body, at, CASE WHEN at < sim.as_of() - 1 THEN '02' ELSE '01' END, CASE WHEN at < sim.as_of() - 1 THEN t.answer END, CASE WHEN at < sim.as_of() - 1 THEN at + make_interval(hours => 2 + (sim.u(n, 334) * 20)::int) END, CASE WHEN at < sim.as_of() - 1 THEN sim.staff('HOST', 'ICN', n) END
  FROM (SELECT n, a.customer_id, (ARRAY['01','01','01','02','03','04'])[1 + floor(sim.u(n, 331) * 6)::int] AS cat, GREATEST(sim.as_of()::timestamptz - make_interval(mins => (sim.u(n, 332) * CASE WHEN n <= 6 THEN 1300 ELSE 1040000 END)::int), a.joined_at + interval '1 hour') AS at
          FROM generate_series(1, GREATEST(60, (9000 * :sf)::int)) n JOIN digital.online_account a ON a.account_id = 1 + floor(sim.u(n, 333) * (SELECT count(*) FROM digital.online_account))::bigint) x
  CROSS JOIN LATERAL (VALUES ('01', '체크인 시간을 앞당길 수 있나요?', '비행기가 아침에 도착합니다. 오전에 들어갈 수 있을까요?', '객실 정비가 끝나면 오후 1시부터 들어가실 수 있습니다. 짐은 도착하시는 대로 맡아 드립니다.'), ('02', '포인트가 보이지 않습니다', '지난주에 이용했는데 포인트가 그대로입니다.', '이용하신 다음 날 아침에 쌓입니다. 확인해 보니 정상으로 들어와 있습니다.'),
       ('03', '영주권자도 들어갈 수 있나요?', '한국 여권과 일본 영주권이 있습니다.', '해외이주자는 들어가실 수 있습니다. 여권과 영주권 증명을 함께 가져와 주세요.'), ('04', '내 정보를 지우고 싶습니다', '더 이용하지 않으려고 합니다.', '탈퇴 처리했습니다. 거래 기록은 법에서 정한 기간이 지난 뒤 지웁니다.')) t(c, title, body, answer) WHERE t.c = x.cat ORDER BY at;
INSERT INTO customer.service_note (customer_id, contact_at, channel_code, category_code, summary, handler_user_id)
SELECT customer_id, admitted_at + interval '40 minutes', (ARRAY['01','01','01','02'])[1 + floor(sim.u(k, 342) * 4)::int], cat, (ARRAY['객실 업그레이드를 물어봄','테이블 대기 시간이 길다고 말함','공항 이동 차량을 요청','휴대폰을 두고 감. 안전관리팀에서 보관','다음 방문 일정을 확인하고 좌석을 잡아 둠'])[cat::int], sim.staff('HOST', property_code, k)
  FROM (SELECT admission_id AS k, customer_id, admitted_at, property_code, lpad((1 + floor(sim.u(admission_id, 341) * 5))::int::text, 2, '0') AS cat FROM casino.admission WHERE decision = '01' AND business_date < sim.as_of() AND sim.u(admission_id, 340) < 0.05) x ORDER BY admitted_at;
INSERT INTO audit.personal_data_access_log (accessed_at, user_id, customer_id, access_type, purpose_code, menu_code, client_ip)
SELECT at, usr, customer_id, '01', why, menu, ('10.20.' || (hashtext(usr) & 127) || '.' || (hashtext(usr) >> 8 & 127))::inet FROM (
    SELECT txn_at AS at, cashier_user_id AS usr, customer_id, '02' AS why, 'cage' AS menu FROM cage.cage_transaction WHERE kyc_checked_yn = 'Y' AND cashier_user_id <> 'KIOSK' AND business_date < sim.as_of()
    UNION ALL SELECT check_in_at, checked_in_by, customer_id, '03', 'hotel' FROM hotel.stay WHERE check_in_date < sim.as_of()
    UNION ALL SELECT admitted_at, checked_by, customer_id, '01', 'admission' FROM casino.admission WHERE customer_id IS NOT NULL AND business_date < sim.as_of() AND sim.u(admission_id, 350) < 0.15
    UNION ALL SELECT decided_at, decided_by, customer_id, '04', 'compliance' FROM compliance.aml_alert WHERE decided_at IS NOT NULL) x ORDER BY at;
-- 더 민감한 접근: 보고서를 고치려고 연 신분증 번호, 신청을 받아 연 영상, 그리고 한밤에 고객정보를 연 전산 담당자
INSERT INTO audit.personal_data_access_log (accessed_at, user_id, customer_id, access_type, purpose_code, menu_code, client_ip)
SELECT at, usr, customer_id, ty, why, menu, ('10.20.' || (hashtext(usr) & 127) || '.' || (hashtext(usr) >> 8 & 127))::inet FROM (
    SELECT submitted_at - interval '8 minutes' AS at, sim.staff('COMPLIANCE', 'ICN', ctr_id) AS usr, customer_id, '02' AS ty, '04' AS why, 'compliance' AS menu FROM compliance.ctr_report WHERE submitted_at IS NOT NULL AND sim.u(ctr_id, 351) < 0.004
    UNION ALL SELECT decided_at - interval '20 minutes', decided_by, NULL, '04', '05', 'surveillance' FROM surveillance.footage_request WHERE request_status = '02'
    UNION ALL SELECT (sim.as_of() - 9 + interval '1 day 2 hours' + make_interval(mins => n * 3))::timestamptz, sim.staff('IT_OPS', 'ICN', 1), 1 + n * 97, '01', '06', 'guests' FROM generate_series(1, 14) n) x WHERE at < sim.as_of() ORDER BY at;
INSERT INTO audit.audit_log (logged_at, user_id, action_type, target_schema, target_table, target_key, client_ip, app_name)
SELECT at, usr, act, sch, tab, key, ('10.20.' || (hashtext(usr) & 127) || '.' || (hashtext(usr) >> 8 & 127))::inet, 'casino-web' FROM (
    SELECT w.clock_in_at + interval '6 minutes' AS at, u.user_id AS usr, 'LOGIN' AS act, 'common' AS sch, 'app_user' AS tab, u.user_id::text AS key FROM hr.work_schedule w JOIN common.app_user u USING (employee_id) WHERE w.clock_in_at IS NOT NULL
    UNION ALL SELECT decided_at, decided_by, 'APPROVE', 'pricing', 'price_change', change_id::text FROM pricing.price_change WHERE decided_at IS NOT NULL
    UNION ALL SELECT confirmed_at, confirmed_by, 'APPROVE', 'casino', 'casino_day', property_code || ':' || business_date FROM casino.casino_day WHERE close_status = '03'
    UNION ALL SELECT completed_at, auditor_user_id, 'APPROVE', 'hotel', 'night_audit', audit_id::text FROM hotel.night_audit WHERE audit_status = '02') x ORDER BY at;
INSERT INTO audit.audit_log (logged_at, user_id, action_type, target_schema, target_table, target_key, customer_id, app_name, before_data, after_data)
SELECT at, usr, 'UPDATE', sch, tab, key, customer_id, 'casino-web', b, a FROM (
    SELECT (valid_to + 1 + interval '9 hours')::timestamptz AS at, 'SYSTEM' AS usr, 'pricing' AS sch, 'price_agreement' AS tab, agreement_id::text AS key, NULL::bigint AS customer_id, jsonb_build_object('unit_price', unit_price, 'valid_to', NULL) AS b, jsonb_build_object('unit_price', unit_price, 'valid_to', valid_to) AS a FROM pricing.price_agreement WHERE valid_to IS NOT NULL
    UNION ALL SELECT released_at, COALESCE(released_by, 'SYSTEM'), 'customer', 'exclusion', exclusion_id::text, customer_id, jsonb_build_object('exclusion_status', '01'), jsonb_build_object('exclusion_status', '02', 'released_by', released_by) FROM customer.exclusion WHERE released_at IS NOT NULL
    UNION ALL SELECT (sim.as_of() - 20 - (table_id * 13 % 300)::int + interval '11 hours')::timestamptz, sim.staff('CASINO_MANAGER', property_code, table_id), 'casino', 'gaming_table', table_id::text, NULL, jsonb_build_object('min_bet', min_bet * 2, 'max_bet', max_bet), jsonb_build_object('min_bet', min_bet, 'max_bet', max_bet) FROM casino.gaming_table WHERE table_id % 7 = 3) x WHERE at < sim.as_of() ORDER BY at;
INSERT INTO common.batch_job_log (job_name, business_date, started_at, ended_at, job_status, processed_count)
SELECT v.job, d.business_date, d.business_date + interval '1 day 8 hours' + make_interval(secs => v.n * 9), d.business_date + interval '1 day 8 hours' + make_interval(secs => v.n * 9 + 2 + sim.u(v.n * 100000 + (d.business_date - DATE '2020-01-01'), 360) * 6), '01', v.cnt
  FROM (SELECT b.business_date, c.sessions, h.lines, r.ctr, j.entries, f.facts FROM common.business_day b
          LEFT JOIN (SELECT business_date, sum(visitor_count) AS sessions FROM casino.casino_day GROUP BY 1) c USING (business_date) LEFT JOIN (SELECT business_date, sum(rooms_sold) AS lines FROM hotel.hotel_day GROUP BY 1) h USING (business_date)
          LEFT JOIN (SELECT business_date, count(*) AS ctr FROM compliance.ctr_report GROUP BY 1) r USING (business_date) LEFT JOIN (SELECT entry_date AS business_date, count(*) AS entries FROM accounting.journal_entry GROUP BY 1) j USING (business_date)
          LEFT JOIN (SELECT date_key AS business_date, count(*) AS facts FROM dw.fact_casino_day GROUP BY 1) f USING (business_date) WHERE b.day_status = '02') d
  CROSS JOIN LATERAL (VALUES (1, 'BAT_CASINO_CLOSE', d.sessions), (2, 'BAT_NIGHT_AUDIT', d.lines), (3, 'BAT_CARD_CAPTURE', 4), (4, 'BAT_CTR_AML', COALESCE(d.ctr, 0)), (5, 'BAT_LEVY', 8), (6, 'BAT_SURVEILLANCE', 100), (7, 'BAT_LEDGER', d.entries), (8, 'BAT_DW', d.facts), (9, 'BAT_DAY_OPEN', 1)) v(n, job, cnt) ORDER BY d.business_date, v.n;
UPDATE common.app_user u SET last_login_at = x.at FROM (SELECT user_id, max(logged_at) AS at FROM audit.audit_log WHERE action_type = 'LOGIN' GROUP BY 1) x WHERE x.user_id = u.user_id;

-- ============================================================================
-- 마무리: 직접 번호를 넣은 표의 시퀀스를 맞추고 통계를 갱신한다
-- ============================================================================
\echo '13. 마무리'
DO $$ DECLARE r record; m bigint; BEGIN
    FOR r IN SELECT table_schema AS s, table_name AS t, column_name AS c FROM information_schema.columns WHERE is_identity = 'YES' AND table_schema NOT IN ('gen','sim') LOOP
        EXECUTE format('SELECT max(%I) FROM %I.%I', r.c, r.s, r.t) INTO m;
        -- 날짜로 만든 긴 번호(12자리 이상)를 쓰는 표는 화면에서 새로 넣는 행이 1번부터 시작해도 겹치지 않는다
        IF m IS NOT NULL AND m < 100000000000 THEN PERFORM setval(pg_get_serial_sequence(format('%I.%I', r.s, r.t), r.c), m); END IF;
    END LOOP;
END $$;
ANALYZE;
\echo '05_generate_data 완료'

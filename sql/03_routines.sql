-- ============================================================================
--  casino : 복합리조트 업무 테스트용 데모 데이터베이스
--  03. 업무 함수 (마감 집계, 야간감사, 준법, 기금, 전표, DW 적재)
--  데이터 생성(05)과 업무화면의 영업일 마감이 같은 함수를 부른다. 기간(p_from ~ p_to)을 받으므로 하루도, 2년도 한 번에 처리한다.
--  대상: PostgreSQL 16 이상
-- ============================================================================
\set ON_ERROR_STOP on
SET client_min_messages = warning;
SET timezone TO 'Asia/Seoul';

-- ============================================================================
-- 1. 공통
-- ============================================================================
CREATE OR REPLACE FUNCTION common.fn_code_name(p_group text, p_code text)
RETURNS text LANGUAGE sql STABLE PARALLEL SAFE AS
$$ SELECT code_name FROM common.code WHERE code_group_id = p_group AND code = p_code $$;
COMMENT ON FUNCTION common.fn_code_name(text, text) IS '공통코드 한글명 조회';

-- 업무 날짜는 서버 날짜(current_date)가 아니라 영업중인 날(common.business_day)을 쓴다. 감사로그처럼 실제 시각이 필요한 곳에만 now() 를 쓴다
CREATE OR REPLACE FUNCTION common.fn_business_date()
RETURNS date LANGUAGE sql STABLE AS
$$ SELECT COALESCE((SELECT business_date FROM common.business_day WHERE day_status = '01'), current_date) $$;
COMMENT ON FUNCTION common.fn_business_date() IS '현재 영업일. 영업중인 날이 없으면 서버 날짜';

CREATE OR REPLACE FUNCTION common.fn_business_now()
RETURNS timestamptz LANGUAGE sql STABLE AS
$$ SELECT (common.fn_business_date() + CASE WHEN localtime < time '06:00' THEN 1 ELSE 0 END + localtime)::timestamptz $$;
COMMENT ON FUNCTION common.fn_business_now() IS '업무 시각 = 현재 영업일 + 지금 시각. 영업일은 오전 6시에 바뀌므로 새벽은 달력으로 다음 날이다';

-- 낮에 마감을 체험해도 기록은 영업이 끝난 뒤의 시각으로 남긴다. 하루(24시간)를 p_from 부터 한 시간에 옮겨 담으므로 누른 순서는 그대로다
CREATE OR REPLACE FUNCTION common.fn_after_hours(p_from interval)
RETURNS timestamptz LANGUAGE sql STABLE AS
$$ SELECT (common.fn_business_date() + p_from + extract(epoch FROM localtime)::float8 / 24 * interval '1 second')::timestamptz $$;
COMMENT ON FUNCTION common.fn_after_hours(interval) IS '영업을 마친 뒤에 하는 일의 시각. 영업일 0시부터 p_from 만큼 지난 때부터 한 시간 안의 값';

CREATE OR REPLACE FUNCTION common.fn_param(p_code text, p_date date DEFAULT common.fn_business_date())
RETURNS numeric LANGUAGE plpgsql STABLE AS $$
DECLARE v numeric;
BEGIN
    SELECT param_value INTO v FROM common.business_parameter
     WHERE param_code = p_code AND effective_from <= p_date AND (effective_to IS NULL OR effective_to >= p_date) ORDER BY effective_from DESC LIMIT 1;
    IF v IS NULL THEN RAISE EXCEPTION '업무 기준값이 없습니다: %', p_code; END IF;
    RETURN v;
END $$;
COMMENT ON FUNCTION common.fn_param(text, date) IS '업무 기준값 조회(적용일 기준). 없으면 오류';

-- 변경을 일으킨 사용자. 애플리케이션이 SET LOCAL casino.user_id 로 알려 주고, 없으면 DB 접속 계정을 쓴다
CREATE OR REPLACE FUNCTION common.fn_actor()
RETURNS text LANGUAGE sql STABLE AS
$$ SELECT COALESCE(NULLIF(current_setting('casino.user_id', true), ''), current_user::text) $$;

CREATE OR REPLACE FUNCTION common.fn_add_business_days(p_date date, p_days integer)
RETURNS date LANGUAGE sql STABLE AS $$
    SELECT calendar_date FROM common.calendar WHERE calendar_date > p_date AND weekday_no <= 5 AND holiday_name IS NULL ORDER BY calendar_date OFFSET p_days - 1 LIMIT 1
$$;
COMMENT ON FUNCTION common.fn_add_business_days(date, integer) IS '주말과 공휴일을 뺀 n 번째 날. 의심거래보고 기한(3영업일)에 쓴다';

-- ============================================================================
-- 2. 티켓 검증번호: 사업장 2 + 연중일 3 + 난수 12 + 검사숫자 1 (Luhn)
-- ============================================================================
-- 멤버십 등급은 해마다 3월 31일에 다시 정한다. 새로 받은 등급은 다음 해 3월 31일까지 간다
CREATE OR REPLACE FUNCTION customer.fn_tier_valid_until(p_date date) RETURNS date LANGUAGE sql IMMUTABLE AS
$$ SELECT make_date(extract(year FROM p_date)::int + 1, 3, 31) $$;
COMMENT ON FUNCTION customer.fn_tier_valid_until(date) IS '이날 정한 등급의 유효일';

CREATE OR REPLACE FUNCTION customer.fn_review_tiers(p_date date)
RETURNS bigint LANGUAGE plpgsql AS $$
DECLARE n bigint;
BEGIN
    UPDATE customer.membership m SET tier_code = (SELECT max(t.tier_code) FROM customer.tier t WHERE t.min_point <= x.pt), tier_valid_until = customer.fn_tier_valid_until(p_date)
      FROM (SELECT b.customer_id, COALESCE(sum(l.point_amount), 0) AS pt FROM customer.membership b
              LEFT JOIN customer.point_ledger l ON l.customer_id = b.customer_id AND l.business_date > p_date - 365 AND l.business_date <= p_date AND l.entry_type IN ('01','02') WHERE b.tier_valid_until <= p_date GROUP BY 1) x WHERE x.customer_id = m.customer_id;
    GET DIAGNOSTICS n = ROW_COUNT;
    RETURN n;
END $$;
COMMENT ON FUNCTION customer.fn_review_tiers(date) IS '유효일이 된 회원의 등급을 지난 12개월 적립 포인트로 다시 정한다';

CREATE OR REPLACE FUNCTION tito.fn_check_digit(p_digits text)
RETURNS text LANGUAGE sql IMMUTABLE PARALLEL SAFE AS $$
    SELECT ((10 - sum(CASE WHEN (length(p_digits) - i) % 2 = 0 THEN CASE WHEN d * 2 > 9 THEN d * 2 - 9 ELSE d * 2 END ELSE d END) % 10) % 10)::text
      FROM generate_series(1, length(p_digits)) i CROSS JOIN LATERAL (SELECT substr(p_digits, i, 1)::int AS d) x
$$;
-- 17자리 수의 검사숫자. 대량 발권에서도 빠르도록 자릿수를 펼쳐 계산한다(fn_check_digit 과 결과가 같다)
CREATE OR REPLACE FUNCTION tito.fn_check_digit17(x bigint)
RETURNS int LANGUAGE sql IMMUTABLE PARALLEL SAFE AS $$
    SELECT ((10 - (2 * (x % 10) - 9 * ((x % 10) > 4)::int + ((x / 10) % 10) + 2 * ((x / 100) % 10) - 9 * (((x / 100) % 10) > 4)::int + ((x / 1000) % 10) + 2 * ((x / 10000) % 10) - 9 * (((x / 10000) % 10) > 4)::int + ((x / 100000) % 10) + 2 * ((x / 1000000) % 10) - 9 * (((x / 1000000) % 10) > 4)::int + ((x / 10000000) % 10) + 2 * ((x / 100000000) % 10) - 9 * (((x / 100000000) % 10) > 4)::int + ((x / 1000000000) % 10) + 2 * ((x / 10000000000) % 10) - 9 * (((x / 10000000000) % 10) > 4)::int + ((x / 100000000000) % 10) + 2 * ((x / 1000000000000) % 10) - 9 * (((x / 1000000000000) % 10) > 4)::int + ((x / 10000000000000) % 10) + 2 * ((x / 100000000000000) % 10) - 9 * (((x / 100000000000000) % 10) > 4)::int + ((x / 1000000000000000) % 10) + 2 * ((x / 10000000000000000) % 10) - 9 * (((x / 10000000000000000) % 10) > 4)::int) % 10) % 10)::int
$$;
CREATE OR REPLACE FUNCTION tito.fn_validation_no(p_property_no integer, p_date date, p_random bigint)
RETURNS text LANGUAGE sql IMMUTABLE PARALLEL SAFE AS $$
    SELECT lpad(b::text, 17, '0') || tito.fn_check_digit17(b) FROM (SELECT p_property_no * 1000000000000000 + extract(doy FROM p_date)::bigint * 1000000000000 + p_random % 1000000000000 AS b) x
$$;
COMMENT ON FUNCTION tito.fn_validation_no(integer, date, bigint) IS '티켓 검증번호 18자리';

-- ============================================================================
-- 3. 카지노 마감 집계
-- ============================================================================
-- 테이블 일마감에 그날의 칩스전표 합계와 게임기록 현금 합계를 다시 적는다. 확정한 날은 건드리지 않는다
CREATE OR REPLACE FUNCTION casino.fn_refresh_table_day(p_from date, p_to date, p_property text DEFAULT NULL)
RETURNS bigint LANGUAGE plpgsql AS $$
DECLARE n bigint;
BEGIN
    UPDATE casino.table_day t
       SET fill_amount = COALESCE(s.fill, 0), credit_amount = COALESCE(s.credit, 0), rated_drop = COALESCE(g.cash, 0)
      FROM casino.table_day k
      LEFT JOIN (SELECT table_id, business_date, sum(amount) FILTER (WHERE slip_type = '01') AS fill, sum(amount) FILTER (WHERE slip_type = '02') AS credit
                   FROM casino.chip_slip WHERE business_date BETWEEN p_from AND p_to AND slip_status = '01' GROUP BY 1, 2) s USING (table_id, business_date)
      LEFT JOIN (SELECT table_id, business_date, sum(cash_in) AS cash FROM casino.play_session
                  WHERE business_date BETWEEN p_from AND p_to AND table_id IS NOT NULL GROUP BY 1, 2) g USING (table_id, business_date)
     WHERE t.table_id = k.table_id AND t.business_date = k.business_date AND k.business_date BETWEEN p_from AND p_to
       AND k.day_status <> '04' AND (p_property IS NULL OR k.property_code = p_property);
    GET DIAGNOSTICS n = ROW_COUNT;
    RETURN n;
END $$;
COMMENT ON FUNCTION casino.fn_refresh_table_day(date, date, text) IS '테이블 일마감의 필·회수·기록드롭 합계 갱신';

-- 머신 관제에서 받은 하루 미터. 누적 미터는 전날 값에 이어 붙인다
CREATE OR REPLACE FUNCTION casino.fn_receive_meters(p_from date, p_to date, p_property text DEFAULT NULL)
RETURNS bigint LANGUAGE plpgsql AS $$
DECLARE n bigint;
BEGIN
    INSERT INTO casino.machine_day AS md (machine_id, business_date, property_code, coin_in, coin_out, bill_in, ticket_in, ticket_out, handpay, coin_in_meter, coin_out_meter, day_status)
    SELECT x.machine_id, x.d, x.property_code, x.coin_in, x.coin_out, x.bill_in, x.ticket_in, x.ticket_out, x.handpay,
           COALESCE(p.coin_in_meter, 0) + sum(x.coin_in) OVER w, COALESCE(p.coin_out_meter, 0) + sum(x.coin_out) OVER w, '01'
      FROM (SELECT m.machine_id, m.property_code, d::date AS d, COALESCE(s.turnover, 0) AS coin_in, COALESCE(s.turnover - s.win, 0) AS coin_out,
                   COALESCE(s.cash, 0) AS bill_in, COALESCE(s.tin, 0) AS ticket_in, COALESCE(s.tout, 0) AS ticket_out, COALESCE(s.jackpot, 0) AS handpay
              FROM casino.gaming_machine m
              CROSS JOIN generate_series(p_from, p_to, interval '1 day') d
              LEFT JOIN (SELECT machine_id, business_date, sum(turnover) AS turnover, sum(casino_win) AS win, sum(cash_in) AS cash, sum(chips_in) AS tin, sum(chips_out) AS tout, sum(jackpot_amount) AS jackpot
                           FROM casino.play_session WHERE business_date BETWEEN p_from AND p_to AND machine_id IS NOT NULL GROUP BY 1, 2) s
                     ON s.machine_id = m.machine_id AND s.business_date = d
             WHERE m.machine_status <> '03' AND (p_property IS NULL OR m.property_code = p_property)) x
      LEFT JOIN casino.machine_day p ON p.machine_id = x.machine_id AND p.business_date = p_from - 1
    WINDOW w AS (PARTITION BY x.machine_id ORDER BY x.d)
    ON CONFLICT (machine_id, business_date) DO UPDATE
       SET coin_in = EXCLUDED.coin_in, coin_out = EXCLUDED.coin_out, bill_in = EXCLUDED.bill_in, ticket_in = EXCLUDED.ticket_in, ticket_out = EXCLUDED.ticket_out,
           handpay = EXCLUDED.handpay, coin_in_meter = EXCLUDED.coin_in_meter, coin_out_meter = EXCLUDED.coin_out_meter
     WHERE md.day_status <> '04';
    GET DIAGNOSTICS n = ROW_COUNT;
    RETURN n;
END $$;
COMMENT ON FUNCTION casino.fn_receive_meters(date, date, text) IS '머신 미터 수신(같은 날 다시 받으면 덮어쓴다)';

-- 케이지 하루 증감을 다시 계산한다. 전날 실사한 시재에서 시작하고(과부족은 casino.variance 의 03·04), 기준시재에서 벗어난 현금은 1천만원 단위로 은행에 넣거나 찾는다.
-- 여러 날을 한 번에 돌리면 누계를 단위로 끊어 은행 거래를 정하므로, 하루씩 돌린 결과와 같다
CREATE OR REPLACE FUNCTION cage.fn_refresh_cage_day(p_from date, p_to date, p_property text DEFAULT NULL)
RETURNS bigint LANGUAGE plpgsql AS $$
DECLARE n bigint; c_unit constant numeric := 10000000;
BEGIN
    WITH flow AS (
        SELECT property_code, business_date, sum(cash_in) AS cash_in, sum(cash_out) AS cash_out, sum(chip_in) AS chip_in, sum(chip_out) AS chip_out
          FROM cage.cage_transaction WHERE business_date BETWEEN p_from AND p_to AND txn_status = '01' GROUP BY 1, 2
    ), slip AS (
        SELECT property_code, business_date, COALESCE(sum(amount) FILTER (WHERE slip_type = '02'), 0) AS chip_in, COALESCE(sum(amount) FILTER (WHERE slip_type = '01'), 0) AS chip_out
          FROM casino.chip_slip WHERE business_date BETWEEN p_from AND p_to AND slip_status = '01' GROUP BY 1, 2
    ), counted AS (
        SELECT property_code, business_date, sum(counted_amount) AS cash FROM casino.count_session WHERE business_date BETWEEN p_from AND p_to AND count_status = '02' GROUP BY 1, 2
    ), base AS (
        SELECT p.property_code, d::date AS d, p.standard_cash,
               COALESCE(prev.counted_cash, prev.expected_cash, p.standard_cash) AS first_cash,
               COALESCE(prev.counted_chip, prev.expected_chip, p.chip_stock - (SELECT COALESCE(sum(standard_float), 0) FROM casino.gaming_table t WHERE t.property_code = p.property_code AND t.table_status <> '03')) AS first_chip,
               COALESCE(f.cash_in, 0) AS cash_in, COALESCE(f.cash_out, 0) AS cash_out, COALESCE(c.cash, 0) AS count_in,
               COALESCE(f.chip_in, 0) + COALESCE(s.chip_in, 0) AS chip_in, COALESCE(f.chip_out, 0) + COALESCE(s.chip_out, 0) AS chip_out,
               COALESCE(o.cash_diff, 0) AS over_short, COALESCE(o.chip_diff, 0) AS chip_diff
          FROM resort.property p
          CROSS JOIN generate_series(p_from, p_to, interval '1 day') d
          LEFT JOIN flow f ON f.property_code = p.property_code AND f.business_date = d
          LEFT JOIN slip s ON s.property_code = p.property_code AND s.business_date = d
          LEFT JOIN counted c ON c.property_code = p.property_code AND c.business_date = d
          LEFT JOIN cage.cage_day prev ON prev.property_code = p.property_code AND prev.business_date = p_from - 1
          LEFT JOIN (SELECT property_code, business_date, sum(diff_amount) FILTER (WHERE variance_type = '03') AS cash_diff, sum(diff_amount) FILTER (WHERE variance_type = '04') AS chip_diff
                       FROM casino.variance WHERE business_date BETWEEN p_from AND p_to AND variance_type IN ('03','04') GROUP BY 1, 2) o ON o.property_code = p.property_code AND o.business_date = d
         WHERE p_property IS NULL OR p.property_code = p_property
    ), run AS (
        SELECT b.*, first_cash - standard_cash + sum(cash_in - cash_out + count_in) OVER w
                    + COALESCE(sum(over_short) OVER (PARTITION BY property_code ORDER BY d ROWS BETWEEN UNBOUNDED PRECEDING AND 1 PRECEDING), 0) AS surplus,
               first_chip + sum(chip_in - chip_out) OVER w
                    + COALESCE(sum(chip_diff) OVER (PARTITION BY property_code ORDER BY d ROWS BETWEEN UNBOUNDED PRECEDING AND 1 PRECEDING), 0) AS chip_after
          FROM base b WINDOW w AS (PARTITION BY property_code ORDER BY d)
    ), bank AS (
        SELECT r.*, floor(surplus / c_unit) * c_unit AS banked, COALESCE(lag(floor(surplus / c_unit) * c_unit) OVER w, 0) AS banked_before,
               COALESCE(lag(surplus) OVER w, first_cash - standard_cash) AS surplus_before, COALESCE(lag(over_short) OVER w, 0) AS short_before
          FROM run r WINDOW w AS (PARTITION BY property_code ORDER BY d)
    )
    INSERT INTO cage.cage_day AS cd (property_code, business_date, opening_cash, cash_in, cash_out, count_in, bank_in, bank_out, opening_chip, chip_in, chip_out, day_status)
    SELECT property_code, d, standard_cash + surplus_before + short_before - banked_before, cash_in, cash_out, count_in,
           GREATEST(banked_before - banked, 0), GREATEST(banked - banked_before, 0), chip_after - chip_in + chip_out, chip_in, chip_out, '01'
      FROM bank
    ON CONFLICT (property_code, business_date) DO UPDATE
       SET opening_cash = EXCLUDED.opening_cash, opening_chip = EXCLUDED.opening_chip, cash_in = EXCLUDED.cash_in, cash_out = EXCLUDED.cash_out, count_in = EXCLUDED.count_in, bank_in = EXCLUDED.bank_in, bank_out = EXCLUDED.bank_out,
           chip_in = EXCLUDED.chip_in, chip_out = EXCLUDED.chip_out
     WHERE cd.day_status = '01';
    GET DIAGNOSTICS n = ROW_COUNT;
    RETURN n;
END $$;
COMMENT ON FUNCTION cage.fn_refresh_cage_day(date, date, text) IS '케이지 하루 현금·칩스 증감과 은행 입출금 계산';

-- 카지노 일마감 집계. 총매출액 = 고객에게 받은 총금액 - 고객에게 준 총금액(관광진흥법 시행령 제30조)
CREATE OR REPLACE FUNCTION casino.fn_summarize_day(p_from date, p_to date, p_property text DEFAULT NULL)
RETURNS bigint LANGUAGE plpgsql AS $$
DECLARE n bigint;
BEGIN
    INSERT INTO casino.casino_day AS cd (property_code, business_date, close_status, table_count, machine_count, visitor_count, denied_count, table_drop, booth_drop, table_win, machine_drop, machine_win)
    SELECT p.property_code, d::date, '02', COALESCE(t.cnt, 0), COALESCE(m.cnt, 0), COALESCE(a.visitors, 0), COALESCE(a.denied, 0),
           COALESCE(t.dropped, 0), COALESCE(b.booth, 0), COALESCE(t.win, 0), COALESCE(m.bills, 0), COALESCE(m.win, 0)
      FROM resort.property p
      CROSS JOIN generate_series(p_from, p_to, interval '1 day') d
      LEFT JOIN (SELECT property_code, business_date, count(*) FILTER (WHERE rated_drop > 0) AS cnt, sum(drop_amount) AS dropped, sum(win_amount) AS win
                   FROM casino.table_day WHERE business_date BETWEEN p_from AND p_to GROUP BY 1, 2) t ON t.property_code = p.property_code AND t.business_date = d
      LEFT JOIN (SELECT property_code, business_date, count(*) FILTER (WHERE coin_in > 0) AS cnt, sum(COALESCE(counted_cash, bill_in)) AS bills, sum(win_amount) AS win
                   FROM casino.machine_day WHERE business_date BETWEEN p_from AND p_to GROUP BY 1, 2) m ON m.property_code = p.property_code AND m.business_date = d
      LEFT JOIN (SELECT property_code, business_date, count(*) FILTER (WHERE decision = '01') AS visitors, count(*) FILTER (WHERE decision = '02') AS denied
                   FROM casino.admission WHERE business_date BETWEEN p_from AND p_to GROUP BY 1, 2) a ON a.property_code = p.property_code AND a.business_date = d
      LEFT JOIN (SELECT property_code, business_date, sum(cash_in) AS booth
                   FROM cage.cage_transaction WHERE business_date BETWEEN p_from AND p_to AND txn_type = '07' AND txn_status = '01' GROUP BY 1, 2) b ON b.property_code = p.property_code AND b.business_date = d
     WHERE p_property IS NULL OR p.property_code = p_property
    ON CONFLICT (property_code, business_date) DO UPDATE
       SET close_status = CASE cd.close_status WHEN '01' THEN '02' ELSE cd.close_status END, table_count = EXCLUDED.table_count, machine_count = EXCLUDED.machine_count,
           visitor_count = EXCLUDED.visitor_count, denied_count = EXCLUDED.denied_count, table_drop = EXCLUDED.table_drop, booth_drop = EXCLUDED.booth_drop,
           table_win = EXCLUDED.table_win, machine_drop = EXCLUDED.machine_drop, machine_win = EXCLUDED.machine_win
     WHERE cd.close_status <> '03';
    GET DIAGNOSTICS n = ROW_COUNT;
    RETURN n;
END $$;
COMMENT ON FUNCTION casino.fn_summarize_day(date, date, text) IS '사업장별 카지노 일마감 집계(확정 전까지 다시 계산할 수 있다)';

-- 사업장 하루를 확정한다. 확정한 뒤에는 테이블·머신·케이지 기록을 고칠 수 없다
CREATE OR REPLACE FUNCTION casino.fn_confirm_day(p_from date, p_to date, p_property text, p_user text)
RETURNS bigint LANGUAGE plpgsql AS $$
DECLARE n bigint;
BEGIN
    PERFORM casino.fn_summarize_day(p_from, p_to, p_property);
    UPDATE casino.table_day SET day_status = '04' WHERE business_date BETWEEN p_from AND p_to AND (p_property IS NULL OR property_code = p_property) AND day_status = '03';
    UPDATE casino.machine_day SET day_status = '04' WHERE business_date BETWEEN p_from AND p_to AND (p_property IS NULL OR property_code = p_property) AND day_status = '03';
    UPDATE cage.cage_day SET day_status = '04' WHERE business_date BETWEEN p_from AND p_to AND (p_property IS NULL OR property_code = p_property) AND day_status = '02';
    UPDATE casino.casino_day SET close_status = '03', confirmed_at = CASE WHEN business_date = common.fn_business_date() THEN common.fn_after_hours(interval '32 hours 40 minutes') ELSE (business_date + interval '1 day 8 hours 40 minutes')::timestamptz END, confirmed_by = p_user
     WHERE business_date BETWEEN p_from AND p_to AND (p_property IS NULL OR property_code = p_property) AND close_status <> '03';
    GET DIAGNOSTICS n = ROW_COUNT;
    RETURN n;
END $$;
COMMENT ON FUNCTION casino.fn_confirm_day(date, date, text, text) IS '카지노 일마감 확정';

-- 금액을 액면별 수량으로 나눈다. 큰 액면부터 일부씩 덜어 내므로 실제로 센 것처럼 섞인다. 금액은 1만원 단위여야 한다
CREATE OR REPLACE FUNCTION casino.fn_split_chips(p_amount numeric)
RETURNS TABLE (chip_code text, face_value numeric, quantity integer, amount numeric) LANGUAGE sql IMMUTABLE PARALLEL SAFE AS $$
    WITH a AS (SELECT p_amount AS r0, floor(p_amount * 0.45 / 10000000) AS q1),
         b AS (SELECT *, r0 - q1 * 10000000 AS r1 FROM a), c AS (SELECT *, floor(r1 * 0.6 / 1000000) AS q2 FROM b),
         d AS (SELECT *, r1 - q2 * 1000000 AS r2 FROM c), e AS (SELECT *, floor(r2 * 0.5 / 500000) AS q3 FROM d),
         f AS (SELECT *, r2 - q3 * 500000 AS r3 FROM e), g AS (SELECT *, floor(r3 * 0.75 / 100000) AS q4 FROM f),
         h AS (SELECT *, r3 - q4 * 100000 AS r4 FROM g), i AS (SELECT *, floor(r4 * 0.5 / 50000) AS q5 FROM h)
    SELECT v.code, v.face, v.q::int, v.q * v.face FROM i CROSS JOIN LATERAL (VALUES ('C10M', 10000000::numeric, q1), ('C1M', 1000000, q2), ('C500', 500000, q3), ('C100', 100000, q4), ('C50K', 50000, q5), ('C10K', 10000, (r4 - q5 * 50000) / 10000)) v(code, face, q)
$$;
COMMENT ON FUNCTION casino.fn_split_chips(numeric) IS '칩스 금액을 액면별 수량으로 나눔';
CREATE OR REPLACE FUNCTION cage.fn_split_cash(p_amount numeric)
RETURNS TABLE (face_value numeric, quantity integer, amount numeric) LANGUAGE sql IMMUTABLE PARALLEL SAFE AS $$
    WITH a AS (SELECT p_amount AS r0, floor(p_amount * 0.93 / 50000) AS q1), b AS (SELECT *, r0 - q1 * 50000 AS r1 FROM a), c AS (SELECT *, floor(r1 * 0.9 / 10000) AS q2 FROM b),
         d AS (SELECT *, r1 - q2 * 10000 AS r2 FROM c), e AS (SELECT *, floor(r2 * 0.6 / 5000) AS q3 FROM d)
    SELECT v.face, v.q::int, v.q * v.face FROM e CROSS JOIN LATERAL (VALUES (50000::numeric, q1), (10000, q2), (5000, q3), (1000, (r2 - q3 * 5000) / 1000)) v(face, q)
$$;
COMMENT ON FUNCTION cage.fn_split_cash(numeric) IS '원화 현금을 권종별 매수로 나눔';

-- ============================================================================
-- 4. 호텔 야간감사
-- ============================================================================
CREATE OR REPLACE FUNCTION hotel.fn_night_rate(p_room_type_id integer, p_date date, p_discount numeric)
RETURNS numeric LANGUAGE sql STABLE AS
$$ SELECT round(rate_amount * (1 - p_discount), -2) FROM hotel.rate_calendar WHERE room_type_id = p_room_type_id AND stay_date = p_date $$;
COMMENT ON FUNCTION hotel.fn_night_rate(integer, date, numeric) IS '할인을 적용한 1박 요금(부가세 별도, 100원 단위)';

-- 그날 밤 묵는 투숙객의 객실료를 올린다. 이미 올린 날은 건너뛴다
CREATE OR REPLACE FUNCTION hotel.fn_post_room_charges(p_from date, p_to date, p_property text DEFAULT NULL)
RETURNS bigint LANGUAGE plpgsql AS $$
DECLARE n bigint;
BEGIN
    INSERT INTO hotel.folio_line (business_date, folio_id, property_code, line_type, description, net_amount, vat_amount, posted_at, posted_by)
    SELECT d::date, f.folio_id, s.property_code, '01', t.type_name || ' ' || rm.room_no || '호 객실료', x.net, round(x.net * 0.1), (d + interval '1 day 2 hours 30 minutes')::timestamptz, 'NIGHT_AUDIT'
      FROM hotel.stay s
      JOIN hotel.folio f ON f.stay_id = s.stay_id
      JOIN hotel.reservation r ON r.reservation_id = s.reservation_id
      JOIN hotel.room rm ON rm.room_id = s.room_id
      JOIN hotel.room_type t ON t.room_type_id = r.room_type_id
      CROSS JOIN LATERAL generate_series(GREATEST(s.check_in_date, p_from)::timestamp, LEAST(COALESCE(s.check_out_date - 1, p_to), p_to)::timestamp, interval '1 day') d
      JOIN hotel.rate_calendar c ON c.room_type_id = r.room_type_id AND c.stay_date = d
      CROSS JOIN LATERAL (SELECT round(c.rate_amount * (1 - r.discount_rate), -2) AS net) x
     WHERE s.check_in_date <= p_to AND COALESCE(s.check_out_date, DATE 'infinity') > p_from AND (p_property IS NULL OR s.property_code = p_property)
       AND NOT EXISTS (SELECT 1 FROM hotel.folio_line l WHERE l.folio_id = f.folio_id AND l.business_date = d AND l.line_type = '01' AND p_from = p_to)
     ORDER BY d, f.folio_id;
    GET DIAGNOSTICS n = ROW_COUNT;
    RETURN n;
END $$;
COMMENT ON FUNCTION hotel.fn_post_room_charges(date, date, text) IS '투숙객 객실료 전기';

CREATE OR REPLACE FUNCTION hotel.fn_build_hotel_day(p_from date, p_to date, p_property text DEFAULT NULL)
RETURNS bigint LANGUAGE plpgsql AS $$
DECLARE n bigint;
BEGIN
    INSERT INTO hotel.hotel_day (property_code, business_date, rooms_total, rooms_out, rooms_sold, rooms_comp, arrival_count, departure_count, no_show_count, guest_count, room_revenue, facility_revenue)
    SELECT p.property_code, d::date, (SELECT count(*) FROM hotel.room r WHERE r.property_code = p.property_code),
           (SELECT count(*) FROM hotel.housekeeping_task k JOIN hotel.room r USING (room_id) WHERE r.property_code = p.property_code AND k.task_type = '02' AND k.business_date <= d
               AND (k.completed_at IS NULL OR k.completed_at::date > d)),
           COALESCE(l.sold, 0), COALESCE(l.comp, 0), COALESCE(i.cnt, 0), COALESCE(o.cnt, 0), COALESCE(ns.cnt, 0), COALESCE(l.guests, 0), COALESCE(l.net, 0), COALESCE(fs.net, 0)
      FROM resort.property p
      CROSS JOIN generate_series(p_from, p_to, interval '1 day') d
      LEFT JOIN (SELECT x.property_code, x.business_date, count(*) AS sold, count(r.comp_id) AS comp, sum(r.guest_count) AS guests, sum(x.net_amount) AS net
                   FROM hotel.folio_line x JOIN hotel.folio f USING (folio_id) JOIN hotel.reservation r ON r.reservation_id = f.reservation_id
                  WHERE x.business_date BETWEEN p_from AND p_to AND x.line_type = '01' GROUP BY 1, 2) l ON l.property_code = p.property_code AND l.business_date = d
      LEFT JOIN (SELECT property_code, check_in_date, count(*) AS cnt FROM hotel.stay WHERE check_in_date BETWEEN p_from AND p_to GROUP BY 1, 2) i ON i.property_code = p.property_code AND i.check_in_date = d
      LEFT JOIN (SELECT property_code, check_out_date, count(*) AS cnt FROM hotel.stay WHERE check_out_date BETWEEN p_from AND p_to GROUP BY 1, 2) o ON o.property_code = p.property_code AND o.check_out_date = d
      LEFT JOIN (SELECT property_code, arrival_date, count(*) AS cnt FROM hotel.reservation WHERE arrival_date BETWEEN p_from AND p_to AND reservation_status = '05' GROUP BY 1, 2) ns ON ns.property_code = p.property_code AND ns.arrival_date = d
      LEFT JOIN (SELECT property_code, business_date, sum(net_amount) AS net FROM resort.facility_sale WHERE business_date BETWEEN p_from AND p_to AND sale_status = '01' GROUP BY 1, 2) fs ON fs.property_code = p.property_code AND fs.business_date = d
     WHERE p.hotel_yn = 'Y' AND (p_property IS NULL OR p.property_code = p_property)
    ON CONFLICT (property_code, business_date) DO UPDATE
       SET rooms_total = EXCLUDED.rooms_total, rooms_out = EXCLUDED.rooms_out, rooms_sold = EXCLUDED.rooms_sold, rooms_comp = EXCLUDED.rooms_comp, arrival_count = EXCLUDED.arrival_count,
           departure_count = EXCLUDED.departure_count, no_show_count = EXCLUDED.no_show_count, guest_count = EXCLUDED.guest_count, room_revenue = EXCLUDED.room_revenue, facility_revenue = EXCLUDED.facility_revenue;
    GET DIAGNOSTICS n = ROW_COUNT;
    RETURN n;
END $$;
COMMENT ON FUNCTION hotel.fn_build_hotel_day(date, date, text) IS '호텔 일일 영업실적 작성';

-- 투숙객 계정 잔액(게스트레저)을 이어 붙인다: 전일 잔액 + 청구 - 결제 = 당일 잔액
CREATE OR REPLACE FUNCTION hotel.fn_roll_ledger(p_from date, p_to date, p_property text DEFAULT NULL)
RETURNS bigint LANGUAGE plpgsql AS $$
DECLARE n bigint;
BEGIN
    INSERT INTO hotel.night_audit AS na (property_code, business_date, audit_status, opening_ledger, charge_amount, payment_amount)
    SELECT x.property_code, x.d, '01', COALESCE(prev.closing_ledger, 0) + COALESCE(sum(x.charge - x.paid) OVER (PARTITION BY x.property_code ORDER BY x.d ROWS BETWEEN UNBOUNDED PRECEDING AND 1 PRECEDING), 0), x.charge, x.paid
      FROM (SELECT p.property_code, d::date AS d, COALESCE(sum(l.amount) FILTER (WHERE l.line_type < '10'), 0) AS charge, COALESCE(-sum(l.amount) FILTER (WHERE l.line_type > '10'), 0) AS paid
              FROM resort.property p CROSS JOIN generate_series(p_from, p_to, interval '1 day') d
              LEFT JOIN hotel.folio_line l ON l.property_code = p.property_code AND l.business_date = d AND l.business_date BETWEEN p_from AND p_to
             WHERE p.hotel_yn = 'Y' AND (p_property IS NULL OR p.property_code = p_property) GROUP BY 1, 2) x
      LEFT JOIN hotel.night_audit prev ON prev.property_code = x.property_code AND prev.business_date = p_from - 1
     ORDER BY x.d, x.property_code
    ON CONFLICT (property_code, business_date) DO UPDATE SET opening_ledger = EXCLUDED.opening_ledger, charge_amount = EXCLUDED.charge_amount, payment_amount = EXCLUDED.payment_amount
     WHERE na.audit_status <> '02';
    GET DIAGNOSTICS n = ROW_COUNT;
    RETURN n;
END $$;
COMMENT ON FUNCTION hotel.fn_roll_ledger(date, date, text) IS '야간감사 투숙객 미결잔액 이월';

-- 도착하지 않은 예약을 노쇼로 바꾸고 첫날 객실료의 일부를 위약금으로 받는다. 콤프 예약에는 위약금이 없다
CREATE OR REPLACE FUNCTION hotel.fn_process_no_shows(p_date date, p_property text DEFAULT NULL)
RETURNS bigint LANGUAGE plpgsql AS $$
DECLARE n bigint; v_rate numeric := common.fn_param('NO_SHOW_FEE_RATE', p_date) / 100;
BEGIN
    WITH gone AS (
        UPDATE hotel.reservation SET reservation_status = '05' WHERE arrival_date = p_date AND reservation_status = '01' AND (p_property IS NULL OR property_code = p_property)
        RETURNING reservation_id, reservation_no, property_code, customer_id, room_type_id, discount_rate, comp_id
    ), acct AS (
        INSERT INTO hotel.folio (folio_no, reservation_id, property_code, customer_id, opened_date, closed_date, folio_status)
        SELECT 'N' || reservation_no, reservation_id, property_code, customer_id, p_date, p_date, '02' FROM gone WHERE comp_id IS NULL RETURNING folio_id, reservation_id, property_code
    ), fee AS (
        SELECT a.folio_id, a.property_code, round(hotel.fn_night_rate(g.room_type_id, p_date, g.discount_rate) * v_rate, -2) AS net FROM acct a JOIN gone g USING (reservation_id)
    ), posted AS (
        INSERT INTO hotel.folio_line (business_date, folio_id, property_code, line_type, description, net_amount, vat_amount, posted_at, posted_by)
        SELECT p_date, f.folio_id, f.property_code, v.t, v.note, v.net, v.vat, (p_date + interval '1 day 2 hours')::timestamptz, 'NIGHT_AUDIT'
          FROM fee f CROSS JOIN LATERAL (VALUES ('05', '노쇼 위약금', f.net, round(f.net * 0.1)), ('11', '등록 카드 결제', -(f.net + round(f.net * 0.1)), 0)) v(t, note, net, vat) RETURNING 1
    )
    SELECT count(*) INTO n FROM gone;
    RETURN n;
END $$;
COMMENT ON FUNCTION hotel.fn_process_no_shows(date, text) IS '노쇼 처리와 위약금 결제';

-- 퇴실한 회원에게 숙박과 객실로 단 식음·부대시설 금액의 일부를 포인트로 준다. 콤프로 묵은 객실료는 뺀다
CREATE OR REPLACE FUNCTION hotel.fn_award_points(p_from date, p_to date, p_property text DEFAULT NULL)
RETURNS bigint LANGUAGE plpgsql AS $$
DECLARE n bigint;
BEGIN
    -- 이미 적립한 계정을 먼저 추려 둔다. 큰 표를 계정마다 다시 훑지 않게 한다
    WITH done AS MATERIALIZED (
        SELECT source_id FROM customer.point_ledger WHERE business_date BETWEEN p_from AND p_to AND source_type = 'FOLIO' AND entry_type = '02'
    ), paid AS (
        SELECT f.folio_id, f.closed_date, f.property_code, f.customer_id, floor(sum(l.net_amount) * common.fn_param('HOTEL_POINT_RATE', p_to) / 100)::int AS pt
          FROM hotel.folio f JOIN hotel.reservation r USING (reservation_id) JOIN customer.membership m ON m.customer_id = f.customer_id AND m.joined_date <= f.closed_date
          JOIN hotel.folio_line l ON l.folio_id = f.folio_id AND l.business_date BETWEEN f.opened_date AND f.closed_date
         WHERE f.folio_status = '02' AND f.closed_date BETWEEN p_from AND p_to AND (p_property IS NULL OR f.property_code = p_property)
           AND l.line_type IN ('01','02','03','04') AND NOT (l.line_type = '01' AND r.comp_id IS NOT NULL)
           AND NOT EXISTS (SELECT 1 FROM done x WHERE x.source_id = f.folio_id)
         GROUP BY f.folio_id, f.closed_date, f.property_code, f.customer_id
    ), added AS (
        INSERT INTO customer.point_ledger (business_date, customer_id, property_code, entry_type, point_amount, source_type, source_id, created_at)
        SELECT closed_date, customer_id, property_code, '02', pt, 'FOLIO', folio_id, (closed_date + interval '1 day 2 hours')::timestamptz FROM paid WHERE pt > 0 ORDER BY closed_date, folio_id RETURNING customer_id, point_amount
    )
    UPDATE customer.membership m SET point_balance = m.point_balance + a.pt FROM (SELECT customer_id, sum(point_amount) AS pt FROM added GROUP BY 1) a WHERE a.customer_id = m.customer_id;
    GET DIAGNOSTICS n = ROW_COUNT;
    RETURN n;
END $$;
COMMENT ON FUNCTION hotel.fn_award_points(date, date, text) IS '퇴실한 회원의 포인트 적립';

-- 야간감사를 끝낸다. 단계별 결과를 남기고 감사 상태를 완료로 바꾼다
CREATE OR REPLACE FUNCTION hotel.fn_complete_audit(p_from date, p_to date, p_property text, p_user text)
RETURNS bigint LANGUAGE plpgsql AS $$
DECLARE n bigint;
BEGIN
    PERFORM hotel.fn_roll_ledger(p_from, p_to, p_property);
    PERFORM hotel.fn_build_hotel_day(p_from, p_to, p_property);
    PERFORM hotel.fn_award_points(p_from, p_to, p_property);
    INSERT INTO hotel.night_audit_step (audit_id, step_no, step_name, step_result, item_count, amount, message)
    SELECT a.audit_id, v.no, v.name, v.result, v.cnt, v.amt, v.msg
      FROM hotel.night_audit a JOIN hotel.hotel_day h USING (property_code, business_date)
      LEFT JOIN (SELECT property_code, business_date, count(*) FILTER (WHERE line_type = '01') AS rooms, sum(net_amount) FILTER (WHERE line_type = '01') AS room_net, count(*) FILTER (WHERE line_type = '05') AS fees, sum(net_amount) FILTER (WHERE line_type = '05') AS fee_net,
                        count(*) FILTER (WHERE line_type IN ('02','03')) AS pos_cnt, sum(amount) FILTER (WHERE line_type IN ('02','03')) AS pos_amt, count(*) FILTER (WHERE line_type = '11') AS cards, -sum(amount) FILTER (WHERE line_type = '11') AS card_amt
                   FROM hotel.folio_line WHERE business_date BETWEEN p_from AND p_to GROUP BY 1, 2) l USING (property_code, business_date)
      LEFT JOIN (SELECT property_code, business_date, count(*) AS cnt, sum(net_amount + vat_amount) AS amt FROM resort.facility_sale WHERE business_date BETWEEN p_from AND p_to AND payment_method = '03' AND sale_status = '01' GROUP BY 1, 2) f USING (property_code, business_date)
      CROSS JOIN LATERAL (VALUES
        (1, '도착 예정 정리', '01', h.no_show_count, COALESCE(l.fee_net, 0), '입실 ' || h.arrival_count || '건, 노쇼 ' || h.no_show_count || '건' || CASE WHEN COALESCE(l.fees, 0) > 0 THEN ', 위약금 ' || l.fees || '건' ELSE '' END),
        (2, '출발 예정 정리', '01', h.departure_count, NULL, '퇴실 ' || h.departure_count || '건, 남은 출발 예정 없음'),
        (3, '객실 상태 대사', '01', h.rooms_total, NULL, '투숙 ' || h.rooms_sold || '실, 공실 ' || (h.rooms_total - h.rooms_out - h.rooms_sold) || '실, 판매 중지 ' || h.rooms_out || '실'),
        (4, '객실료 전기', '01', COALESCE(l.rooms, 0)::int, COALESCE(l.room_net, 0), '객실료 ' || COALESCE(l.rooms, 0) || '건을 올렸습니다(콤프 ' || h.rooms_comp || '건 포함)'),
        (5, '부대업장 전표 대사', CASE WHEN COALESCE(l.pos_amt, 0) = COALESCE(f.amt, 0) THEN '01' ELSE '02' END, COALESCE(f.cnt, 0)::int, COALESCE(f.amt, 0) - COALESCE(l.pos_amt, 0), CASE WHEN COALESCE(l.pos_amt, 0) = COALESCE(f.amt, 0) THEN '객실후불 전표와 고객계정이 같습니다' ELSE '객실후불 전표와 고객계정이 다릅니다' END),
        (6, '카드 결제 마감', '01', COALESCE(l.cards, 0)::int, COALESCE(l.card_amt, 0), '카드 결제 ' || COALESCE(l.cards, 0) || '건을 매입 대상으로 넘겼습니다'),
        (7, '투숙객 미결잔액 이월', '01', 1, a.closing_ledger, '전일 ' || to_char(a.opening_ledger, 'FM999,999,999,990') || ' + 청구 ' || to_char(a.charge_amount, 'FM999,999,999,990') || ' - 결제 ' || to_char(a.payment_amount, 'FM999,999,999,990'))) v(no, name, result, cnt, amt, msg)
     WHERE a.business_date BETWEEN p_from AND p_to AND a.audit_status = '01' AND (p_property IS NULL OR a.property_code = p_property)
    ON CONFLICT (audit_id, step_no) DO UPDATE SET step_result = EXCLUDED.step_result, item_count = EXCLUDED.item_count, amount = EXCLUDED.amount, message = EXCLUDED.message;
    UPDATE hotel.night_audit SET audit_status = '02', auditor_user_id = p_user, started_at = COALESCE(started_at, (business_date + interval '1 day 2 hours')::timestamptz), completed_at = (business_date + interval '1 day 3 hours')::timestamptz
     WHERE business_date BETWEEN p_from AND p_to AND audit_status = '01' AND (p_property IS NULL OR property_code = p_property);
    GET DIAGNOSTICS n = ROW_COUNT;
    RETURN n;
END $$;
COMMENT ON FUNCTION hotel.fn_complete_audit(date, date, text, text) IS '야간감사 마무리(잔액 이월, 일일 실적, 단계별 결과)';

-- ============================================================================
-- 5. 준법: CTR, 의심거래 탐지, 기금·세금, 감독기관 보고
-- ============================================================================
-- 고객이 카지노에 낸 현금(영수)과 카지노가 준 현금(지급). 환전은 넣지 않고, 누가 넣었는지 확인할 수 없는 머신 지폐도 넣지 않는다
CREATE OR REPLACE VIEW compliance.v_customer_cash AS
SELECT s.business_date, s.property_code, s.customer_id, '01'::text AS flow_type, s.cash_in AS amount, s.started_at AS txn_at
  FROM casino.play_session s WHERE s.table_id IS NOT NULL AND s.cash_in > 0
UNION ALL
SELECT t.business_date, t.property_code, t.customer_id, '01', t.cash_in, t.txn_at FROM cage.cage_transaction t WHERE t.txn_type IN ('06','07') AND t.txn_status = '01'
UNION ALL
SELECT t.business_date, t.property_code, t.customer_id, '02', t.cash_out, t.txn_at FROM cage.cage_transaction t WHERE t.txn_type IN ('03','04','08') AND t.txn_status = '01';
COMMENT ON VIEW compliance.v_customer_cash IS '고객별 현금 거래(고액현금거래보고 집계 대상)';

CREATE OR REPLACE FUNCTION compliance.fn_build_ctr(p_from date, p_to date)
RETURNS bigint LANGUAGE plpgsql AS $$
DECLARE n bigint;
BEGIN
    INSERT INTO compliance.ctr_report (report_no, company_code, customer_id, business_date, flow_type, amount, txn_count, due_date)
    SELECT 'CTR' || company_code || to_char(business_date, 'YYMMDD') || '-' || lpad((COALESCE(e.cnt, 0) + row_number() OVER (PARTITION BY company_code, business_date ORDER BY customer_id, flow_type))::text, 5, '0'),
           company_code, customer_id, business_date, flow_type, amount, cnt_txn, business_date + common.fn_param('CTR_REPORT_DAYS', p_to)::int
      FROM (SELECT p.company_code, c.customer_id, c.business_date, c.flow_type, sum(c.amount) AS amount, count(*) AS cnt_txn
              FROM compliance.v_customer_cash c JOIN resort.property p USING (property_code) WHERE c.business_date BETWEEN p_from AND p_to
             GROUP BY 1, 2, 3, 4 HAVING sum(c.amount) >= (SELECT common.fn_param('CTR_AMOUNT', p_to))) x
      LEFT JOIN (SELECT company_code, business_date, count(*) AS cnt FROM compliance.ctr_report WHERE business_date BETWEEN p_from AND p_to GROUP BY 1, 2) e USING (company_code, business_date)
     WHERE NOT EXISTS (SELECT 1 FROM compliance.ctr_report r WHERE r.company_code = x.company_code AND r.customer_id = x.customer_id AND r.business_date = x.business_date AND r.flow_type = x.flow_type AND r.business_date BETWEEN p_from AND p_to)
     ORDER BY business_date, company_code, customer_id, flow_type;
    GET DIAGNOSTICS n = ROW_COUNT;
    RETURN n;
END $$;
COMMENT ON FUNCTION compliance.fn_build_ctr(date, date) IS '고액현금거래보고 대상 작성(법인·고객·영업일별, 영수와 지급을 따로)';

CREATE OR REPLACE FUNCTION compliance.fn_scan_aml(p_from date, p_to date)
RETURNS bigint LANGUAGE plpgsql AS $$
DECLARE n bigint; m bigint; v_ctr numeric := common.fn_param('CTR_AMOUNT', p_to);
BEGIN
    -- 01: 닷새 가운데 사흘 이상, 하루 현금이 보고 기준의 80% 이상 100% 미만
    WITH daily AS (
        SELECT customer_id, business_date, flow_type, sum(amount) AS amount, min(property_code) AS property_code FROM compliance.v_customer_cash WHERE business_date BETWEEN p_from - 4 AND p_to GROUP BY 1, 2, 3
    ), near AS (
        SELECT d.*, count(*) OVER w AS days, sum(amount) OVER w AS total FROM daily d WHERE amount >= v_ctr * 0.8 AND amount < v_ctr
        WINDOW w AS (PARTITION BY customer_id, flow_type ORDER BY business_date RANGE BETWEEN interval '4 days' PRECEDING AND CURRENT ROW)
    )
    INSERT INTO compliance.aml_alert (rule_code, customer_id, property_code, business_date, amount, detail)
    SELECT DISTINCT ON (customer_id, business_date) '01', customer_id, property_code, business_date, total,
           '최근 5일 중 ' || days || '일, 하루 현금 ' || CASE flow_type WHEN '01' THEN '영수' ELSE '지급' END || '액이 보고 기준 바로 아래입니다. 합계 ' || to_char(total, 'FM999,999,999,999') || '원'
      FROM near WHERE days >= 3 AND business_date BETWEEN p_from AND p_to ORDER BY customer_id, business_date, total DESC
    ON CONFLICT (rule_code, customer_id, business_date) DO NOTHING;
    GET DIAGNOSTICS n = ROW_COUNT;

    -- 02: 500만원 넘게 칩스를 현금으로 바꿨는데 총베팅액이 그 20% 에 못 미침
    INSERT INTO compliance.aml_alert (rule_code, customer_id, property_code, business_date, amount, detail)
    SELECT '02', x.customer_id, x.property_code, x.business_date, x.paid, '칩스 ' || to_char(x.paid, 'FM999,999,999,999') || '원을 현금으로 바꿨으나 총베팅액은 ' || to_char(COALESCE(g.turnover, 0), 'FM999,999,999,999') || '원입니다'
      FROM (SELECT customer_id, min(property_code) AS property_code, business_date, sum(cash_out) AS paid FROM cage.cage_transaction
             WHERE business_date BETWEEN p_from AND p_to AND txn_type = '03' AND txn_status = '01' GROUP BY 1, 3 HAVING sum(cash_out) >= 5000000) x
      LEFT JOIN (SELECT customer_id, business_date, sum(turnover) AS turnover FROM casino.play_session WHERE business_date BETWEEN p_from AND p_to GROUP BY 1, 2) g USING (customer_id, business_date)
     WHERE COALESCE(g.turnover, 0) < x.paid * 0.2
    ON CONFLICT (rule_code, customer_id, business_date) DO NOTHING;
    GET DIAGNOSTICS m = ROW_COUNT; n := n + m;

    -- 03: 위험등급이 높음이 아닌 고객이 이레 동안 낸 현금이 기준을 넘음
    INSERT INTO compliance.aml_alert (rule_code, customer_id, property_code, business_date, amount, detail)
    SELECT '03', z.customer_id, z.property_code, z.business_date, z.week_total, '최근 7일 현금 영수 합계가 ' || to_char(z.week_total, 'FM999,999,999,999') || '원입니다. 위험등급을 다시 확인해 주세요'
      FROM (SELECT y.*, lag(week_total) OVER (PARTITION BY customer_id ORDER BY business_date) AS before_total
              FROM (SELECT customer_id, property_code, business_date, sum(amount) OVER (PARTITION BY customer_id ORDER BY business_date RANGE BETWEEN interval '6 days' PRECEDING AND CURRENT ROW) AS week_total
                      FROM (SELECT customer_id, min(property_code) AS property_code, business_date, sum(amount) AS amount FROM compliance.v_customer_cash WHERE flow_type = '01' AND business_date BETWEEN p_from - 6 AND p_to GROUP BY 1, 3) d) y) z
      JOIN customer.customer c ON c.customer_id = z.customer_id AND c.risk_grade <> '03'
     WHERE z.week_total >= (SELECT common.fn_param('AML_WEEK_AMOUNT', p_to)) AND COALESCE(z.before_total, 0) < (SELECT common.fn_param('AML_WEEK_AMOUNT', p_to)) AND z.business_date BETWEEN p_from AND p_to
    ON CONFLICT (rule_code, customer_id, business_date) DO NOTHING;
    GET DIAGNOSTICS m = ROW_COUNT;
    RETURN n + m;
END $$;
COMMENT ON FUNCTION compliance.fn_scan_aml(date, date) IS '의심거래 탐지 규칙 3종';

-- 누진 구간 계산. 구간마다 넘는 부분에만 그 구간의 요율을 곱한다
CREATE OR REPLACE FUNCTION compliance.fn_progressive(p_levy_type text, p_revenue numeric)
RETURNS numeric LANGUAGE sql STABLE AS $$
    SELECT COALESCE(round(sum((LEAST(GREATEST(p_revenue, 0), COALESCE(upper_amount, GREATEST(p_revenue, 0))) - lower_amount) * levy_rate)), 0)
      FROM compliance.levy_bracket WHERE levy_type = p_levy_type AND lower_amount < GREATEST(p_revenue, 0)
$$;
COMMENT ON FUNCTION compliance.fn_progressive(text, numeric) IS '연간 총매출액에 대한 기금·세금(누진)';

CREATE OR REPLACE FUNCTION compliance.fn_accrue_levy(p_from date, p_to date)
RETURNS bigint LANGUAGE plpgsql AS $$
DECLARE n bigint;
BEGIN
    INSERT INTO compliance.levy AS l (property_code, levy_type, base_month, month_revenue, year_revenue, year_amount, month_amount, updated_at)
    SELECT property_code, levy_type, m, month_revenue, year_revenue, amount, amount - COALESCE(lag(amount) OVER (PARTITION BY property_code, levy_type, date_trunc('year', m) ORDER BY m), 0), now()
      FROM (SELECT r.property_code, b.levy_type, r.m, r.month_revenue, r.year_revenue, compliance.fn_progressive(b.levy_type, r.year_revenue) AS amount
              FROM (SELECT property_code, m, month_revenue, sum(month_revenue) OVER (PARTITION BY property_code, date_trunc('year', m) ORDER BY m) AS year_revenue
                      FROM (SELECT property_code, date_trunc('month', business_date)::date AS m, sum(total_win) AS month_revenue FROM casino.casino_day
                             WHERE business_date BETWEEN date_trunc('year', p_from)::date AND p_to AND close_status = '03' GROUP BY 1, 2) a) r
              CROSS JOIN (VALUES ('01'), ('02')) b(levy_type)) x
    ON CONFLICT (property_code, levy_type, base_month) DO UPDATE
       SET month_revenue = EXCLUDED.month_revenue, year_revenue = EXCLUDED.year_revenue, year_amount = EXCLUDED.year_amount, month_amount = EXCLUDED.month_amount, updated_at = now()
     WHERE l.base_month >= date_trunc('month', p_from)::date;
    GET DIAGNOSTICS n = ROW_COUNT;
    RETURN n;
END $$;
COMMENT ON FUNCTION compliance.fn_accrue_levy(date, date) IS '관광진흥개발기금·개별소비세 적립(영업장별 연간 누계)';

-- 지난달 영업 현황을 감독기관 보고로 만든다. 다음 달 10일까지 낸다(영업준칙 제37조)
CREATE OR REPLACE FUNCTION compliance.fn_build_monthly_report(p_from_month date, p_to_month date)
RETURNS bigint LANGUAGE plpgsql AS $$
DECLARE n bigint; m bigint;
BEGIN
    INSERT INTO compliance.regulatory_report (property_code, report_type, report_month, due_date, content)
    SELECT property_code, '01', mon, (mon + interval '1 month 9 days')::date, jsonb_build_object('입장객수', sum(visit_count), '국적별', jsonb_object_agg(country_name, visit_count))
      FROM (SELECT a.property_code, date_trunc('month', a.business_date)::date AS mon, c.country_name, count(*) AS visit_count
              FROM casino.admission a JOIN common.country c ON c.country_code = a.nationality_code
             WHERE a.business_date >= p_from_month AND a.business_date < p_to_month + interval '1 month' AND a.decision = '01' GROUP BY 1, 2, 3) x GROUP BY 1, 3
    ON CONFLICT (property_code, report_type, report_month) DO NOTHING;
    GET DIAGNOSTICS n = ROW_COUNT;
    INSERT INTO compliance.regulatory_report (property_code, report_type, report_month, due_date, content)
    SELECT property_code, '02', date_trunc('month', business_date)::date AS mon, (date_trunc('month', business_date) + interval '1 month 9 days')::date,
           jsonb_build_object('테이블드롭', sum(table_drop + booth_drop), '테이블매출', sum(table_win), '머신매출', sum(machine_win), '총매출액', sum(total_win), '영업일수', count(*))
      FROM casino.casino_day WHERE business_date >= p_from_month AND business_date < p_to_month + interval '1 month' AND close_status = '03' GROUP BY 1, 3, 4
    ON CONFLICT (property_code, report_type, report_month) DO NOTHING;
    GET DIAGNOSTICS m = ROW_COUNT; n := n + m;
    INSERT INTO compliance.regulatory_report (property_code, report_type, report_month, due_date, content)
    SELECT p.property_code, '03', mon::date, (mon + interval '1 month 9 days')::date,
           (SELECT jsonb_build_object('발행건수', count(*), '발행금액', COALESCE(sum(amount), 0), '상환금액', COALESCE(sum(settled_amount), 0), '미상환금액', COALESCE(sum(amount - settled_amount), 0))
              FROM cage.marker k WHERE k.property_code = p.property_code AND k.issued_date >= mon AND k.issued_date < mon + interval '1 month')
      FROM resort.property p CROSS JOIN generate_series(p_from_month, p_to_month, interval '1 month') mon
    ON CONFLICT (property_code, report_type, report_month) DO NOTHING;
    GET DIAGNOSTICS m = ROW_COUNT;
    RETURN n + m;
END $$;
COMMENT ON FUNCTION compliance.fn_build_monthly_report(date, date) IS '감독기관 월별 보고 작성';

-- ============================================================================
-- 6. 인사: 급여
-- ============================================================================
CREATE OR REPLACE FUNCTION hr.fn_build_payroll(p_from_month date, p_to_month date)
RETURNS bigint LANGUAGE plpgsql AS $$
DECLARE n bigint;
BEGIN
    INSERT INTO hr.payroll (employee_id, pay_month, base_pay, overtime_pay, night_pay, deduction_amount, paid_date)
    SELECT employee_id, m, base_salary, ot, night, round(gross * 0.097) + round(gross * CASE WHEN gross > 5000000 THEN 0.07 WHEN gross > 3500000 THEN 0.04 ELSE 0.02 END), (m + interval '1 month 9 days')::date
      FROM (SELECT e.employee_id, w.m, e.base_salary, round(e.base_salary / 209.0 * 1.5 * w.ot_min / 60) AS ot, round(e.base_salary / 209.0 * 0.5 * w.night_min / 60) AS night,
                   e.base_salary + round(e.base_salary / 209.0 * 1.5 * w.ot_min / 60) + round(e.base_salary / 209.0 * 0.5 * w.night_min / 60) AS gross
              FROM (SELECT employee_id, date_trunc('month', work_date)::date AS m, sum(overtime_minutes) AS ot_min, sum(night_minutes) AS night_min
                      FROM hr.work_schedule WHERE work_date >= p_from_month AND work_date < p_to_month + interval '1 month' GROUP BY 1, 2) w
              JOIN hr.employee e USING (employee_id)) x
    ON CONFLICT (employee_id, pay_month) DO NOTHING;
    GET DIAGNOSTICS n = ROW_COUNT;
    RETURN n;
END $$;
COMMENT ON FUNCTION hr.fn_build_payroll(date, date) IS '월 급여 계산(월 209시간 기준, 연장 1.5배, 야간 0.5배 가산)';

-- ============================================================================
-- 7. 서베일런스: 보관기간이 지난 녹화물 파기
-- ============================================================================
CREATE OR REPLACE FUNCTION surveillance.fn_dispose_recordings(p_date date, p_user text DEFAULT 'SYSTEM')
RETURNS bigint LANGUAGE plpgsql AS $$
DECLARE n bigint;
BEGIN
    UPDATE surveillance.recording r SET recording_status = '02' FROM surveillance.evidence e
     WHERE e.camera_id = r.camera_id AND e.business_date = r.business_date AND e.evidence_status = '01' AND r.recording_status = '01';
    WITH gone AS (
        DELETE FROM surveillance.recording r USING surveillance.camera c WHERE c.camera_id = r.camera_id AND r.expires_on <= p_date AND r.recording_status = '01'
        RETURNING c.property_code, r.business_date, r.size_gb
    )
    INSERT INTO surveillance.recording_disposal AS d (property_code, disposed_date, recorded_date, recording_count, size_gb, disposed_by)
    SELECT property_code, p_date, business_date, count(*), sum(size_gb), p_user FROM gone GROUP BY 1, 3
    ON CONFLICT (property_code, disposed_date, recorded_date) DO UPDATE SET recording_count = d.recording_count + EXCLUDED.recording_count, size_gb = d.size_gb + EXCLUDED.size_gb;
    GET DIAGNOSTICS n = ROW_COUNT;
    UPDATE surveillance.evidence SET evidence_status = '02' WHERE evidence_status = '01' AND hold_until < p_date;
    RETURN n;
END $$;
COMMENT ON FUNCTION surveillance.fn_dispose_recordings(date, text) IS '보관기간이 지난 녹화물 파기와 파기대장 기록. 사건에 묶인 영상은 남긴다';

-- ============================================================================
-- 8. 외부 연동: 전문 넣기. 같은 연동의 같은 열쇠는 한 번만 들어간다
-- ============================================================================
CREATE OR REPLACE FUNCTION integration.fn_enqueue(p_interface text, p_property text, p_key text, p_payload jsonb, p_source_type text, p_source_id bigint, p_date date DEFAULT common.fn_business_date())
RETURNS bigint LANGUAGE plpgsql AS $$
DECLARE v_id bigint;
BEGIN
    PERFORM pg_advisory_xact_lock(hashtext('integration'), hashtext(p_interface || ':' || p_key));
    SELECT message_id INTO v_id FROM integration.message WHERE interface_code = p_interface AND message_key = p_key;
    IF v_id IS NOT NULL THEN RETURN v_id; END IF;
    INSERT INTO integration.message (business_date, interface_code, property_code, message_key, payload, next_attempt_at, source_type, source_id)
    VALUES (p_date, p_interface, p_property, p_key, p_payload, now(), p_source_type, p_source_id) RETURNING message_id INTO v_id;
    RETURN v_id;
END $$;
COMMENT ON FUNCTION integration.fn_enqueue(text, text, text, jsonb, text, bigint, date) IS '연동 전문 등록(중복 방지)';

-- 하루 카드 결제를 매입 요청으로 묶고, 입금일이 된 매입대금을 받는다
CREATE OR REPLACE FUNCTION integration.fn_build_card_settlement(p_from date, p_to date)
RETURNS bigint LANGUAGE plpgsql AS $$
DECLARE n bigint;
BEGIN
    INSERT INTO integration.card_settlement (property_code, business_date, approval_count, approval_amount, fee_amount, deposit_due_date)
    SELECT property_code, business_date, sum(cnt), sum(amt), round(sum(amt) * common.fn_param('CARD_FEE_RATE', p_to) / 100), business_date + common.fn_param('CARD_DEPOSIT_DAYS', p_to)::int
      FROM (SELECT property_code, business_date, count(*) AS cnt, -sum(amount) AS amt FROM hotel.folio_line WHERE business_date BETWEEN p_from AND p_to AND line_type = '11' GROUP BY 1, 2
            UNION ALL SELECT property_code, business_date, count(*), sum(net_amount + vat_amount) FROM resort.facility_sale WHERE business_date BETWEEN p_from AND p_to AND payment_method = '01' AND sale_status = '01' GROUP BY 1, 2) x
     GROUP BY 1, 2 ORDER BY 2, 1 ON CONFLICT (property_code, business_date) DO NOTHING;
    GET DIAGNOSTICS n = ROW_COUNT;
    UPDATE integration.card_settlement SET deposit_amount = approval_amount - fee_amount, deposit_date = deposit_due_date, settlement_status = '02' WHERE settlement_status = '01' AND deposit_due_date BETWEEN p_from AND p_to;
    RETURN n;
END $$;
COMMENT ON FUNCTION integration.fn_build_card_settlement(date, date) IS '카드 매입 요청 작성과 매입대금 입금 처리';

-- ============================================================================
-- 9. 회계: 영업일 전표. 전표마다 차변과 대변이 같다
-- ============================================================================
CREATE OR REPLACE FUNCTION accounting.fn_post_day(p_from date, p_to date)
RETURNS bigint LANGUAGE plpgsql AS $$
DECLARE n bigint;
BEGIN
    INSERT INTO accounting.journal_entry (entry_date, journal_no, line_no, property_code, account_code, debit_amount, credit_amount, source_type, description)
    SELECT d, src || '-' || property_code || '-' || to_char(d, 'YYYYMMDD'), row_number() OVER (PARTITION BY d, property_code, src ORDER BY account_code), property_code, account_code,
           GREATEST(amt, 0), GREATEST(-amt, 0), src, note
      FROM (SELECT d, property_code, src, account_code, sum(amt) AS amt, min(note) AS note
              FROM (
        -- 테이블: 드롭 현금이 들어온 만큼 칩스가 나가고, 카지노가 딴 만큼 칩스가 돌아온다
        SELECT t.business_date AS d, t.property_code, 'CASINO' AS src, v.acct AS account_code, v.amt, '테이블 드롭과 매출' AS note
          FROM (SELECT business_date, property_code, sum(drop_amount) AS dropped, sum(win_amount) AS win FROM casino.table_day WHERE business_date BETWEEN p_from AND p_to AND day_status = '04' GROUP BY 1, 2) t
          CROSS JOIN LATERAL (VALUES ('1010', t.dropped), ('2010', t.win - t.dropped), ('4010', -t.win)) v(acct, amt)
        UNION ALL
        SELECT m.business_date, m.property_code, 'MACHINE', v.acct, v.amt, '머신 투입 현금과 매출'
          FROM (SELECT business_date, property_code, sum(counted_cash) AS cash, sum(bill_in) AS bills, sum(ticket_out - ticket_in) AS tickets, sum(handpay) AS handpay, sum(win_amount) AS win
                  FROM casino.machine_day WHERE business_date BETWEEN p_from AND p_to AND day_status = '04' GROUP BY 1, 2) m
          CROSS JOIN LATERAL (VALUES ('1010', m.cash), ('5900', m.bills - m.cash), ('2020', -m.tickets), ('2030', -m.handpay), ('4020', -m.win)) v(acct, amt)
        UNION ALL
        SELECT t.business_date, t.property_code, 'CAGE', v.acct, v.amt, '환전, 칩스 교환, 크레딧, 티켓'
          FROM (SELECT business_date, property_code, txn_type, sum(cash_in) AS cin, sum(cash_out) AS cout, sum(chip_out) AS chips FROM cage.cage_transaction
                 WHERE business_date BETWEEN p_from AND p_to AND txn_status = '01' GROUP BY 1, 2, 3) t
          CROSS JOIN LATERAL (VALUES ('1010', t.cin - t.cout), (CASE t.txn_type WHEN '01' THEN '1020' WHEN '02' THEN '1020' WHEN '03' THEN '2010' WHEN '04' THEN '2020' WHEN '05' THEN '1110' WHEN '06' THEN '1110' WHEN '07' THEN '2010' ELSE '2030' END,
                              CASE WHEN t.txn_type = '05' THEN t.chips ELSE t.cout - t.cin END), ('2010', CASE WHEN t.txn_type = '05' THEN -t.chips ELSE 0 END)) v(acct, amt)
        UNION ALL
        -- 그날 사들인 외화는 다음 날 은행에 매매기준율로 판다
        SELECT x.business_date, x.property_code, 'FX', v.acct, v.amt, '외화 매각과 환차익'
          FROM (SELECT t.business_date, t.property_code, sum(t.cash_out - t.cash_in) AS cost, round(sum(CASE t.txn_type WHEN '01' THEN 1 ELSE -1 END * t.foreign_amount * r.base_rate)) AS worth
                  FROM cage.cage_transaction t JOIN cage.fx_rate r ON r.rate_date = t.business_date AND r.currency_code = t.currency_code WHERE t.business_date BETWEEN p_from AND p_to AND t.txn_type IN ('01','02') AND t.txn_status = '01' GROUP BY 1, 2) x
          CROSS JOIN LATERAL (VALUES ('1030', x.worth), ('1020', -x.cost), ('4910', x.cost - x.worth)) v(acct, amt)
        UNION ALL
        SELECT c.business_date, c.property_code, 'CAGE', v.acct, v.amt, '환전, 칩스 교환, 크레딧, 티켓'
          FROM cage.cage_day c CROSS JOIN LATERAL (VALUES ('1010', c.bank_in - c.bank_out + c.counted_cash - c.expected_cash), ('1030', c.bank_out - c.bank_in), ('5900', c.expected_cash - c.counted_cash)) v(acct, amt)
         WHERE c.business_date BETWEEN p_from AND p_to AND c.day_status = '04'
        UNION ALL
        SELECT t.d, t.property_code, 'TICKET', v.acct, v.amt, '유효기간이 지났거나 무효로 돌린 티켓'
          FROM (SELECT d, property_code, sum(amount) AS amount
                  FROM (SELECT valid_until + 1 AS d, property_code, amount FROM tito.ticket WHERE ticket_status = '03' AND valid_until + 1 BETWEEN p_from AND p_to
                        UNION ALL SELECT e.event_at::date, k.property_code, k.amount FROM tito.ticket_event e JOIN tito.ticket k USING (ticket_id)
                         WHERE e.event_type = '05' AND e.event_at >= p_from AND e.event_at < p_to + 1) x GROUP BY 1, 2) t
          CROSS JOIN LATERAL (VALUES ('2020', t.amount), ('4900', -t.amount)) v(acct, amt)
        UNION ALL
        SELECT l.business_date, l.property_code, 'HOTEL', v.acct, v.amt, '객실료와 투숙객 결제'
          FROM (SELECT business_date, property_code, line_type, sum(net_amount) AS net, sum(vat_amount) AS vat, sum(amount) AS gross FROM hotel.folio_line
                 WHERE business_date BETWEEN p_from AND p_to AND line_type NOT IN ('02','03') GROUP BY 1, 2, 3) l
          CROSS JOIN LATERAL (VALUES ('1120', l.gross), (CASE l.line_type WHEN '01' THEN '4030' WHEN '04' THEN '4090' WHEN '05' THEN '4090' WHEN '11' THEN '1130' WHEN '12' THEN '1015' WHEN '13' THEN '5050' ELSE '2050' END, -l.net), ('2040', -l.vat)) v(acct, amt)
        UNION ALL
        SELECT s.business_date, s.property_code, 'FACILITY', v.acct, v.amt, '부대업장 매출'
          FROM (SELECT x.business_date, x.property_code, x.payment_method, f.facility_type, sum(x.net_amount) AS net, sum(x.vat_amount) AS vat FROM resort.facility_sale x JOIN resort.facility f USING (facility_id)
                 WHERE x.business_date BETWEEN p_from AND p_to AND x.sale_status = '01' GROUP BY 1, 2, 3, 4) s
          CROSS JOIN LATERAL (VALUES (CASE s.payment_method WHEN '01' THEN '1130' WHEN '02' THEN '1015' WHEN '03' THEN '1120' WHEN '04' THEN '2050' ELSE '5050' END, s.net + s.vat), (CASE s.facility_type WHEN '01' THEN '4040' ELSE '4050' END, -s.net), ('2040', -s.vat)) v(acct, amt)
        UNION ALL
        SELECT p.business_date, p.property_code, 'POINT', v.acct, v.amt, '포인트 적립' FROM (SELECT business_date, property_code, sum(point_amount) AS pt FROM customer.point_ledger WHERE business_date BETWEEN p_from AND p_to AND entry_type IN ('01','02') GROUP BY 1, 2) p
          CROSS JOIN LATERAL (VALUES ('5060', p.pt), ('2050', -p.pt)) v(acct, amt)
        UNION ALL
        SELECT c.deposit_date, c.property_code, 'CARD', v.acct, v.amt, '카드 매입대금 입금' FROM integration.card_settlement c
          CROSS JOIN LATERAL (VALUES ('1030', c.deposit_amount), ('5070', c.approval_amount - c.deposit_amount), ('1130', -c.approval_amount)) v(acct, amt) WHERE c.deposit_date BETWEEN p_from AND p_to
        UNION ALL
        SELECT (l.base_month + interval '1 month - 1 day')::date, l.property_code, 'LEVY', v.acct, v.amt, '관광진흥개발기금·개별소비세 적립' FROM compliance.levy l
          CROSS JOIN LATERAL (VALUES (CASE l.levy_type WHEN '01' THEN '5010' ELSE '5020' END, l.month_amount), (CASE l.levy_type WHEN '01' THEN '2060' ELSE '2070' END, -l.month_amount)) v(acct, amt)
         WHERE (l.base_month + interval '1 month - 1 day')::date BETWEEN p_from AND p_to
        UNION ALL
        SELECT r.paid_date, e.property_code, 'PAYROLL', v.acct, v.amt, to_char(r.pay_month, 'YYYY-MM') || ' 급여' FROM hr.payroll r JOIN hr.employee e USING (employee_id)
          CROSS JOIN LATERAL (VALUES ('5030', r.base_pay + r.overtime_pay + r.night_pay), ('2080', -r.deduction_amount), ('1030', -r.net_pay)) v(acct, amt) WHERE r.paid_date BETWEEN p_from AND p_to
              ) raw GROUP BY 1, 2, 3, 4 HAVING sum(amt) <> 0) j
     ORDER BY d, property_code, src, account_code;
    GET DIAGNOSTICS n = ROW_COUNT;
    RETURN n;
END $$;
COMMENT ON FUNCTION accounting.fn_post_day(date, date) IS '영업일 전표 작성(카지노·머신·케이지·호텔·부대업장·포인트·카드·기금·급여)';

-- ============================================================================
-- 10. DW 적재와 데이터 품질 점검
-- ============================================================================
CREATE OR REPLACE FUNCTION dw.fn_load(p_from date, p_to date)
RETURNS bigint LANGUAGE plpgsql AS $$
DECLARE n bigint; m bigint;
BEGIN
    DELETE FROM dw.fact_casino_day WHERE date_key BETWEEN p_from AND p_to;
    INSERT INTO dw.fact_casino_day (date_key, property_code, game_code, unit_count, drop_amount, win_amount, theo_win, turnover, session_count)
    SELECT u.business_date, u.property_code, u.game_code, u.units, u.dropped, u.win, COALESCE(s.theo, 0), COALESCE(s.turnover, 0), COALESCE(s.cnt, 0)
      FROM (SELECT d.business_date, d.property_code, g.game_code, count(*) FILTER (WHERE d.rated_drop > 0) AS units, sum(d.drop_amount) AS dropped, sum(d.win_amount) AS win
              FROM casino.table_day d JOIN casino.gaming_table g USING (table_id) WHERE d.business_date BETWEEN p_from AND p_to AND d.day_status = '04' GROUP BY 1, 2, 3
            UNION ALL
            SELECT d.business_date, d.property_code, g.game_code, count(*) FILTER (WHERE d.coin_in > 0), sum(d.bill_in), sum(d.win_amount)
              FROM casino.machine_day d JOIN casino.gaming_machine g USING (machine_id) WHERE d.business_date BETWEEN p_from AND p_to AND d.day_status = '04' GROUP BY 1, 2, 3) u
      LEFT JOIN (SELECT business_date, property_code, game_code, sum(theo_win) AS theo, sum(turnover) AS turnover, count(*) AS cnt FROM casino.play_session WHERE business_date BETWEEN p_from AND p_to GROUP BY 1, 2, 3) s
             ON s.business_date = u.business_date AND s.property_code = u.property_code AND s.game_code = u.game_code;
    GET DIAGNOSTICS n = ROW_COUNT;

    DELETE FROM dw.fact_visit_day WHERE date_key BETWEEN p_from AND p_to;
    INSERT INTO dw.fact_visit_day (date_key, property_code, nationality_code, tier_code, visit_count, drop_amount, win_amount)
    SELECT a.business_date, a.property_code, a.nationality_code, COALESCE(b.tier_code, '01'), count(*), COALESCE(sum(s.cash), 0), COALESCE(sum(s.win), 0)
      FROM casino.admission a LEFT JOIN customer.membership b USING (customer_id)
      LEFT JOIN (SELECT admission_id, sum(cash_in) AS cash, sum(casino_win) AS win FROM casino.play_session WHERE business_date BETWEEN p_from AND p_to GROUP BY 1) s ON s.admission_id = a.admission_id
     WHERE a.business_date BETWEEN p_from AND p_to AND a.decision = '01' GROUP BY 1, 2, 3, 4;
    GET DIAGNOSTICS m = ROW_COUNT; n := n + m;

    DELETE FROM dw.fact_revenue_day WHERE date_key BETWEEN p_from AND p_to;
    INSERT INTO dw.fact_revenue_day (date_key, property_code, revenue_type, gross_amount, comp_amount)
    SELECT c.business_date, c.property_code, v.t, v.amt, 0 FROM casino.casino_day c CROSS JOIN LATERAL (VALUES ('01', c.table_win), ('02', c.machine_win)) v(t, amt) WHERE c.business_date BETWEEN p_from AND p_to AND c.close_status = '03'
    UNION ALL
    SELECT h.business_date, h.property_code, '03', h.room_revenue, COALESCE(k.comp, 0) FROM hotel.hotel_day h
      LEFT JOIN (SELECT business_date, property_code, -sum(amount) AS comp FROM hotel.folio_line WHERE business_date BETWEEN p_from AND p_to AND line_type = '13' GROUP BY 1, 2) k USING (business_date, property_code)
     WHERE h.business_date BETWEEN p_from AND p_to
    UNION ALL
    SELECT s.business_date, s.property_code, CASE f.facility_type WHEN '01' THEN '04' ELSE '05' END, sum(s.net_amount), COALESCE(sum(s.net_amount) FILTER (WHERE s.payment_method = '05'), 0)
      FROM resort.facility_sale s JOIN resort.facility f USING (facility_id) WHERE s.business_date BETWEEN p_from AND p_to AND s.sale_status = '01' GROUP BY 1, 2, 3;
    GET DIAGNOSTICS m = ROW_COUNT;
    RETURN n + m;
END $$;
COMMENT ON FUNCTION dw.fn_load(date, date) IS 'DW 일별 사실 적재(같은 기간을 다시 돌려도 결과가 같다)';

CREATE OR REPLACE FUNCTION dw.fn_build_labor_month(p_from_month date, p_to_month date)
RETURNS bigint LANGUAGE plpgsql AS $$
DECLARE n bigint;
BEGIN
    DELETE FROM dw.fact_labor_month WHERE month_key BETWEEN p_from_month AND p_to_month;
    INSERT INTO dw.fact_labor_month (month_key, property_code, segment_code, head_count, worked_hours, overtime_hours, labor_cost)
    SELECT p.pay_month, e.property_code, d.segment_code, count(*), round(sum(w.worked) / 60.0, 1), round(sum(w.ot) / 60.0, 1), sum(p.base_pay + p.overtime_pay + p.night_pay)
      FROM hr.payroll p JOIN hr.employee e USING (employee_id) JOIN hr.department d USING (department_id)
      JOIN (SELECT employee_id, date_trunc('month', work_date)::date AS m, sum(regular_minutes + overtime_minutes) AS worked, sum(overtime_minutes) AS ot FROM hr.work_schedule
             WHERE work_date >= p_from_month AND work_date < p_to_month + interval '1 month' GROUP BY 1, 2) w ON w.employee_id = p.employee_id AND w.m = p.pay_month
     WHERE p.pay_month BETWEEN p_from_month AND p_to_month GROUP BY 1, 2, 3;
    GET DIAGNOSTICS n = ROW_COUNT;
    RETURN n;
END $$;

-- 고객가치: 달마다 지난 12개월을 본다. 90일 넘게 오지 않은 핵심 고객이 이탈 위험이다
CREATE OR REPLACE FUNCTION dw.fn_build_customer_value(p_month date)
RETURNS bigint LANGUAGE plpgsql AS $$
DECLARE n bigint; v_end date := (p_month + interval '1 month')::date;
BEGIN
    DELETE FROM dw.customer_value WHERE snapshot_month = p_month;
    INSERT INTO dw.customer_value (snapshot_month, customer_id, visit_count, last_visit_date, theo_win, actual_win, comp_amount, segment_code)
    SELECT p_month, x.customer_id, x.visits, x.last_visit, x.theo, x.win, COALESCE(c.comp, 0),
           CASE WHEN v_end - x.last_visit > 180 THEN '05' WHEN v_end - x.last_visit > 90 AND x.theo >= 3000000 THEN '04' WHEN x.theo >= 10000000 THEN '01' WHEN x.visits >= 4 THEN '02' ELSE '03' END
      FROM (SELECT customer_id, count(DISTINCT business_date) AS visits, max(business_date) AS last_visit, sum(theo_win) AS theo, sum(casino_win) AS win
              FROM casino.play_session WHERE business_date >= v_end - interval '1 year' AND business_date < v_end GROUP BY 1) x
      LEFT JOIN (SELECT customer_id, sum(amount) AS comp FROM customer.comp WHERE issued_date >= v_end - interval '1 year' AND issued_date < v_end AND comp_status <> '03' GROUP BY 1) c USING (customer_id);
    GET DIAGNOSTICS n = ROW_COUNT;
    RETURN n;
END $$;
COMMENT ON FUNCTION dw.fn_build_customer_value(date) IS '월말 고객가치 점수와 고객군';

CREATE OR REPLACE FUNCTION dw.fn_check_quality(p_date date)
RETURNS bigint LANGUAGE plpgsql AS $$
DECLARE n bigint;
BEGIN
    INSERT INTO dw.dq_result AS q (check_date, check_code, check_name, error_count)
    SELECT p_date, code, name, cnt FROM (
        SELECT 'DQ-01' AS code, '카지노 마감이 확정되지 않은 사업장' AS name, (SELECT count(*) FROM resort.property p WHERE NOT EXISTS (SELECT 1 FROM casino.casino_day c WHERE c.property_code = p.property_code AND c.business_date = p_date AND c.close_status = '03'))::int AS cnt
        UNION ALL SELECT 'DQ-02', '야간감사가 끝나지 않은 호텔', (SELECT count(*) FROM resort.property p WHERE p.hotel_yn = 'Y' AND NOT EXISTS (SELECT 1 FROM hotel.night_audit a WHERE a.property_code = p.property_code AND a.business_date = p_date AND a.audit_status = '02'))::int
        UNION ALL SELECT 'DQ-03', '개시칩스가 전날 마감칩스와 다른 테이블', (SELECT count(*) FROM casino.table_day t JOIN casino.table_day y ON y.table_id = t.table_id AND y.business_date = p_date - 1 WHERE t.business_date = p_date AND t.opening_amount <> y.closing_amount)::int
        UNION ALL SELECT 'DQ-04', '머신매출이 총베팅액 - 총당첨액과 다른 머신', (SELECT count(*) FROM casino.machine_day WHERE business_date = p_date AND win_amount <> coin_in - coin_out)::int
        UNION ALL SELECT 'DQ-05', '칩스 총량이 맞지 않는 사업장(고객 보유분이 음수)', (SELECT count(*) FROM resort.property p JOIN cage.cage_day c ON c.property_code = p.property_code AND c.business_date = p_date
                 WHERE p.chip_stock < c.counted_chip + (SELECT sum(closing_amount) FROM casino.table_day t WHERE t.property_code = p.property_code AND t.business_date = p_date))::int
        UNION ALL SELECT 'DQ-06', '차변과 대변이 다른 전표', (SELECT count(*) FROM (SELECT journal_no FROM accounting.journal_entry WHERE entry_date = p_date GROUP BY 1 HAVING sum(debit_amount) <> sum(credit_amount)) x)::int
        UNION ALL SELECT 'DQ-07', '머신이 발권한 금액과 티켓 합계가 다른 사업장', (SELECT count(*) FROM (SELECT property_code, sum(ticket_out) AS amt FROM casino.machine_day WHERE business_date = p_date GROUP BY 1) m
                 JOIN (SELECT property_code, sum(amount) AS amt FROM tito.ticket WHERE business_date = p_date GROUP BY 1) t USING (property_code) WHERE m.amt <> t.amt)::int
        UNION ALL SELECT 'DQ-08', 'DW 매출과 카지노 일마감이 다른 사업장', (SELECT count(*) FROM casino.casino_day c JOIN (SELECT property_code, sum(gross_amount) AS amt FROM dw.fact_revenue_day WHERE date_key = p_date AND revenue_type IN ('01','02') GROUP BY 1) f USING (property_code)
                 WHERE c.business_date = p_date AND c.total_win <> f.amt)::int
        UNION ALL SELECT 'DQ-09', '사유 없이 확정된 마감 차이', (SELECT count(*) FROM casino.variance v JOIN casino.casino_day c USING (property_code, business_date) WHERE v.business_date = p_date AND c.close_status = '03' AND v.reason_code IS NULL)::int
        UNION ALL SELECT 'DQ-10', '고객확인 기한이 지난 고객의 300만원 이상 거래', (SELECT count(*) FROM casino.play_session s JOIN customer.customer c USING (customer_id) WHERE s.business_date = p_date AND s.table_id IS NOT NULL
                 AND s.cash_in >= (SELECT common.fn_param('KYC_CHIP_AMOUNT', p_date)) AND (c.next_kyc_date IS NULL OR c.next_kyc_date < p_date))::int
        UNION ALL SELECT 'DQ-11', '출입제한 기간에 입장한 고객', (SELECT count(*) FROM casino.admission a JOIN customer.exclusion e USING (customer_id) WHERE a.business_date = p_date AND a.decision = '01' AND e.exclusion_status = '01'
                 AND a.business_date >= e.start_date AND a.business_date <= COALESCE(e.end_date, DATE 'infinity') AND (e.property_code IS NULL OR e.property_code = a.property_code))::int
        UNION ALL SELECT 'DQ-12', '보관기간 안인데 녹화 기록이 없는 카메라', (SELECT count(*) FROM surveillance.camera c WHERE c.installed_date <= p_date AND p_date + c.retention_days > common.fn_business_date() AND NOT EXISTS (SELECT 1 FROM surveillance.recording r WHERE r.camera_id = c.camera_id AND r.business_date = p_date))::int) x
    ON CONFLICT (check_date, check_code) DO UPDATE SET error_count = EXCLUDED.error_count, checked_at = now();
    SELECT sum(error_count) INTO n FROM dw.dq_result WHERE check_date = p_date;
    RETURN n;
END $$;
COMMENT ON FUNCTION dw.fn_check_quality(date) IS '데이터 품질 점검 12종. 돌려주는 값은 오류 건수 합계';

\echo '03_routines 완료'

-- ============================================================================
--  casino : 복합리조트 업무 테스트용 데모 데이터베이스
--  07. 업무 뷰 / 구체화 뷰 / 트리거 (데이터 적재 후 실행)
--  대상: PostgreSQL 16 이상
-- ============================================================================
\set ON_ERROR_STOP on
SET client_min_messages = warning;
SET timezone TO 'Asia/Seoul';

-- ---------------------------------------------------------------------------
-- 1. 카지노
-- ---------------------------------------------------------------------------
CREATE OR REPLACE VIEW casino.v_table_day AS
SELECT d.business_date, d.property_code, p.short_name AS property_name, d.table_id, t.table_no, t.game_code, g.game_name, t.zone_code, common.fn_code_name('TABLE_ZONE', t.zone_code) AS zone_name,
       d.opening_amount, d.fill_amount, d.credit_amount, d.closing_amount, d.drop_amount, d.rated_drop, d.win_amount, round(100 * d.win_amount / nullif(d.drop_amount, 0), 1) AS hold_rate, round(100 * g.expected_hold, 1) AS expected_hold,
       d.day_status, common.fn_code_name('TABLE_DAY_STATUS', d.day_status) AS day_status_name, d.closed_by
  FROM casino.table_day d JOIN casino.gaming_table t USING (table_id) JOIN casino.game g USING (game_code) JOIN resort.property p ON p.property_code = d.property_code;
COMMENT ON VIEW casino.v_table_day IS '테이블 일마감과 홀드율';

-- 이론배당률과 실제배당률. 차이가 5%p 를 넘으면 검사기관에 알려야 한다(시행규칙 별표 9)
CREATE OR REPLACE VIEW casino.v_machine_payout AS
SELECT m.machine_id, m.property_code, m.machine_no, g.game_name, m.manufacturer, m.model_name, m.theo_payout_rate, x.days, x.coin_in, x.coin_out, round(100 * x.coin_out / nullif(x.coin_in, 0), 2) AS actual_payout_rate,
       round(100 * x.coin_out / nullif(x.coin_in, 0) - m.theo_payout_rate, 2) AS deviation, abs(100 * x.coin_out / nullif(x.coin_in, 0) - m.theo_payout_rate) >= common.fn_param('PAYOUT_DEVIATION') AS must_report, m.inspection_valid_until
  FROM casino.gaming_machine m JOIN casino.game g USING (game_code)
  JOIN (SELECT machine_id, count(*) AS days, sum(coin_in) AS coin_in, sum(coin_out) AS coin_out FROM casino.machine_day WHERE business_date > common.fn_business_date() - 365 GROUP BY 1) x USING (machine_id) WHERE m.machine_status <> '03';
COMMENT ON VIEW casino.v_machine_payout IS '머신별 최근 1년 실제배당률과 이론배당률의 차이';

-- 유통 칩스: 회사가 가진 총액에서 케이지와 테이블에 있는 것을 뺀 나머지는 고객이 갖고 있다.
-- 영업 중에는 트레이에 남은 칩스를 알 수 없으므로 실사를 마친 날만 보여 준다
CREATE OR REPLACE VIEW casino.v_chip_position AS
SELECT c.business_date, c.property_code, p.chip_stock, c.counted_chip AS cage_chip, t.table_chip, p.chip_stock - c.counted_chip - t.table_chip AS outstanding_chip
  FROM cage.cage_day c JOIN resort.property p USING (property_code)
  JOIN (SELECT property_code, business_date, sum(closing_amount) AS table_chip FROM casino.table_day WHERE day_status <> '01' GROUP BY 1, 2) t USING (property_code, business_date)
 WHERE c.counted_chip IS NOT NULL;
COMMENT ON VIEW casino.v_chip_position IS '칩스 총량 대사(케이지 + 테이블 + 고객 보유)';

-- ---------------------------------------------------------------------------
-- 2. 호텔
-- ---------------------------------------------------------------------------
CREATE OR REPLACE VIEW hotel.v_folio_balance AS
SELECT f.folio_id, f.folio_no, f.property_code, f.stay_id, f.customer_id, f.folio_status, COALESCE(x.charge, 0) AS charge_amount, COALESCE(x.payment, 0) AS payment_amount, COALESCE(x.balance, 0) AS balance
  FROM hotel.folio f LEFT JOIN LATERAL (SELECT sum(l.amount) FILTER (WHERE l.line_type < '10') AS charge, -sum(l.amount) FILTER (WHERE l.line_type > '10') AS payment, sum(l.amount) AS balance
                                          FROM hotel.folio_line l WHERE l.folio_id = f.folio_id AND l.business_date >= f.opened_date) x ON true;
COMMENT ON VIEW hotel.v_folio_balance IS '고객계정별 청구·결제·잔액. 투숙객 몇 명을 볼 때 쓴다. 모든 계정을 훑을 때는 folio_line 을 바로 더하는 편이 빠르다';

CREATE OR REPLACE VIEW hotel.v_room_board AS
SELECT r.room_id, r.property_code, r.room_no, r.floor_no, t.type_code, t.type_name, r.room_status, common.fn_code_name('ROOM_STATUS', r.room_status) AS room_status_name, s.stay_id, c.customer_name, s.check_in_date, s.planned_departure_date
  FROM hotel.room r JOIN hotel.room_type t USING (room_type_id) LEFT JOIN hotel.stay s ON s.room_id = r.room_id AND s.stay_status = '01' LEFT JOIN customer.customer c ON c.customer_id = s.customer_id;
COMMENT ON VIEW hotel.v_room_board IS '객실 현황판';

-- ---------------------------------------------------------------------------
-- 3. 준법: 기한이 있는 일 모음
-- ---------------------------------------------------------------------------
CREATE OR REPLACE VIEW compliance.v_deadline AS
SELECT '고액현금거래보고' AS item, r.report_no AS ref, NULL::char(3) AS property_code, r.due_date, r.report_status AS status FROM compliance.ctr_report r WHERE r.report_status IN ('01','04')
UNION ALL SELECT '의심거래보고', report_no, NULL, due_date, report_status FROM compliance.str_report WHERE report_status IN ('01','04')
UNION ALL SELECT '감독기관 월별 보고', common.fn_code_name('REG_REPORT_TYPE', report_type) || ' ' || to_char(report_month, 'YYYY-MM'), property_code, due_date, report_status FROM compliance.regulatory_report WHERE report_status IN ('01','04')
UNION ALL SELECT '영상 열람 신청', request_no, property_code, due_date, request_status FROM surveillance.footage_request WHERE request_status = '01'
UNION ALL SELECT '인허가 만료', common.fn_code_name('LICENSE_TYPE', license_type), property_code, valid_until, '01' FROM resort.license WHERE valid_until <= common.fn_business_date() + 90
UNION ALL SELECT '머신 검사 만료', machine_no, property_code, inspection_valid_until, '01' FROM casino.gaming_machine WHERE machine_status <> '03' AND inspection_valid_until <= common.fn_business_date() + 90;
COMMENT ON VIEW compliance.v_deadline IS '기한이 다가오거나 지난 보고·검사·인허가';

-- ---------------------------------------------------------------------------
-- 4. 서베일런스: 카메라가 비추지 않는 테이블과 머신
-- ---------------------------------------------------------------------------
CREATE OR REPLACE VIEW surveillance.v_blind_spot AS
SELECT x.property_code, x.kind, x.unit_no, CASE WHEN x.cameras = 0 THEN '비추는 카메라가 없음' ELSE '비추는 카메라가 모두 고장' END AS problem
  FROM (SELECT t.property_code, '테이블' AS kind, t.table_no AS unit_no, count(c.camera_id) AS cameras, count(c.camera_id) FILTER (WHERE c.camera_status = '01') AS working
          FROM casino.gaming_table t LEFT JOIN surveillance.camera_target g ON g.table_id = t.table_id LEFT JOIN surveillance.camera c USING (camera_id) WHERE t.table_status = '01' GROUP BY t.table_id
        UNION ALL
        SELECT m.property_code, '머신', m.machine_no, count(c.camera_id), count(c.camera_id) FILTER (WHERE c.camera_status = '01')
          FROM casino.gaming_machine m LEFT JOIN surveillance.camera_target g ON g.machine_id = m.machine_id LEFT JOIN surveillance.camera c USING (camera_id) WHERE m.machine_status <> '03' GROUP BY m.machine_id) x WHERE x.working = 0;
COMMENT ON VIEW surveillance.v_blind_spot IS '사각지대: 비추는 카메라가 없거나 모두 고장 난 테이블·머신';

-- ---------------------------------------------------------------------------
-- 5. 외부 연동 현황
-- ---------------------------------------------------------------------------
CREATE OR REPLACE VIEW integration.v_interface_status AS
SELECT i.interface_code, i.interface_name, p.partner_name, i.direction, i.trigger_type, i.interface_status, x.last_success_at, COALESCE(x.waiting, 0) AS waiting, COALESCE(x.stopped, 0) AS stopped, COALESCE(x.done_30d, 0) AS done_30d, x.first_try_rate
  FROM integration.interface i JOIN integration.partner p USING (partner_code)
  LEFT JOIN (SELECT interface_code, max(completed_at) FILTER (WHERE message_status = '02') AS last_success_at, count(*) FILTER (WHERE message_status IN ('01','03')) AS waiting, count(*) FILTER (WHERE message_status = '04') AS stopped,
                    count(*) FILTER (WHERE message_status = '02') AS done_30d, round(100.0 * count(*) FILTER (WHERE message_status = '02' AND attempt_count = 1) / nullif(count(*) FILTER (WHERE message_status = '02'), 0), 1) AS first_try_rate
               FROM integration.message WHERE created_at >= common.fn_business_date() - 30 GROUP BY 1
             UNION ALL   -- 머신 상태 변화는 전문 없이 machine_event 에 바로 쌓인다
             SELECT 'SLOT-EVENT', max(event_at), 0, 0, count(*), 100.0 FROM integration.machine_event WHERE event_at >= common.fn_business_date() - 30) x USING (interface_code);
COMMENT ON VIEW integration.v_interface_status IS '연동별 최근 30일 처리 현황';

-- ---------------------------------------------------------------------------
-- 6. 인사와 단가
-- ---------------------------------------------------------------------------
-- 근무기록은 월별 파티션이다. 기간을 인자로 받아야 필요한 달만 읽는다
CREATE OR REPLACE FUNCTION hr.fn_weekly_hours(p_from date, p_to date DEFAULT 'infinity')
RETURNS TABLE (employee_id bigint, property_code character(3), week_start date, worked_hours numeric, overtime_hours numeric) LANGUAGE sql STABLE PARALLEL SAFE AS $$
SELECT w.employee_id, w.property_code, date_trunc('week', w.work_date)::date, round(sum(w.regular_minutes + w.overtime_minutes) FILTER (WHERE w.attendance_status IN ('01','02')) / 60.0, 1), round(sum(w.overtime_minutes) / 60.0, 1)
  FROM hr.work_schedule w WHERE w.work_date >= date_trunc('week', p_from)::date AND w.work_date <= p_to GROUP BY 1, 2, 3 $$;
COMMENT ON FUNCTION hr.fn_weekly_hours(date, date) IS '직원별 주 근로시간. p_from 이 든 주의 월요일부터';
CREATE OR REPLACE VIEW pricing.v_price_deviation AS
SELECT o.po_no, o.property_code, o.order_date, s.supplier_name, i.item_name, l.quantity, i.unit_name, l.contract_price, l.order_price, round(100.0 * (l.order_price - l.contract_price) / l.contract_price, 1) AS deviation_rate, round(l.quantity * (l.order_price - l.contract_price)) AS over_amount
  FROM pricing.purchase_order_line l JOIN pricing.purchase_order o USING (po_id) JOIN pricing.supplier s USING (supplier_id) JOIN pricing.item i USING (item_id) WHERE l.order_price <> l.contract_price AND o.po_status <> '03';
COMMENT ON VIEW pricing.v_price_deviation IS '계약단가와 다르게 발주한 건';

-- ---------------------------------------------------------------------------
-- 7. 월별 매출 구체화 뷰 (영업일 마감이 REFRESH … CONCURRENTLY 로 갱신한다)
-- ---------------------------------------------------------------------------
DROP MATERIALIZED VIEW IF EXISTS dw.mv_revenue_month;
CREATE MATERIALIZED VIEW dw.mv_revenue_month AS
SELECT d.month_start, f.property_code, f.revenue_type, sum(f.gross_amount) AS gross_amount, sum(f.comp_amount) AS comp_amount, count(DISTINCT f.date_key) AS days FROM dw.fact_revenue_day f JOIN dw.dim_date d USING (date_key) GROUP BY 1, 2, 3 WITH DATA;
CREATE UNIQUE INDEX ux_mv_revenue_month ON dw.mv_revenue_month (month_start, property_code, revenue_type);
COMMENT ON MATERIALIZED VIEW dw.mv_revenue_month IS '월·사업장·부문별 매출';

-- ---------------------------------------------------------------------------
-- 8. 트리거
-- ---------------------------------------------------------------------------
-- 기준이 되는 표를 고치면 전후 값을 감사로그에 남긴다
CREATE OR REPLACE FUNCTION audit.trg_fn_row_audit()
RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE v_old jsonb := CASE WHEN TG_OP <> 'INSERT' THEN to_jsonb(OLD) END; v_new jsonb := CASE WHEN TG_OP <> 'DELETE' THEN to_jsonb(NEW) END;
BEGIN
    INSERT INTO audit.audit_log (logged_at, user_id, action_type, target_schema, target_table, target_key, customer_id, app_name, before_data, after_data)
    VALUES (now(), left(common.fn_actor(), 30), TG_OP, TG_TABLE_SCHEMA, TG_TABLE_NAME, COALESCE(v_new, v_old) ->> TG_ARGV[0], (COALESCE(v_new, v_old) ->> 'customer_id')::bigint, left(current_setting('application_name', true), 50), v_old, v_new);
    RETURN NULL;
END $$;
DO $$ DECLARE r record; BEGIN
    FOR r IN SELECT * FROM (VALUES ('customer.customer','customer_id'), ('customer.exclusion','exclusion_id'), ('cage.credit_line','customer_id'), ('pricing.price_agreement','agreement_id'), ('casino.gaming_table','table_id'), ('casino.gaming_machine','machine_id'),
                                   ('common.business_parameter','param_code'), ('surveillance.camera','camera_id'), ('common.app_user','user_id')) v(tbl, key) LOOP
        EXECUTE format('DROP TRIGGER IF EXISTS trg_row_audit ON %s', r.tbl);
        EXECUTE format('CREATE TRIGGER trg_row_audit AFTER INSERT OR UPDATE OR DELETE ON %s FOR EACH ROW EXECUTE FUNCTION audit.trg_fn_row_audit(%L)', r.tbl, r.key);
    END LOOP;
END $$;
-- 로그인 시각만 바뀐 사용자 수정은 남기지 않는다
DROP TRIGGER IF EXISTS trg_row_audit ON common.app_user;
CREATE TRIGGER trg_row_audit AFTER UPDATE ON common.app_user FOR EACH ROW WHEN (OLD.role_code IS DISTINCT FROM NEW.role_code OR OLD.property_code IS DISTINCT FROM NEW.property_code OR OLD.user_status IS DISTINCT FROM NEW.user_status) EXECUTE FUNCTION audit.trg_fn_row_audit('user_id');

-- 기록은 고치거나 지울 수 없다
CREATE OR REPLACE FUNCTION audit.trg_fn_append_only()
RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION '%.% 는 고치거나 지울 수 없는 기록입니다', TG_TABLE_SCHEMA, TG_TABLE_NAME USING ERRCODE = 'insufficient_privilege'; END $$;
DO $$ DECLARE t text; BEGIN
    FOREACH t IN ARRAY ARRAY['audit.audit_log','audit.personal_data_access_log','tito.ticket_event','integration.message_attempt','surveillance.incident_action','surveillance.recording_disposal'] LOOP
        EXECUTE format('DROP TRIGGER IF EXISTS trg_append_only ON %s', t);
        EXECUTE format('CREATE TRIGGER trg_append_only BEFORE %s ON %s FOR EACH ROW EXECUTE FUNCTION audit.trg_fn_append_only()', CASE WHEN t = 'surveillance.recording_disposal' THEN 'DELETE' ELSE 'UPDATE OR DELETE' END, t);
    END LOOP;
END $$;

-- 확정한 마감은 고칠 수 없다
CREATE OR REPLACE FUNCTION casino.trg_fn_confirmed_day()
RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION '% % 마감은 확정되어 고칠 수 없습니다', OLD.property_code, OLD.business_date USING ERRCODE = 'P0001'; END $$;
DROP TRIGGER IF EXISTS trg_confirmed_day ON casino.table_day;
CREATE TRIGGER trg_confirmed_day BEFORE UPDATE OR DELETE ON casino.table_day FOR EACH ROW WHEN (OLD.day_status = '04') EXECUTE FUNCTION casino.trg_fn_confirmed_day();
DROP TRIGGER IF EXISTS trg_confirmed_day ON casino.machine_day;
CREATE TRIGGER trg_confirmed_day BEFORE UPDATE OR DELETE ON casino.machine_day FOR EACH ROW WHEN (OLD.day_status = '04') EXECUTE FUNCTION casino.trg_fn_confirmed_day();
DROP TRIGGER IF EXISTS trg_confirmed_day ON casino.casino_day;
CREATE TRIGGER trg_confirmed_day BEFORE UPDATE OR DELETE ON casino.casino_day FOR EACH ROW WHEN (OLD.close_status = '03') EXECUTE FUNCTION casino.trg_fn_confirmed_day();
DROP TRIGGER IF EXISTS trg_confirmed_day ON cage.cage_day;
CREATE TRIGGER trg_confirmed_day BEFORE UPDATE OR DELETE ON cage.cage_day FOR EACH ROW WHEN (OLD.day_status = '04') EXECUTE FUNCTION casino.trg_fn_confirmed_day();

-- 카지노 마감을 확정한 뒤에는 그날의 칩스전표와 케이지 거래를 새로 넣을 수 없다
CREATE OR REPLACE FUNCTION casino.trg_fn_open_day_only()
RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF EXISTS (SELECT 1 FROM casino.casino_day WHERE property_code = NEW.property_code AND business_date = NEW.business_date AND close_status = '03') THEN
        RAISE EXCEPTION '% 카지노는 % 마감을 확정했습니다. 다음 영업일에 처리해 주세요', NEW.property_code, NEW.business_date USING ERRCODE = 'P0001';
    END IF;
    RETURN NEW;
END $$;
DROP TRIGGER IF EXISTS trg_open_day_only ON casino.chip_slip;
CREATE TRIGGER trg_open_day_only BEFORE INSERT OR UPDATE ON casino.chip_slip FOR EACH ROW EXECUTE FUNCTION casino.trg_fn_open_day_only();
DROP TRIGGER IF EXISTS trg_open_day_only ON cage.cage_transaction;
CREATE TRIGGER trg_open_day_only BEFORE INSERT ON cage.cage_transaction FOR EACH ROW EXECUTE FUNCTION casino.trg_fn_open_day_only();

-- 야간감사를 마친 호텔에는 그날 고객계정에 더 올릴 수 없다
CREATE OR REPLACE FUNCTION hotel.trg_fn_audited_day()
RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF EXISTS (SELECT 1 FROM hotel.night_audit WHERE property_code = NEW.property_code AND business_date = NEW.business_date AND audit_status = '02') THEN
        RAISE EXCEPTION '% 호텔은 % 야간감사를 마쳤습니다. 다음 영업일에 처리해 주세요', NEW.property_code, NEW.business_date USING ERRCODE = 'P0001';
    END IF;
    RETURN NEW;
END $$;
DROP TRIGGER IF EXISTS trg_audited_day ON hotel.folio_line;
CREATE TRIGGER trg_audited_day BEFORE INSERT ON hotel.folio_line FOR EACH ROW EXECUTE FUNCTION hotel.trg_fn_audited_day();

-- 티켓은 한 번만 쓸 수 있다
CREATE OR REPLACE FUNCTION tito.trg_fn_ticket_once()
RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION '이미 처리한 티켓입니다(%)', common.fn_code_name('TICKET_STATUS', OLD.ticket_status) USING ERRCODE = 'P0001'; END $$;
DROP TRIGGER IF EXISTS trg_ticket_once ON tito.ticket;
CREATE TRIGGER trg_ticket_once BEFORE UPDATE OF ticket_status ON tito.ticket FOR EACH ROW WHEN (OLD.ticket_status <> '01') EXECUTE FUNCTION tito.trg_fn_ticket_once();

\echo '07_views_triggers 완료'

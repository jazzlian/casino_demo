-- ============================================================================
--  casino 업무 샘플 트랜잭션 : 20. 카지노 일마감 (칩스전표 → 마감칩스 → 3인 계수 → 머신 → 케이지 실사 → 확정)
--
--  * 파일 전체를 한 번에 실행한다(psql -f, DBeaver "스크립트 실행", pgAdmin 실행 버튼).
--  * 마지막이 ROLLBACK 이라 데이터는 바뀌지 않는다. 실제로 저장하려면 COMMIT 으로 바꾼다.
--  * 처리 중인 키는 임시 테이블 tx 한 행에 모아 두고 다음 단계에서 이어 쓴다(트랜잭션이 끝나면 사라진다).
-- ============================================================================
BEGIN;
SET LOCAL casino.user_id = 'DEMO';   -- 감사로그에 남을 사용자

-- 0) 입력값: 제주 카지노에서 오늘 드롭이 가장 큰 테이블
CREATE TEMP TABLE tx ON COMMIT DROP AS
SELECT common.fn_business_date() AS biz_date, s.property_code, s.table_id, t.table_no, d.opening_amount,
       (SELECT user_id FROM common.app_user WHERE role_code = 'PIT' AND property_code = 'CJU' ORDER BY user_id LIMIT 1) AS pit,
       (SELECT user_id FROM common.app_user WHERE role_code = 'CAGE' AND property_code = 'CJU' ORDER BY user_id LIMIT 1) AS cage,
       (SELECT user_id FROM common.app_user WHERE role_code = 'CASINO_MANAGER' AND property_code = 'CJU' ORDER BY user_id LIMIT 1) AS manager
FROM (SELECT property_code, table_id, sum(cash_in) AS cash FROM casino.play_session WHERE business_date = common.fn_business_date() AND property_code = 'CJU' AND table_id IS NOT NULL GROUP BY 1, 2 ORDER BY 3 DESC LIMIT 1) s
JOIN casino.gaming_table t USING (table_id) JOIN casino.table_day d ON d.table_id = s.table_id AND d.business_date = common.fn_business_date();

-- 1) 칩스전표(필): 케이지에서 테이블로 5천만원. 딜러, 감독자, 칩스관리자가 서명한다
INSERT INTO casino.chip_slip (slip_no, business_date, property_code, table_id, slip_type, amount, issued_at, dealer_name, supervisor_user_id, cage_user_id)
SELECT 'DEMO-F-1', biz_date, property_code, table_id, '01', 50000000, common.fn_business_now(), '김딜러', pit, cage FROM tx;

-- 2) 잘못 쓴 전표는 고치지 않고 무효로 돌린 뒤 새로 쓴다
INSERT INTO casino.chip_slip (slip_no, business_date, property_code, table_id, slip_type, amount, issued_at, dealer_name, supervisor_user_id, cage_user_id)
SELECT 'DEMO-R-1', biz_date, property_code, table_id, '02', 30000000, common.fn_business_now(), '김딜러', pit, cage FROM tx;
UPDATE casino.chip_slip SET slip_status = '02', void_reason = '금액을 잘못 적음', voided_by = (SELECT manager FROM tx) WHERE slip_no = 'DEMO-R-1';

-- 3) 영업 종료: 남은 시간을 채운다. 실제 업무라면 필요 없는, 데모 데이터만의 단계다
CALL sim.casino_play(common.fn_business_date(), common.fn_business_date(), 9, 24, 'CJU');

-- 4) 테이블 하나를 직접 마감: 트레이에 남은 칩스를 액면별로 센다. 여기서는 이론값보다 5만원 모자라게 센다
CREATE TEMP TABLE tray ON COMMIT DROP AS
SELECT t.table_id, t.biz_date, t.opening_amount + 50000000 - g.cash + g.win - 50000 AS closing FROM tx t
CROSS JOIN LATERAL (SELECT COALESCE(sum(cash_in), 0) AS cash, COALESCE(sum(casino_win), 0) AS win FROM casino.play_session s WHERE s.table_id = t.table_id AND s.business_date = t.biz_date) g;
INSERT INTO casino.table_day_chip (table_id, business_date, chip_code, quantity, amount)
SELECT t.table_id, t.biz_date, c.chip_code, c.quantity, c.amount FROM tray t CROSS JOIN LATERAL casino.fn_split_chips(t.closing) c WHERE c.quantity > 0;
UPDATE casino.table_day d SET closing_amount = t.closing, day_status = '02', closed_at = now(), closed_by = x.pit FROM tray t, tx x WHERE d.table_id = t.table_id AND d.business_date = t.biz_date;

-- 5) 나머지 테이블과 머신, 계수, 케이지 실사는 자동 입력으로 채운다
CALL sim.count_casino(common.fn_business_date(), common.fn_business_date(), 'CJU');

-- 6) 계수 집계표: 계산, 집계표 작성, 감독이 서로 다른 세 사람이다(영업준칙)
SELECT common.fn_code_name('COUNT_TYPE', c.count_type) AS 계수, a.user_name AS 계산, b.user_name AS 집계표, d.user_name AS 감독, k.user_name AS 분리열쇠, c.expected_amount AS 예상, c.counted_amount AS 실제, c.counted_amount - c.expected_amount AS 차이
FROM tx t JOIN casino.count_session c ON c.property_code = t.property_code AND c.business_date = t.biz_date
JOIN common.app_user a ON a.user_id = c.counter_user_id JOIN common.app_user b ON b.user_id = c.recorder_user_id JOIN common.app_user d ON d.user_id = c.supervisor_user_id JOIN common.app_user k ON k.user_id = c.removal_key_user_id ORDER BY c.count_type;

-- 7) 직접 마감한 테이블의 매출 = 드롭 + 마감 + 회수 - 개시 - 필
SELECT v.table_no AS 테이블, v.opening_amount AS 개시, v.fill_amount AS 필, v.credit_amount AS 회수, v.closing_amount AS 마감, v.drop_amount AS 드롭, v.win_amount AS 매출, v.hold_rate AS "홀드율(%)" FROM tx t JOIN casino.v_table_day v ON v.table_id = t.table_id AND v.business_date = t.biz_date;

-- 8) 확정. 확정한 뒤에는 그날의 전표와 거래를 더 넣거나 고칠 수 없다
SELECT casino.fn_confirm_day(biz_date, biz_date, property_code, manager) AS 확정한사업장 FROM tx;
SELECT d.visitor_count AS 입장객, d.table_drop + d.booth_drop AS 드롭, d.table_win AS 테이블매출, d.machine_win AS 머신매출, d.total_win AS 총매출액, common.fn_code_name('CLOSE_STATUS', d.close_status) AS 상태 FROM tx t JOIN casino.casino_day d ON d.property_code = t.property_code AND d.business_date = t.biz_date;
SELECT p.chip_stock AS 칩스총액, p.cage_chip AS 케이지, p.table_chip AS 테이블, p.outstanding_chip AS 고객보유 FROM tx t JOIN casino.v_chip_position p ON p.property_code = t.property_code AND p.business_date = t.biz_date;
ROLLBACK;   -- 저장하려면 COMMIT;

-- ============================================================================
--  casino 업무 샘플 쿼리 : 04. 카지노 운영(CMS)
-- ============================================================================

-- [04-01] 어제 카지노 마감
-- 용도: 사업장별 드롭, 매출, 홀드율
SELECT p.short_name AS 사업장, d.visitor_count AS 입장객, d.table_count AS 가동테이블, d.table_drop + d.booth_drop AS 드롭, d.table_win AS 테이블매출, d.machine_win AS 머신매출, d.total_win AS 총매출액, round(100 * d.table_win / nullif(d.table_drop + d.booth_drop, 0), 1) AS "홀드율(%)", d.confirmed_by AS 확정자
FROM casino.casino_day d JOIN resort.property p USING (property_code) WHERE d.business_date = common.fn_business_date() - 1 ORDER BY p.sort_order;

-- [04-02] 월별 홀드율
-- 용도: 기준에서 얼마나 흔들리는지
SELECT to_char(date_trunc('month', business_date), 'YYYY-MM') AS 월, round(100 * sum(table_win) FILTER (WHERE property_code = 'ICN') / sum(table_drop + booth_drop) FILTER (WHERE property_code = 'ICN'), 1) AS 인천, round(100 * sum(table_win) FILTER (WHERE property_code = 'SEL') / sum(table_drop + booth_drop) FILTER (WHERE property_code = 'SEL'), 1) AS 서울,
       round(100 * sum(table_win) FILTER (WHERE property_code = 'PUS') / sum(table_drop + booth_drop) FILTER (WHERE property_code = 'PUS'), 1) AS 부산, round(100 * sum(table_win) FILTER (WHERE property_code = 'CJU') / sum(table_drop + booth_drop) FILTER (WHERE property_code = 'CJU'), 1) AS 제주
FROM casino.casino_day WHERE close_status = '03' GROUP BY 1 ORDER BY 1 DESC LIMIT 12;

-- [04-03] 게임별 실제 홀드율과 기준 홀드율
-- 용도: 최근 90일
SELECT g.game_name AS 게임, sum(f.drop_amount) AS 드롭, sum(f.win_amount) AS 매출, round(100 * sum(f.win_amount) / nullif(sum(f.drop_amount), 0), 1) AS "실제(%)", round(100 * g.expected_hold, 1) AS "기준(%)"
FROM dw.fact_casino_day f JOIN dw.dim_game g USING (game_code) WHERE f.date_key > common.fn_business_date() - 90 GROUP BY g.game_code, g.game_name, g.expected_hold ORDER BY 드롭 DESC;

-- [04-04] 테이블별 홀드율 순위
-- 용도: 30일 동안 홀드율이 낮은 테이블
SELECT property_name AS 사업장, table_no AS 테이블, game_name AS 게임, zone_name AS 구역, sum(drop_amount) AS 드롭, sum(win_amount) AS 매출, round(100 * sum(win_amount) / nullif(sum(drop_amount), 0), 1) AS "홀드율(%)", max(expected_hold) AS "기준(%)"
FROM casino.v_table_day WHERE business_date > common.fn_business_date() - 30 AND day_status = '04' GROUP BY 1, 2, 3, 4 ORDER BY 7 LIMIT 15;

-- [04-05] 하루 홀드율이 알림 범위를 벗어난 테이블
-- 용도: 서베일런스에 넘어간 건과 대조
SELECT business_date AS 영업일, property_name AS 사업장, table_no AS 테이블, drop_amount AS 드롭, win_amount AS 매출, hold_rate AS "홀드율(%)" FROM casino.v_table_day
WHERE business_date > common.fn_business_date() - 30 AND day_status = '04' AND drop_amount >= 10000000 AND hold_rate NOT BETWEEN common.fn_param('HOLD_ALERT_LOW') AND common.fn_param('HOLD_ALERT_HIGH') ORDER BY business_date DESC, hold_rate;

-- [04-06] 칩스 총량 대사
-- 용도: 케이지 + 테이블 + 고객 보유 = 회사가 만든 칩스 전부
SELECT property_code AS 사업장, chip_stock AS 보유총액, cage_chip AS 케이지, table_chip AS 테이블, outstanding_chip AS 고객보유, round(100 * outstanding_chip / chip_stock, 2) AS "고객보유율(%)" FROM casino.v_chip_position WHERE business_date = common.fn_business_date() - 1 ORDER BY 1;

-- [04-07] 테이블 하나의 하루
-- 용도: 매출 계산 과정 확인. 드롭 + 마감 + 회수 - 개시 - 필
WITH input AS (SELECT table_id, business_date FROM casino.table_day WHERE business_date = common.fn_business_date() - 1 ORDER BY drop_amount DESC NULLS LAST LIMIT 1)
SELECT v.table_no AS 테이블, v.opening_amount AS 개시, v.fill_amount AS 필, v.credit_amount AS 회수, v.closing_amount AS 마감, v.drop_amount AS 드롭, v.win_amount AS 매출, v.hold_rate AS "홀드율(%)" FROM input JOIN casino.v_table_day v USING (table_id, business_date);

-- [04-08] 칩스전표 목록
-- 용도: 서명한 세 사람 확인
SELECT s.slip_no AS 전표, t.table_no AS 테이블, common.fn_code_name('SLIP_TYPE', s.slip_type) AS 구분, s.amount AS 금액, s.issued_at::time(0) AS 시각, s.dealer_name AS 딜러, s.supervisor_user_id AS 감독자, s.cage_user_id AS 칩스관리자, common.fn_code_name('SLIP_STATUS', s.slip_status) AS 상태
FROM casino.chip_slip s JOIN casino.gaming_table t USING (table_id) WHERE s.business_date = common.fn_business_date() - 1 AND s.property_code = 'ICN' ORDER BY s.slip_no;

-- [04-09] 배당률이 이론값과 5%p 넘게 다른 머신
-- 용도: 검사기관에 알릴 대상(시행규칙 별표 9)
SELECT property_code AS 사업장, machine_no AS 머신, game_name AS 게임, model_name AS 모델, theo_payout_rate AS "이론(%)", actual_payout_rate AS "실제(%)", deviation AS "차이(%p)", coin_in AS 총베팅액 FROM casino.v_machine_payout WHERE must_report ORDER BY abs(deviation) DESC;

-- [04-10] 머신별 하루 평균 매출
-- 용도: 자리를 옮기거나 바꿀 머신 찾기
SELECT m.property_code AS 사업장, m.machine_no AS 머신, m.model_name AS 모델, round(avg(d.coin_in)) AS 평균베팅액, round(avg(d.win_amount)) AS 평균매출, count(*) FILTER (WHERE d.coin_in = 0) AS 안쓴날
FROM casino.machine_day d JOIN casino.gaming_machine m USING (machine_id) WHERE d.business_date > common.fn_business_date() - 30 GROUP BY 1, 2, 3 ORDER BY 5 LIMIT 15;

-- [04-11] 국적별 입장과 매출
-- 용도: 지난 3개월
SELECT c.country_name AS 국적, sum(f.visit_count) AS 입장, sum(f.drop_amount) AS 드롭, sum(f.win_amount) AS 매출, round(sum(f.win_amount) / sum(f.visit_count)) AS 입장당매출
FROM dw.fact_visit_day f JOIN common.country c ON c.country_code = f.nationality_code WHERE f.date_key > common.fn_business_date() - 90 GROUP BY 1 ORDER BY 2 DESC;

-- [04-12] 시간대별 입장
-- 용도: 테이블을 여는 시간과 근무조 편성
SELECT extract(hour FROM admitted_at)::int AS 시, count(*) AS 입장, repeat('█', (40.0 * count(*) / max(count(*)) OVER ())::int) AS 그래프 FROM casino.admission
WHERE business_date > common.fn_business_date() - 30 AND decision = '01' GROUP BY 1 ORDER BY (extract(hour FROM min(admitted_at))::int + 18) % 24;

-- [04-13] 입장 거절 사유
-- 용도: 법에서 막은 입장이 제대로 걸리는지
SELECT p.short_name AS 사업장, count(*) FILTER (WHERE deny_reason = '01') AS "신분 미확인", count(*) FILTER (WHERE deny_reason = '02') AS 내국인, count(*) FILTER (WHERE deny_reason = '03') AS "19세 미만", count(*) FILTER (WHERE deny_reason = '04') AS 출입제한자, count(*) FILTER (WHERE deny_reason = '05') AS 종사원
FROM casino.admission a JOIN resort.property p USING (property_code) WHERE a.business_date > common.fn_business_date() - 90 AND a.decision = '02' GROUP BY p.sort_order, 1 ORDER BY p.sort_order;

-- [04-14] 마감 차이와 처리 상태
-- 용도: 사유가 비어 있거나 조사중인 건
SELECT v.business_date AS 영업일, v.property_code AS 사업장, common.fn_code_name('VARIANCE_TYPE', v.variance_type) AS 구분, COALESCE(t.table_no, m.machine_no) AS 기구, v.expected_amount AS 예상, v.actual_amount AS 실제, v.diff_amount AS 차이, common.fn_code_name('VARIANCE_REASON', v.reason_code) AS 사유, common.fn_code_name('VARIANCE_STATUS', v.variance_status) AS 상태
FROM casino.variance v LEFT JOIN casino.gaming_table t USING (table_id) LEFT JOIN casino.gaming_machine m USING (machine_id) WHERE v.business_date > common.fn_business_date() - 180 ORDER BY v.business_date DESC;

-- [04-15] 계산 담당자별 계수 차이
-- 용도: 특정 직원에게 차이가 몰리는지
SELECT u.user_name AS 담당자, u.property_code AS 사업장, count(DISTINCT c.count_id) AS 계수, count(l.line_no) FILTER (WHERE l.diff_amount <> 0) AS 차이건수, COALESCE(sum(l.diff_amount), 0) AS 차이합계
FROM casino.count_session c JOIN casino.count_line l USING (count_id) JOIN common.app_user u ON u.user_id = c.counter_user_id WHERE c.business_date > common.fn_business_date() - 365 GROUP BY 1, 2 ORDER BY 4 DESC, 1 LIMIT 15;

-- ============================================================================
--  casino 업무 샘플 쿼리 : 09. 인사
-- ============================================================================

-- [09-01] 사업장·부서별 인원
-- 용도: 조직 현황
SELECT p.short_name AS 사업장, d.department_name AS 부서, common.fn_code_name('SEGMENT', d.segment_code) AS 부문, count(*) AS 인원, count(*) FILTER (WHERE e.employment_type = '02') AS 계약직 FROM hr.employee e JOIN hr.department d USING (department_id) JOIN resort.property p ON p.property_code = e.property_code WHERE e.employee_status = '01' GROUP BY p.sort_order, 1, d.department_id ORDER BY p.sort_order, d.department_id;

-- [09-02] 주 52시간을 넘긴 직원
-- 용도: 최근 12주. 결과가 있으면 근무표를 다시 짜야 한다
SELECT w.week_start AS 주, e.employee_no AS 사번, e.employee_name AS 이름, e.job_title AS 직무, e.property_code AS 사업장, w.worked_hours AS 근로시간, w.overtime_hours AS 연장 FROM hr.fn_weekly_hours(common.fn_business_date() - 77) w JOIN hr.employee e USING (employee_id) WHERE w.worked_hours > common.fn_param('WEEKLY_HOURS') ORDER BY 1 DESC, 6 DESC;

-- [09-03] 내년 최저임금에 못 미치는 직원
-- 용도: 통상시급 = 기본급 / 209시간
SELECT e.property_code AS 사업장, e.job_title AS 직무, count(*) AS 인원, min(round(e.base_salary / common.fn_param('MONTHLY_HOURS'))) AS 최저시급, common.fn_param('MIN_WAGE', DATE '2027-01-01') AS "2027년기준" FROM hr.employee e WHERE e.employee_status = '01' AND e.base_salary / common.fn_param('MONTHLY_HOURS') < common.fn_param('MIN_WAGE', DATE '2027-01-01') GROUP BY 1, 2 ORDER BY 3 DESC;

-- [09-04] 기한이 지난 법정교육
-- 용도: 과정별 미이수자
SELECT common.fn_code_name('COURSE', course_code) AS 과정, count(*) AS 대상, count(*) FILTER (WHERE last_valid < common.fn_business_date()) AS 기한지남, round(100.0 * count(*) FILTER (WHERE last_valid >= common.fn_business_date()) / count(*), 1) AS "이수율(%)" FROM (SELECT t.employee_id, t.course_code, max(t.valid_until) AS last_valid FROM hr.training t JOIN hr.employee e USING (employee_id) WHERE e.employee_status = '01' GROUP BY 1, 2) x GROUP BY course_code ORDER BY 1;

-- [09-05] 근무조별 출근 인원
-- 용도: 어제 카지노
SELECT w.property_code AS 사업장, common.fn_code_name('SHIFT', w.shift_code) AS 근무조, count(*) FILTER (WHERE w.attendance_status IN ('01','02')) AS 출근, count(*) FILTER (WHERE w.attendance_status = '02') AS 지각, count(*) FILTER (WHERE w.attendance_status = '03') AS 결근, count(*) FILTER (WHERE w.attendance_status = '04') AS 휴가 FROM hr.work_schedule w JOIN hr.employee e USING (employee_id) WHERE w.work_date = common.fn_business_date() - 1 AND e.casino_staff_yn = 'Y' GROUP BY 1, w.shift_code ORDER BY 1, w.shift_code;

-- [09-06] 지난달 급여 명세
-- 용도: 수당이 많은 직원
SELECT e.employee_no AS 사번, e.job_title AS 직무, p.base_pay AS 기본급, p.overtime_pay AS 연장, p.night_pay AS 야간, p.deduction_amount AS 공제, p.net_pay AS 실지급 FROM hr.payroll p JOIN hr.employee e USING (employee_id) WHERE p.pay_month = (SELECT max(pay_month) FROM hr.payroll) ORDER BY p.overtime_pay + p.night_pay DESC LIMIT 15;

-- [09-07] 부문별 인건비율
-- 용도: 매출 대비 인건비
SELECT to_char(l.month_key, 'YYYY-MM') AS 월, round(sum(l.labor_cost) / 1e6) AS "인건비(백만)", round(r.amt / 1e6) AS "매출(백만)", round(100 * sum(l.labor_cost) / r.amt, 1) AS "인건비율(%)" FROM dw.fact_labor_month l JOIN (SELECT month_start, sum(gross_amount) AS amt FROM dw.mv_revenue_month GROUP BY 1) r ON r.month_start = l.month_key GROUP BY 1, r.amt ORDER BY 1 DESC LIMIT 12;

-- [09-08] 딜러 한 명이 맡는 테이블
-- 용도: 근무조별 딜러와 가동 테이블
SELECT w.property_code AS 사업장, common.fn_code_name('SHIFT', w.shift_code) AS 근무조, count(*) AS 딜러, d.table_count AS 가동테이블, round(count(*)::numeric / nullif(d.table_count, 0), 1) AS 테이블당딜러 FROM hr.work_schedule w JOIN hr.employee e USING (employee_id) JOIN casino.casino_day d ON d.property_code = w.property_code AND d.business_date = w.work_date WHERE w.work_date = common.fn_business_date() - 1 AND e.job_title = '딜러' AND w.attendance_status IN ('01','02') GROUP BY 1, w.shift_code, d.table_count ORDER BY 1, w.shift_code;

-- [09-09] 결재를 기다리는 휴가
-- 용도: 신청일 순서
SELECT l.leave_id AS 번호, e.employee_name AS 이름, d.department_name AS 부서, common.fn_code_name('LEAVE_TYPE', l.leave_type) AS 구분, l.start_date AS 시작, l.end_date AS 종료 FROM hr.leave_request l JOIN hr.employee e USING (employee_id) JOIN hr.department d USING (department_id) WHERE l.leave_status = '01' ORDER BY l.requested_at;

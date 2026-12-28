-- ============================================================================
--  casino 업무 샘플 쿼리 : 01. 공통
-- ============================================================================

-- [01-01] 코드그룹의 코드 목록
-- 용도: 화면의 선택 목록, 코드값 확인
SELECT code AS 코드, code_name AS 코드명, sort_order AS 순서 FROM common.code WHERE code_group_id = 'CAGE_TXN_TYPE' ORDER BY sort_order;

-- [01-02] 키워드로 코드 찾기
-- 용도: 어느 그룹의 코드인지 모를 때
SELECT g.code_group_id AS 그룹, g.code_group_name AS 그룹명, c.code AS 코드, c.code_name AS 코드명 FROM common.code c JOIN common.code_group g USING (code_group_id)
WHERE c.code_name LIKE '%마감%' OR g.code_group_name LIKE '%마감%' ORDER BY 1, c.sort_order;

-- [01-03] 지금 적용되는 업무 기준값과 근거
-- 용도: 법령에서 온 값과 회사가 정한 값을 나눠 확인
SELECT common.fn_code_name('PARAM_SOURCE', source_type) AS 근거, param_code AS 코드, param_name AS 이름, trim_scale(param_value) AS 값, unit AS 단위, description AS 설명
FROM common.business_parameter WHERE effective_from <= common.fn_business_date() AND (effective_to IS NULL OR effective_to >= common.fn_business_date()) ORDER BY source_type, param_code;

-- [01-04] 앞으로 2주의 수요
-- 용도: 근무 편성과 객실 요금을 정할 때
SELECT calendar_date AS 날짜, (ARRAY['월','화','수','목','금','토','일'])[weekday_no] AS 요일, holiday_name AS 공휴일, common.fn_code_name('SEASON', season_code) AS 시즌, demand_index AS 수요지수
FROM common.calendar WHERE calendar_date BETWEEN common.fn_business_date() AND common.fn_business_date() + 13 ORDER BY 1;

-- [01-05] 역할·사업장별 사용자 수와 첫 사번
-- 용도: 권한 점검, 비밀번호를 정할 사번 찾기. 범위가 전사이면 모든 사업장을 볼 수 있다
SELECT common.fn_code_name('USER_ROLE', role_code) AS 역할, COALESCE(property_code, '전사') AS 범위, count(*) AS 사용자, min(user_id) AS 첫사번, max(last_login_at)::date AS 최근로그인
FROM common.app_user WHERE user_status = '01' AND role_code <> 'SYSTEM' GROUP BY role_code, property_code ORDER BY 1, 2;

-- [01-06] 두 달 넘게 로그인하지 않은 사용자
-- 용도: 쓰지 않는 계정 정리
SELECT user_id AS 사용자, user_name AS 이름, dept_name AS 부서, last_login_at::date AS 최근로그인 FROM common.app_user
WHERE user_status = '01' AND role_code <> 'SYSTEM' AND (last_login_at IS NULL OR last_login_at < common.fn_business_date() - 60) ORDER BY last_login_at NULLS FIRST;

-- [01-07] 가장 최근 영업일 마감의 단계별 결과
-- 용도: 마감이 어디까지 됐는지, 오래 걸린 단계가 무엇인지
SELECT job_name AS 배치, common.fn_code_name('JOB_STATUS', job_status) AS 결과, processed_count AS 처리건수, round(extract(epoch FROM ended_at - started_at)::numeric, 1) AS 초
FROM common.batch_job_log WHERE business_date = (SELECT max(business_date) FROM common.batch_job_log) ORDER BY started_at, job_log_id;

-- [01-08] 배치별 최근 90일 실행 시간
-- 용도: 점점 느려지는 배치 찾기
SELECT job_name AS 배치, count(*) AS 횟수, count(*) FILTER (WHERE job_status = '02') AS 실패, round(avg(extract(epoch FROM ended_at - started_at))::numeric, 1) AS 평균초, round(max(extract(epoch FROM ended_at - started_at))::numeric, 1) AS 최대초
FROM common.batch_job_log WHERE business_date > common.fn_business_date() - 90 GROUP BY 1 ORDER BY 4 DESC;

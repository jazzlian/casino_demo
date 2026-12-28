-- ============================================================================
--  casino 업무 샘플 쿼리 : 15. 감사
-- ============================================================================

-- [15-01] 기준정보를 바꾼 기록
-- 용도: 누가 무엇을 바꿨는지. 바뀐 칸만 보여 준다
SELECT l.logged_at AS 일시, l.user_id AS 사용자, l.action_type AS 구분, l.target_schema || '.' || l.target_table AS 표, l.target_key AS 열쇠, k.key AS 칸, l.before_data ->> k.key AS 이전, l.after_data ->> k.key AS 이후
FROM audit.audit_log l CROSS JOIN LATERAL jsonb_object_keys(COALESCE(l.after_data, l.before_data)) k(key) WHERE l.action_type = 'UPDATE' AND l.before_data -> k.key IS DISTINCT FROM l.after_data -> k.key AND k.key NOT IN ('updated_at') ORDER BY l.logged_at DESC, k.key LIMIT 30;

-- [15-02] 고객 한 명의 정보를 본 사람
-- 용도: 고객이 열람 기록을 요구할 때
WITH input AS (SELECT customer_id FROM audit.personal_data_access_log WHERE customer_id IS NOT NULL GROUP BY 1 ORDER BY count(*) DESC, 1 LIMIT 1)
SELECT a.accessed_at AS 일시, u.user_name AS 사용자, u.dept_name AS 부서, common.fn_code_name('ACCESS_TYPE', a.access_type) AS 구분, common.fn_code_name('PURPOSE', a.purpose_code) AS 목적, a.menu_code AS 화면 FROM input JOIN audit.personal_data_access_log a USING (customer_id) LEFT JOIN common.app_user u USING (user_id) ORDER BY 1 DESC LIMIT 20;

-- [15-03] 하루에 고객정보를 많이 본 사용자
-- 용도: 평소보다 많이 열람한 날
WITH d AS (SELECT user_id, accessed_at::date AS day, count(DISTINCT customer_id) AS customers FROM audit.personal_data_access_log WHERE accessed_at > common.fn_business_date() - 30 GROUP BY 1, 2)
SELECT u.user_name AS 사용자, u.dept_name AS 부서, d.day AS 날짜, d.customers AS 고객수, round(avg(d.customers) OVER (PARTITION BY d.user_id), 1) AS 평소 FROM d JOIN common.app_user u USING (user_id) ORDER BY d.customers DESC LIMIT 15;

-- [15-04] 신분증 번호와 영상 열람
-- 용도: 더 민감한 접근만
SELECT a.accessed_at AS 일시, u.user_name AS 사용자, common.fn_code_name('ACCESS_TYPE', a.access_type) AS 구분, common.fn_code_name('PURPOSE', a.purpose_code) AS 목적, a.customer_id AS 고객, a.client_ip AS 주소 FROM audit.personal_data_access_log a LEFT JOIN common.app_user u USING (user_id) WHERE a.access_type IN ('02','04') ORDER BY 1 DESC LIMIT 20;

-- [15-05] 근무시간 밖의 열람
-- 용도: 24시간 근무 부서(카지노, 프런트, 관제)를 뺀 밤 10시 ~ 아침 6시 접근
SELECT a.accessed_at AS 일시, u.user_name AS 사용자, u.dept_name AS 부서, a.menu_code AS 화면 FROM audit.personal_data_access_log a JOIN common.app_user u USING (user_id) WHERE u.role_code IN ('EXECUTIVE','HR','PURCHASE','COMPLIANCE','IT_OPS') AND (extract(hour FROM a.accessed_at) >= 22 OR extract(hour FROM a.accessed_at) < 6) ORDER BY 1 DESC LIMIT 20;

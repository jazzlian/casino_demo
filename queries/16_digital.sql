-- ============================================================================
--  casino 업무 샘플 쿼리 : 16. 온라인
-- ============================================================================

-- [16-01] 온라인 계정 현황
-- 용도: 가입과 최근 로그인
SELECT count(*) AS 계정, count(*) FILTER (WHERE last_login_at > common.fn_business_date() - 30) AS "30일로그인", count(*) FILTER (WHERE locked_until > now()) AS 잠김, max(joined_at)::date AS 최근가입 FROM digital.online_account WHERE account_status = '01';

-- [16-02] 답변을 기다리는 문의
-- 용도: 오래된 것부터
SELECT q.inquiry_id AS 번호, common.fn_code_name('FAQ_CATEGORY', q.inquiry_category) AS 분류, q.title AS 제목, c.customer_no AS 고객번호, q.asked_at AS 접수, common.fn_business_date() - q.asked_at::date AS 지난일수 FROM digital.inquiry q JOIN customer.customer c USING (customer_id) WHERE q.inquiry_status = '01' ORDER BY q.asked_at;

-- [16-03] 로그인 실패가 몰린 주소
-- 용도: 비밀번호를 마구 넣어 보는 시도
SELECT client_ip AS 주소, count(*) AS 시도, count(*) FILTER (WHERE success_yn = 'N') AS 실패, count(DISTINCT account_id) AS 계정수, max(attempted_at) AS 마지막 FROM digital.login_history WHERE attempted_at > common.fn_business_date() - 30 GROUP BY 1 HAVING count(*) FILTER (WHERE success_yn = 'N') > 0 ORDER BY 3 DESC LIMIT 15;

-- [16-04] 월별 홈페이지 예약
-- 용도: 직접 예약 비중
SELECT to_char(date_trunc('month', booked_at), 'YYYY-MM') AS 월, count(*) FILTER (WHERE channel_code = '01') AS 홈페이지, count(*) AS 전체, round(100.0 * count(*) FILTER (WHERE channel_code = '01') / count(*), 1) AS "비중(%)" FROM hotel.reservation WHERE booked_at < date_trunc('month', common.fn_business_date()) GROUP BY 1 ORDER BY 1 DESC LIMIT 12;

-- [16-05] 문의 분류별 답변 시간
-- 용도: 최근 90일
SELECT common.fn_code_name('FAQ_CATEGORY', inquiry_category) AS 분류, count(*) AS 문의, round((avg(extract(epoch FROM answered_at - asked_at)) / 3600)::numeric, 1) AS 평균답변시간 FROM digital.inquiry WHERE asked_at > common.fn_business_date() - 90 GROUP BY inquiry_category ORDER BY inquiry_category;

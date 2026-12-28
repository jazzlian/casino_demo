-- ============================================================================
--  casino 업무 샘플 쿼리 : 11. 서베일런스
-- ============================================================================

-- [11-01] 확인을 기다리는 알림
-- 용도: 관제실 첫 화면. 중요한 것부터
SELECT a.alert_id AS 번호, a.alert_at AS 일시, a.property_code AS 사업장, common.fn_code_name('ALERT_TYPE', a.alert_type) AS 구분, common.fn_code_name('SEVERITY', a.severity) AS 중요도, a.title AS 내용, c.camera_no AS 카메라
FROM surveillance.alert a LEFT JOIN surveillance.camera c USING (camera_id) WHERE a.alert_status IN ('01','02') ORDER BY a.severity DESC, a.alert_at;

-- [11-02] 알림별 처리 시간
-- 용도: 최근 30일, 알림이 뜬 뒤 처리까지 걸린 시간
SELECT common.fn_code_name('ALERT_TYPE', alert_type) AS 구분, count(*) AS 알림, count(*) FILTER (WHERE alert_status = '03') AS 사건전환, round((avg(extract(epoch FROM handled_at - alert_at)) / 60)::numeric, 1) AS 평균분, round((max(extract(epoch FROM handled_at - alert_at)) / 60)::numeric) AS 최대분
FROM surveillance.alert WHERE business_date > common.fn_business_date() - 30 GROUP BY alert_type ORDER BY 2 DESC;

-- [11-03] 종결하지 않은 사건
-- 용도: 담당자별 진행 상황과 마지막 조치
SELECT i.incident_no AS 사건번호, i.property_code AS 사업장, common.fn_code_name('INCIDENT_TYPE', i.incident_type) AS 구분, common.fn_code_name('SEVERITY', i.severity) AS 중요도, i.occurred_at::date AS 발생일, u.user_name AS 담당, a.action_at AS 마지막조치, common.fn_code_name('INCIDENT_ACTION', a.action_type) AS 조치
FROM surveillance.incident i LEFT JOIN common.app_user u ON u.user_id = i.assigned_to LEFT JOIN LATERAL (SELECT * FROM surveillance.incident_action x WHERE x.incident_id = i.incident_id ORDER BY action_at DESC, action_id DESC LIMIT 1) a ON true WHERE i.incident_status <> '03' ORDER BY i.severity DESC, i.occurred_at;

-- [11-04] 사건 한 건의 조치 이력
-- 용도: 접수부터 종결까지
WITH input AS (SELECT incident_id FROM surveillance.incident WHERE incident_status = '03' AND incident_type = '01' ORDER BY incident_id DESC LIMIT 1)
SELECT i.incident_no AS 사건번호, a.action_at AS 일시, common.fn_code_name('INCIDENT_ACTION', a.action_type) AS 조치, a.note AS 내용, u.user_name AS 처리자 FROM input JOIN surveillance.incident i USING (incident_id) JOIN surveillance.incident_action a USING (incident_id) LEFT JOIN common.app_user u ON u.user_id = a.acted_by ORDER BY a.action_at, a.action_id;

-- [11-05] 사건 구분별 손실과 회수
-- 용도: 최근 1년
SELECT common.fn_code_name('INCIDENT_TYPE', incident_type) AS 구분, count(*) AS 사건, sum(loss_amount) AS 손실, sum(recovered_amount) AS 회수, round(100 * sum(recovered_amount) / nullif(sum(loss_amount), 0), 1) AS "회수율(%)", count(*) FILTER (WHERE police_reported_yn = 'Y') AS 신고
FROM surveillance.incident WHERE business_date > common.fn_business_date() - 365 GROUP BY incident_type ORDER BY 3 DESC;

-- [11-06] 사각지대
-- 용도: 비추는 카메라가 없거나 모두 고장 난 테이블과 머신
SELECT property_code AS 사업장, kind AS 구분, unit_no AS 번호, problem AS 문제 FROM surveillance.v_blind_spot ORDER BY 1, 2, 3;

-- [11-07] 카메라 가동률
-- 용도: 최근 30일에 오래 꺼진 카메라
SELECT c.property_code AS 사업장, c.camera_no AS 카메라, common.fn_code_name('CAMERA_SCENE', c.scene_code) AS 장면, count(*) AS 장애횟수, round(sum(extract(epoch FROM COALESCE(o.ended_at, common.fn_business_now()) - o.started_at) / 3600)::numeric, 1) AS 꺼진시간
FROM surveillance.camera_outage o JOIN surveillance.camera c USING (camera_id) WHERE o.business_date > common.fn_business_date() - 30 GROUP BY 1, 2, 3 ORDER BY 5 DESC LIMIT 15;

-- [11-08] 녹화물 보관 현황
-- 용도: 법정 최소 기간(카운트룸 20일, 그 밖 6일)보다 짧게 남은 장면이 있는지
SELECT c.property_code AS 사업장, common.fn_code_name('CAMERA_SCENE', c.scene_code) AS 장면, count(DISTINCT c.camera_id) AS 카메라, min(r.business_date) AS 가장오래된영상, common.fn_business_date() - min(r.business_date) AS 보관일수, round(sum(r.size_gb) / 1024, 1) AS "용량(TB)", count(*) FILTER (WHERE r.recording_status = '02') AS 사건보존
FROM surveillance.recording r JOIN surveillance.camera c USING (camera_id) GROUP BY 1, c.scene_code ORDER BY 1, c.scene_code;

-- [11-09] 녹화가 30분 넘게 끊긴 날
-- 용도: 법에서 녹화하라고 한 장면(출입, 환전·출납, 게임, 계산)만
SELECT r.business_date AS 날짜, c.property_code AS 사업장, c.camera_no AS 카메라, common.fn_code_name('CAMERA_SCENE', c.scene_code) AS 장면, r.gap_minutes AS 끊긴분 FROM surveillance.recording r JOIN surveillance.camera c USING (camera_id) WHERE r.gap_minutes >= 30 AND c.scene_code IN ('01','02','03','04') ORDER BY 1 DESC, 5 DESC LIMIT 20;

-- [11-10] 영상 열람·반출 신청
-- 용도: 처리 기한(10일)을 넘긴 신청
SELECT request_no AS 신청번호, property_code AS 사업장, common.fn_code_name('REQUESTER_TYPE', requester_type) AS 신청자, purpose AS 목적, received_date AS 접수일, due_date AS 기한, common.fn_code_name('FOOTAGE_STATUS', request_status) AS 상태, CASE WHEN request_status = '01' AND due_date < common.fn_business_date() THEN '기한 지남' END AS 확인
FROM surveillance.footage_request ORDER BY (request_status = '01') DESC, received_date DESC LIMIT 20;

-- [11-11] 녹화물 파기대장
-- 용도: 언제 찍은 영상을 언제 지웠는지
SELECT disposed_date AS 파기일, property_code AS 사업장, recorded_date AS 촬영일, recording_count AS 건수, size_gb AS "용량(GB)", disposed_by AS 처리 FROM surveillance.recording_disposal WHERE disposed_date > common.fn_business_date() - 7 ORDER BY 1 DESC, 2;

-- [11-12] 보존기간이 끝나 가는 사건 영상
-- 용도: 조사가 끝나지 않았다면 기한을 늘린다
SELECT i.incident_no AS 사건번호, common.fn_code_name('INCIDENT_STATUS', i.incident_status) AS 사건상태, c.camera_no AS 카메라, e.clip_from AS 시작, e.clip_to AS 끝, e.hold_until AS 보존기한 FROM surveillance.evidence e JOIN surveillance.incident i USING (incident_id) JOIN surveillance.camera c USING (camera_id) WHERE e.evidence_status = '01' ORDER BY e.hold_until LIMIT 15;

-- [11-13] 근무조별 모니터링 일지
-- 용도: 순찰 횟수에 견준 발견 건수
SELECT property_code AS 사업장, common.fn_code_name('SHIFT', shift_code) AS 근무조, count(*) AS 근무, sum(patrol_count) AS 순찰, sum(finding_count) AS 발견, round(100.0 * sum(finding_count) / nullif(sum(patrol_count), 0), 2) AS "발견율(%)" FROM surveillance.watch_log WHERE business_date > common.fn_business_date() - 90 GROUP BY 1, shift_code ORDER BY 1, shift_code;

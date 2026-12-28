-- ============================================================================
--  casino 업무 샘플 트랜잭션 : 23. 서베일런스 (알림 → 사건 → 영상 보존 → 신고 → 종결, 영상 열람 신청)
--
--  * 파일 전체를 한 번에 실행한다(psql -f, DBeaver "스크립트 실행", pgAdmin 실행 버튼).
--  * 마지막이 ROLLBACK 이라 데이터는 바뀌지 않는다. 실제로 저장하려면 COMMIT 으로 바꾼다.
--  * 처리 중인 키는 임시 테이블 tx 한 행에 모아 두고 다음 단계에서 이어 쓴다(트랜잭션이 끝나면 사라진다).
-- ============================================================================
BEGIN;
SET LOCAL casino.user_id = 'DEMO';

-- 0) 입력값: 아직 확인하지 않은 알림 가운데 가장 중요한 것
CREATE TEMP TABLE tx ON COMMIT DROP AS
SELECT common.fn_business_date() AS biz_date, a.alert_id, a.property_code, a.business_date, a.alert_at, a.title, a.severity, a.table_id, COALESCE(a.camera_id, (SELECT min(camera_id) FROM surveillance.camera c WHERE c.property_code = a.property_code)) AS camera_id,
       nextval(pg_get_serial_sequence('surveillance.incident', 'incident_id')) AS incident_id, (SELECT user_id FROM common.app_user u WHERE u.role_code = 'SURVEILLANCE' AND u.property_code = a.property_code ORDER BY user_id LIMIT 1) AS officer
FROM surveillance.alert a WHERE a.alert_status = '01' ORDER BY a.severity DESC, a.alert_at LIMIT 1;

-- 1) 알림을 사건으로 넘긴다. 다른 사람이 먼저 처리한 알림이면 바뀌는 행이 없다
UPDATE surveillance.alert a SET alert_status = '03', handled_by = t.officer, handled_at = common.fn_business_now(), handle_note = '영상을 확인해 사건으로 넘김' FROM tx t WHERE a.alert_id = t.alert_id AND a.alert_status IN ('01','02');
INSERT INTO surveillance.incident (incident_id, incident_no, property_code, business_date, occurred_at, incident_type, severity, alert_id, table_id, loss_amount, summary, incident_status, assigned_to) OVERRIDING SYSTEM VALUE
SELECT incident_id, 'DEMO-' || incident_id, property_code, business_date, alert_at, '01', severity, alert_id, table_id, 1200000, title, '02', officer FROM tx;

-- 2) 앞뒤 30분 영상을 보존한다. 파일 해시를 남겨 나중에 바뀌지 않았음을 보인다
INSERT INTO surveillance.evidence (incident_id, camera_id, business_date, clip_from, clip_to, file_name, file_hash, hold_until, stored_by, stored_at)
SELECT t.incident_id, t.camera_id, t.business_date, t.alert_at - interval '30 minutes', t.alert_at + interval '30 minutes', 'DEMO-' || t.incident_id || '_' || c.camera_no || '.mp4', encode(sha256(('DEMO-' || t.incident_id)::bytea), 'hex'), t.biz_date + common.fn_param('EVIDENCE_HOLD_DAYS')::int, t.officer, common.fn_business_now() FROM tx t JOIN surveillance.camera c USING (camera_id);
INSERT INTO surveillance.incident_action (incident_id, action_at, action_type, note, acted_by)
SELECT t.incident_id, common.fn_business_now() + v.after, v.ty, v.note, t.officer FROM tx t CROSS JOIN (VALUES ('01', '사건을 접수함', interval '0'), ('02', '영상 앞뒤 30분 확인. 베팅이 끝난 뒤 칩스를 더함', interval '5 minutes'), ('04', '영상 구간을 보존함', interval '9 minutes'), ('05', '관할 경찰서에 신고', interval '40 minutes')) v(ty, note, after);

-- 3) 보존한 영상은 보관기간이 지나도 지우지 않는다. 40일 뒤에 파기 배치를 돌려도 남는다
UPDATE surveillance.recording r SET recording_status = '02' FROM tx t WHERE r.camera_id = t.camera_id AND r.business_date = t.business_date;
SELECT surveillance.fn_dispose_recordings(biz_date + 40, 'DEMO') AS 파기한묶음 FROM tx;
SELECT count(*) FILTER (WHERE recording_status = '01') AS 남은일반영상, count(*) FILTER (WHERE recording_status = '02') AS 남은사건영상 FROM surveillance.recording;

-- 4) 종결
UPDATE surveillance.incident i SET incident_status = '03', closed_at = common.fn_business_now() + interval '1 day', recovered_amount = 1200000, police_reported_yn = 'Y', conclusion = '부정행위를 인정하고 전액 돌려줌. 출입제한 등록' FROM tx t WHERE i.incident_id = t.incident_id;
INSERT INTO surveillance.incident_action (incident_id, action_at, action_type, note, acted_by) SELECT incident_id, common.fn_business_now() + interval '1 day', '06', '조사를 마치고 종결', officer FROM tx;
SELECT a.action_at AS 일시, common.fn_code_name('INCIDENT_ACTION', a.action_type) AS 조치, a.note AS 내용 FROM tx JOIN surveillance.incident_action a USING (incident_id) ORDER BY 1;

-- 5) 고객이 자기가 찍힌 영상을 보여 달라고 신청: 받은 날부터 10일 안에 답한다. 다른 사람은 가린다
INSERT INTO surveillance.footage_request (request_no, property_code, requester_type, requester_name, purpose, received_date, due_date, camera_id, footage_from, footage_to, masking_yn)
SELECT 'DEMO-FR-1', property_code, '01', 'WANG WEI', '잃어버린 가방이 찍힌 시각 확인', biz_date, biz_date + common.fn_param('FOOTAGE_REQUEST_DAYS')::int, camera_id, alert_at - interval '10 minutes', alert_at + interval '10 minutes', 'Y' FROM tx;
UPDATE surveillance.footage_request SET request_status = '02', provided_type = '01', decided_by = (SELECT officer FROM tx), decided_at = common.fn_business_now(), decision_reason = '본인을 확인하고 관제실에서 보여 줌' WHERE request_no = 'DEMO-FR-1' AND request_status = '01';
SELECT request_no AS 신청번호, due_date AS 기한, common.fn_code_name('FOOTAGE_STATUS', request_status) AS 상태, common.fn_code_name('PROVIDED_TYPE', provided_type) AS 방법, masking_yn AS 다른사람가림 FROM surveillance.footage_request WHERE request_no = 'DEMO-FR-1';
ROLLBACK;   -- 저장하려면 COMMIT;

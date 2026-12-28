//! surveillance — 서베일런스: 카메라, 녹화 보관, 모니터링, 감시 알림, 사건, 보존 영상, 영상 열람·반출

use crate::dsl::*;

pub fn tables() -> Vec<Table> {
    vec![
        table("surveillance", "camera", "카메라").desc("고정형 영상정보처리기기 관리대장").kind(Kind::Master).rows(660).cols([
            col("camera_id", "integer", "카메라ID").pk().identity(),
            col("property_code", "char(3)", "사업장코드").nn().fk("resort.property.property_code"),
            col("camera_no", "varchar(12)", "카메라번호").nn(),
            col("scene_code", "varchar(2)", "촬영장면")
                .nn()
                .desc("01 영업장 출입, 02 환전·출납, 03 게임 진행, 04 카운트룸 계산, 05 호텔 공용부, 06 직원 통제구역"),
            col("camera_type", "varchar(2)", "카메라종류").nn().desc("01 고정, 02 회전(PTZ), 03 전방위"),
            col("location_name", "varchar(100)", "설치장소").nn(),
            col("floor_x", "smallint", "배치X").desc("카지노 영업장 안의 카메라만"),
            col("floor_y", "smallint", "배치Y"),
            col("retention_days", "smallint", "보관일수").nn().desc("영업준칙 하한(계산 장면 20일, 그 밖 6일) 이상, 회사 방침 30일"),
            col("installed_date", "date", "설치일").nn(),
            col("camera_status", "varchar(2)", "카메라상태").nn().default("'01'").desc("01 정상, 02 장애, 03 점검중"),
        ])
        .unique(["property_code", "camera_no"])
        .check("retention_days >= CASE scene_code WHEN '04' THEN 20 ELSE 6 END"),
        table("surveillance", "camera_target", "카메라감시대상").desc("카메라가 비추는 테이블·머신. 사각지대를 찾는 데 쓴다").kind(Kind::Master).rows(890).cols([
            col("target_id", "integer", "감시대상ID").pk().identity(),
            col("camera_id", "integer", "카메라ID").nn().fk("surveillance.camera.camera_id"),
            col("table_id", "integer", "테이블ID").fk("casino.gaming_table.table_id"),
            col("machine_id", "integer", "머신ID").fk("casino.gaming_machine.machine_id"),
            col("primary_yn", "char(1)", "주카메라여부").nn().default("'Y'"),
        ])
        .check("(table_id IS NULL) <> (machine_id IS NULL)")
        .index(index(["table_id"]))
        .index(index(["machine_id"]))
        .index(index(["camera_id"])),
        table("surveillance", "camera_outage", "카메라장애").desc("녹화가 끊긴 구간").kind(Kind::History).rows(1370).cols([
            col("outage_id", "bigint", "장애ID").pk().identity(),
            col("camera_id", "integer", "카메라ID").nn().fk("surveillance.camera.camera_id"),
            col("business_date", "date", "영업일자").nn(),
            col("started_at", "timestamptz", "시작일시").nn(),
            col("ended_at", "timestamptz", "복구일시"),
            col("cause_code", "varchar(2)", "원인").nn().desc("01 통신, 02 전원, 03 저장장치, 04 정기점검"),
            col("handled_by", "varchar(30)", "처리자").fk("common.app_user.user_id"),
            col("remark", "varchar(300)", "비고"),
        ])
        .index(index(["camera_id", "started_at"]))
        .index(index(["business_date"])),
        table("surveillance", "recording", "녹화보관")
            .desc("카메라·영업일별 녹화물. 보관기간이 지나면 파기하고 사건에 묶인 영상만 남긴다")
            .kind(Kind::Transaction)
            .rows(20_400)
            .cols([
                col("camera_id", "integer", "카메라ID").pk().fk("surveillance.camera.camera_id"),
                col("business_date", "date", "영업일자").pk(),
                col("control_no", "varchar(40)", "관리번호").nn().unique().desc("촬영장소와 날짜로 만든 번호(영업준칙)"),
                col("size_gb", "numeric(8,1)", "용량").nn(),
                col("gap_minutes", "smallint", "녹화공백").nn().default("0").desc("분"),
                col("expires_on", "date", "파기예정일").nn(),
                col("recording_status", "varchar(2)", "보관상태").nn().default("'01'").desc("01 보관, 02 사건 보존"),
            ])
            .index(index(["expires_on"]).filter("recording_status = '01'")),
        table("surveillance", "recording_disposal", "녹화파기대장").desc("날마다 파기한 녹화물 건수와 용량").kind(Kind::History).rows(2780).cols([
            col("property_code", "char(3)", "사업장코드").pk().fk("resort.property.property_code"),
            col("disposed_date", "date", "파기일").pk(),
            col("recorded_date", "date", "녹화일").pk(),
            col("recording_count", "integer", "파기건수").nn(),
            col("size_gb", "numeric(12,1)", "파기용량").nn(),
            col("disposed_by", "varchar(30)", "처리자").nn().desc("자동 파기는 SYSTEM"),
        ]),
        table("surveillance", "watch_log", "모니터링일지").desc("관제실 근무조별 감시 기록").kind(Kind::Transaction).rows(8700).cols([
            col("watch_id", "bigint", "일지ID").pk().identity(),
            col("property_code", "char(3)", "사업장코드").nn().fk("resort.property.property_code"),
            col("business_date", "date", "영업일자").nn(),
            col("shift_code", "varchar(2)", "근무조").nn().desc("01 주간(06시), 02 오후(14시), 03 야간(22시)"),
            col("observer_user_id", "varchar(30)", "감시자").nn().fk("common.app_user.user_id"),
            col("patrol_count", "smallint", "순회점검횟수").nn().desc("카메라 전체를 한 바퀴 돌려 본 횟수"),
            col("finding_count", "smallint", "특이사항건수").nn(),
            col("summary", "varchar(500)", "내용").nn(),
        ])
        .unique(["property_code", "business_date", "shift_code"]),
        table("surveillance", "alert", "감시알림")
            .desc("입장, 마감, 머신, 케이지, 카메라에서 올라온 확인 요청")
            .kind(Kind::Transaction)
            .rows(14_700)
            .cols([
                col("alert_id", "bigint", "알림ID").pk().identity(),
                col("property_code", "char(3)", "사업장코드").nn().fk("resort.property.property_code"),
                col("business_date", "date", "영업일자").nn(),
                col("alert_at", "timestamptz", "발생일시").nn(),
                col("alert_type", "varchar(2)", "알림구분")
                    .nn()
                    .desc("01 출입제한자 입장 시도, 02 테이블 홀드 이상, 03 계수 차이, 04 머신 문열림, 05 고액 현금, 06 카메라 장애, 07 모니터링 발견, 08 티켓 이상"),
                col("severity", "varchar(2)", "중요도").nn().desc("01 낮음, 02 보통, 03 높음"),
                col("title", "varchar(200)", "제목").nn(),
                col("table_id", "integer", "테이블ID").fk("casino.gaming_table.table_id"),
                col("machine_id", "integer", "머신ID").fk("casino.gaming_machine.machine_id"),
                col("camera_id", "integer", "카메라ID").fk("surveillance.camera.camera_id"),
                col("customer_id", "bigint", "고객ID").fk("customer.customer.customer_id"),
                col("source_id", "bigint", "발생원천ID"),
                col("alert_status", "varchar(2)", "처리상태").nn().default("'01'").desc("01 미확인, 02 확인중, 03 사건 전환, 04 이상 없음"),
                col("handled_by", "varchar(30)", "처리자").fk("common.app_user.user_id"),
                col("handled_at", "timestamptz", "처리일시"),
                col("handle_note", "varchar(500)", "처리내용"),
            ])
            .index(index(["alert_status", "alert_at"]))
            .index(index(["property_code", "business_date"])),
        table("surveillance", "incident", "사건").desc("영업장에서 일어난 사건과 조사 결과").kind(Kind::Transaction).rows(1270).cols([
            col("incident_id", "bigint", "사건ID").pk().identity(),
            col("incident_no", "varchar(20)", "사건번호").nn().unique(),
            col("property_code", "char(3)", "사업장코드").nn().fk("resort.property.property_code"),
            col("business_date", "date", "영업일자").nn(),
            col("occurred_at", "timestamptz", "발생일시").nn(),
            col("incident_type", "varchar(2)", "사건구분")
                .nn()
                .desc("01 부정행위 의심, 02 칩스 분실·절도, 03 딜러 착오 지급, 04 고객 분쟁, 05 응급환자, 06 소란, 07 출입제한자, 08 직원 비위 의심, 09 시설·안전"),
            col("severity", "varchar(2)", "중요도").nn().desc("01 낮음, 02 보통, 03 높음"),
            col("alert_id", "bigint", "알림ID").fk("surveillance.alert.alert_id"),
            col("table_id", "integer", "테이블ID").fk("casino.gaming_table.table_id"),
            col("machine_id", "integer", "머신ID").fk("casino.gaming_machine.machine_id"),
            col("customer_id", "bigint", "고객ID").fk("customer.customer.customer_id"),
            col("employee_id", "bigint", "직원ID").fk("hr.employee.employee_id"),
            col("loss_amount", "numeric(15,0)", "손실금액").nn().default("0"),
            col("recovered_amount", "numeric(15,0)", "회수금액").nn().default("0"),
            col("summary", "varchar(1000)", "내용").nn(),
            col("incident_status", "varchar(2)", "사건상태").nn().default("'01'").desc("01 접수, 02 조사중, 03 종결"),
            col("assigned_to", "varchar(30)", "조사담당").fk("common.app_user.user_id"),
            col("police_reported_yn", "char(1)", "수사기관신고여부").nn().default("'N'"),
            col("closed_at", "timestamptz", "종결일시"),
            col("conclusion", "varchar(1000)", "조사결과"),
        ])
        .check("recovered_amount <= loss_amount")
        .check("(incident_status = '03') = (closed_at IS NOT NULL)")
        .index(index(["incident_status", "occurred_at"]))
        .index(index(["property_code", "business_date"])),
        table("surveillance", "incident_action", "사건조치").desc("사건별 조치 이력").kind(Kind::History).rows(5120).cols([
            col("action_id", "bigint", "조치ID").pk().identity(),
            col("incident_id", "bigint", "사건ID").nn().fk("surveillance.incident.incident_id"),
            col("action_at", "timestamptz", "조치일시").nn(),
            col("action_type", "varchar(2)", "조치구분").nn().desc("01 접수, 02 영상 확인, 03 현장 확인, 04 영상 보존, 05 신고, 06 종결"),
            col("note", "varchar(500)", "내용").nn(),
            col("acted_by", "varchar(30)", "조치자").nn().fk("common.app_user.user_id"),
        ])
        .index(index(["incident_id"])),
        table("surveillance", "evidence", "보존영상").desc("사건 때문에 보관기간이 지나도 남겨 두는 영상 구간").kind(Kind::Transaction).rows(1260).cols([
            col("evidence_id", "bigint", "보존영상ID").pk().identity(),
            col("incident_id", "bigint", "사건ID").nn().fk("surveillance.incident.incident_id"),
            col("camera_id", "integer", "카메라ID").nn().fk("surveillance.camera.camera_id"),
            col("business_date", "date", "녹화영업일").nn(),
            col("clip_from", "timestamptz", "구간시작").nn(),
            col("clip_to", "timestamptz", "구간종료").nn(),
            col("file_name", "varchar(200)", "파일명").nn(),
            col("file_hash", "char(64)", "파일해시").nn().desc("SHA-256. 보존한 뒤 바뀌지 않았는지 확인한다"),
            col("hold_until", "date", "보존기한").nn(),
            col("evidence_status", "varchar(2)", "보존상태").nn().default("'01'").desc("01 보존, 02 파기"),
            col("stored_by", "varchar(30)", "보존처리자").nn().fk("common.app_user.user_id"),
            col("stored_at", "timestamptz", "보존일시").nn(),
        ])
        .check("clip_to > clip_from")
        .index(index(["incident_id"]))
        .index(index(["evidence_status", "hold_until"])),
        table("surveillance", "footage_request", "영상열람신청")
            .desc("영상 열람·반출 신청과 처리. 정보주체의 열람 요구에는 10일 안에 답한다(개인정보 보호법 제35조)")
            .kind(Kind::Transaction)
            .rows(225)
            .cols([
                col("request_id", "bigint", "신청ID").pk().identity(),
                col("request_no", "varchar(20)", "신청번호").nn().unique(),
                col("property_code", "char(3)", "사업장코드").nn().fk("resort.property.property_code"),
                col("requester_type", "varchar(2)", "신청자구분").nn().desc("01 정보주체 본인, 02 수사기관, 03 감독기관, 04 내부 감사"),
                col("requester_name", "varchar(100)", "신청자").nn(),
                col("purpose", "varchar(500)", "목적").nn(),
                col("document_no", "varchar(50)", "근거문서번호").desc("수사기관과 감독기관은 공문 번호"),
                col("received_date", "date", "접수일").nn(),
                col("due_date", "date", "처리기한").nn(),
                col("camera_id", "integer", "카메라ID").nn().fk("surveillance.camera.camera_id"),
                col("footage_from", "timestamptz", "영상시작").nn(),
                col("footage_to", "timestamptz", "영상종료").nn(),
                col("masking_yn", "char(1)", "비식별처리여부").nn().default("'Y'").desc("다른 사람의 얼굴을 가렸는지"),
                col("request_status", "varchar(2)", "신청상태").nn().default("'01'").desc("01 접수, 02 제공, 03 거절"),
                col("provided_type", "varchar(2)", "제공방법").desc("01 열람, 02 사본"),
                col("decided_by", "varchar(30)", "처리자").fk("common.app_user.user_id"),
                col("decided_at", "timestamptz", "처리일시"),
                col("decision_reason", "varchar(500)", "처리사유"),
            ])
            .check("request_status <> '03' OR decision_reason IS NOT NULL")
            .index(index(["request_status", "due_date"])),
    ]
}

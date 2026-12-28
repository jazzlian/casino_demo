//! common — 공통: 공통코드, 국가·통화, 영업달력, 시스템 사용자, 영업일, 배치이력

use crate::dsl::*;

pub fn tables() -> Vec<Table> {
    vec![
        table("common", "code_group", "코드그룹").desc("공통코드의 분류 그룹(예: TICKET_STATUS)").kind(Kind::Reference).rows(103).cols([
            col("code_group_id", "varchar(30)", "코드그룹ID").pk(),
            col("code_group_name", "varchar(100)", "코드그룹명").nn(),
            col("description", "varchar(500)", "설명"),
            col("use_yn", "char(1)", "사용여부").nn().default("'Y'"),
            col("created_at", "timestamptz", "생성일시").nn().default("now()"),
        ]),
        table("common", "code", "공통코드").desc("코드그룹별 코드값과 코드명").kind(Kind::Reference).rows(391).cols([
            col("code_group_id", "varchar(30)", "코드그룹ID").pk().fk("common.code_group.code_group_id"),
            col("code", "varchar(20)", "코드").pk(),
            col("code_name", "varchar(100)", "코드명").nn(),
            col("sort_order", "integer", "정렬순서").nn().default("0"),
            col("attr1", "varchar(100)", "추가속성1"),
            col("use_yn", "char(1)", "사용여부").nn().default("'Y'"),
        ]),
        table("common", "country", "국가").desc("국적과 통화. 고객 국적과 환전 통화에 쓴다").kind(Kind::Reference).rows(16).cols([
            col("country_code", "char(3)", "국가코드").pk().desc("ISO 3166-1 alpha-3"),
            col("country_name", "varchar(50)", "국가명").nn(),
            col("currency_code", "char(3)", "통화코드").nn().desc("ISO 4217"),
            col("exchange_yn", "char(1)", "환전취급여부").nn().default("'N'").desc("케이지에서 사고파는 통화인지. 같은 통화를 쓰는 나라 가운데 하나만 Y"),
            col("sort_order", "integer", "정렬순서").nn().default("0"),
        ]),
        table("common", "calendar", "영업달력")
            .desc("날짜별 요일, 공휴일, 수요지수. 객실 요금과 체험용 영업 시뮬레이터가 쓴다")
            .kind(Kind::Reference)
            .rows(1100)
            .cols([
                col("calendar_date", "date", "날짜").pk(),
                col("weekday_no", "smallint", "요일번호").nn().desc("1 월요일 … 7 일요일"),
                col("holiday_name", "varchar(50)", "공휴일명"),
                col("season_code", "varchar(2)", "시즌구분").nn().desc("01 비수기, 02 평수기, 03 성수기"),
                col("demand_index", "numeric(5,3)", "수요지수").nn().desc("1.000 이 평균인 날"),
            ]),
        table("common", "app_user", "시스템사용자")
            .desc("업무시스템 사용자. 역할로 업무를, 사업장으로 데이터 범위를 제한한다")
            .kind(Kind::Master)
            .rows(1120)
            .cols([
                col("user_id", "varchar(30)", "사용자ID").pk(),
                col("employee_id", "bigint", "직원ID").fk("hr.employee.employee_id"),
                col("user_name", "varchar(50)", "사용자명").nn(),
                col("dept_name", "varchar(100)", "부서명"),
                col("role_code", "varchar(20)", "역할코드").nn().desc(
                    "EXECUTIVE, CASINO_MANAGER, PIT, COUNT, CAGE, ENTRY, HOST, FRONT, NIGHT_AUDIT, HR, PURCHASE, COMPLIANCE, SURVEILLANCE, IT_OPS, SYSTEM",
                ),
                col("property_code", "char(3)", "담당사업장").fk("resort.property.property_code").desc("비어 있으면 모든 사업장"),
                col("email", "varchar(100)", "이메일"),
                col("user_status", "varchar(2)", "사용자상태").nn().default("'01'").desc("01 재직, 02 휴직, 03 퇴직"),
                col("last_login_at", "timestamptz", "최종로그인일시"),
                col("created_at", "timestamptz", "생성일시").nn().default("now()"),
            ])
            .index(index(["role_code", "property_code"])),
        table("common", "user_credential", "사용자인증정보")
            .desc("업무시스템 로그인용 비밀번호(Argon2id 해시)와 잠금 상태")
            .kind(Kind::Master)
            .rows(0)
            .cols([
                col("user_id", "varchar(30)", "사용자ID").pk().fk("common.app_user.user_id"),
                col("password_hash", "varchar(200)", "비밀번호해시").nn().desc("Argon2id PHC 문자열"),
                col("login_fail_count", "smallint", "연속로그인실패횟수").nn().default("0"),
                col("locked_until", "timestamptz", "잠금해제일시"),
                col("password_changed_at", "timestamptz", "비밀번호변경일시").nn().default("now()"),
            ]),
        table("common", "business_day", "영업일")
            .desc("업무 기준일과 마감 상태. 영업중인 날은 항상 하루뿐이다. 모든 사업장의 카지노 마감과 야간감사가 끝나야 닫힌다")
            .kind(Kind::Transaction)
            .rows(726)
            .cols([
                col("business_date", "date", "영업일자").pk(),
                col("day_status", "varchar(2)", "영업상태").nn().desc("01 영업중, 02 마감"),
                col("opened_at", "timestamptz", "개시일시").nn().default("now()"),
                col("closed_at", "timestamptz", "마감일시"),
                col("closed_by", "varchar(30)", "마감처리자"),
            ])
            .index(index(["day_status"]).unique().filter("day_status = '01'")),
        table("common", "business_parameter", "업무파라미터")
            .desc("고객확인 기준금액, 배당률 하한, 영상 보관일수처럼 법령이나 정책에 따라 바뀌는 기준값")
            .kind(Kind::Reference)
            .rows(41)
            .cols([
                col("param_code", "varchar(40)", "파라미터코드").pk(),
                col("effective_from", "date", "적용시작일").pk(),
                col("effective_to", "date", "적용종료일"),
                col("param_name", "varchar(100)", "파라미터명").nn(),
                col("param_value", "numeric(18,4)", "값").nn(),
                col("unit", "varchar(10)", "단위"),
                col("source_type", "varchar(2)", "근거구분").nn().desc("01 법령, 02 회사 정책"),
                col("description", "varchar(500)", "설명"),
            ]),
        table("common", "batch_job_log", "배치작업이력")
            .desc("영업일 마감 단계(카지노 마감, 야간감사, 기금 적립, DW 적재 등) 실행 이력")
            .kind(Kind::History)
            .rows(6520)
            .cols([
                col("job_log_id", "bigint", "배치이력ID").pk().identity(),
                col("job_name", "varchar(100)", "배치작업명").nn(),
                col("business_date", "date", "기준일자").nn(),
                col("started_at", "timestamptz", "시작일시").nn(),
                col("ended_at", "timestamptz", "종료일시"),
                col("job_status", "varchar(2)", "실행상태").nn().desc("01 성공, 02 실패, 03 실행중"),
                col("processed_count", "bigint", "처리건수"),
                col("error_message", "varchar(1000)", "오류메시지"),
            ])
            .index(index(["job_name", "business_date"]))
            .index(index(["business_date"])),
    ]
}

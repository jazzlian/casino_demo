//! hr — 인사: 부서, 직원, 근무, 휴가, 급여, 법정교육

use crate::dsl::*;

pub fn tables() -> Vec<Table> {
    vec![
        table("hr", "department", "부서").desc("사업장별 부서").kind(Kind::Master).rows(41).cols([
            col("department_id", "integer", "부서ID").pk().identity(),
            col("property_code", "char(3)", "사업장코드").nn().fk("resort.property.property_code"),
            col("department_name", "varchar(100)", "부서명").nn(),
            col("segment_code", "varchar(2)", "원가부문").nn().desc("01 카지노, 02 호텔, 03 부대시설, 04 관리"),
        ]),
        table("hr", "employee", "직원")
            .desc("임직원")
            .kind(Kind::Master)
            .rows(3900)
            .cols([
                col("employee_id", "bigint", "직원ID").pk().identity(),
                col("employee_no", "varchar(10)", "사번").nn().unique(),
                col("employee_name", "varchar(50)", "성명").nn(),
                col("department_id", "integer", "부서ID").nn().fk("hr.department.department_id"),
                col("property_code", "char(3)", "사업장코드").nn().fk("resort.property.property_code"),
                col("job_title", "varchar(50)", "직무").nn(),
                col("grade_name", "varchar(20)", "직급").nn(),
                col("employment_type", "varchar(2)", "고용형태").nn().desc("01 정규직, 02 계약직"),
                col("hired_date", "date", "입사일").nn(),
                col("left_date", "date", "퇴사일"),
                col("base_salary", "numeric(15,0)", "월기본급").nn(),
                col("casino_staff_yn", "char(1)", "카지노종사원여부").nn().desc("카지노종사원은 게임에 참여할 수 없다"),
                col("employee_status", "varchar(2)", "재직상태").nn().default("'01'").desc("01 재직, 02 휴직, 03 퇴직"),
            ])
            .index(index(["property_code", "job_title"])),
        table("hr", "work_schedule", "근무기록")
            .desc("근무 편성과 실제 출퇴근")
            .kind(Kind::Transaction)
            .rows(1_970_000)
            .cols([
                col("employee_id", "bigint", "직원ID").pk().reference("hr.employee.employee_id"),
                col("work_date", "date", "근무일").pk(),
                col("property_code", "char(3)", "사업장코드").nn().reference("resort.property.property_code"),
                col("shift_code", "varchar(2)", "근무조").nn().desc("01 주간(06시), 02 오후(14시), 03 야간(22시), 04 일반(09시)"),
                col("clock_in_at", "timestamptz", "출근일시"),
                col("clock_out_at", "timestamptz", "퇴근일시"),
                col("regular_minutes", "smallint", "소정근로").nn().desc("분"),
                col("overtime_minutes", "smallint", "연장근로").nn().default("0"),
                col("night_minutes", "smallint", "야간근로").nn().default("0").desc("22시부터 06시"),
                col("attendance_status", "varchar(2)", "근태상태").nn().desc("01 정상, 02 지각, 03 결근, 04 휴가"),
            ])
            .index(index(["property_code", "work_date"]))
            .partition(monthly("work_date", WIN)),
        table("hr", "leave_request", "휴가신청")
            .desc("휴가 신청과 결재")
            .kind(Kind::Transaction)
            .rows(55_600)
            .cols([
                col("leave_id", "bigint", "휴가ID").pk().identity(),
                col("employee_id", "bigint", "직원ID").nn().fk("hr.employee.employee_id"),
                col("leave_type", "varchar(2)", "휴가구분").nn().desc("01 연차, 02 병가, 03 경조"),
                col("start_date", "date", "시작일").nn(),
                col("end_date", "date", "종료일").nn(),
                col("leave_status", "varchar(2)", "신청상태").nn().desc("01 신청, 02 승인, 03 반려"),
                col("requested_at", "timestamptz", "신청일시").nn(),
                col("decided_by", "varchar(30)", "결재자").fk("common.app_user.user_id"),
            ])
            .check("end_date >= start_date")
            .index(index(["employee_id", "start_date"]))
            .index(index(["leave_status"]).filter("leave_status = '01'")),
        table("hr", "payroll", "급여")
            .desc("월별 급여. 연장·야간 수당은 근무기록으로 계산한다")
            .kind(Kind::Transaction)
            .rows(88_200)
            .cols([
                col("employee_id", "bigint", "직원ID").pk().fk("hr.employee.employee_id"),
                col("pay_month", "date", "급여월").pk().desc("그 달의 1일"),
                col("base_pay", "numeric(15,0)", "기본급").nn(),
                col("overtime_pay", "numeric(15,0)", "연장수당").nn(),
                col("night_pay", "numeric(15,0)", "야간수당").nn(),
                col("deduction_amount", "numeric(15,0)", "공제액").nn(),
                col("net_pay", "numeric(15,0)", "실지급액").generated("base_pay + overtime_pay + night_pay - deduction_amount"),
                col("paid_date", "date", "지급일"),
            ])
            .index(index(["pay_month"])),
        table("hr", "training", "법정교육이수")
            .desc("직원별 교육 이수와 유효일")
            .kind(Kind::Transaction)
            .rows(30_700)
            .cols([
                col("training_id", "bigint", "이수ID").pk().identity(),
                col("employee_id", "bigint", "직원ID").nn().fk("hr.employee.employee_id"),
                col("course_code", "varchar(2)", "교육과정")
                    .nn()
                    .desc("01 자금세탁방지, 02 책임도박, 03 산업안전보건, 04 직장 내 성희롱 예방, 05 개인정보 보호"),
                col("completed_date", "date", "이수일").nn(),
                col("valid_until", "date", "유효일").nn(),
            ])
            .unique(["employee_id", "course_code", "completed_date"])
            .index(index(["valid_until"])),
    ]
}

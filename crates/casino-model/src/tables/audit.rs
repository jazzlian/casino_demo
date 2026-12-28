//! audit — 감사/보안: 시스템 감사로그, 개인정보 접근기록

use crate::dsl::*;

pub fn tables() -> Vec<Table> {
    vec![
        table("audit", "audit_log", "감사로그")
            .desc("누가 언제 무엇을 바꿨는지. 고치거나 지울 수 없다")
            .kind(Kind::History)
            .rows(563_000)
            .cols([
                col("audit_id", "bigint", "감사로그ID").pk().seq(),
                col("logged_at", "timestamptz", "기록일시").nn(),
                col("user_id", "varchar(30)", "사용자ID").nn().reference("common.app_user.user_id"),
                col("action_type", "varchar(10)", "행위구분").nn().desc("LOGIN, LOGOUT, INSERT, UPDATE, DELETE, APPROVE, EXPORT"),
                col("target_schema", "varchar(30)", "대상스키마"),
                col("target_table", "varchar(63)", "대상테이블"),
                col("target_key", "varchar(100)", "대상키"),
                col("customer_id", "bigint", "고객ID").reference("customer.customer.customer_id"),
                col("client_ip", "inet", "접속IP"),
                col("app_name", "varchar(50)", "프로그램명"),
                col("before_data", "jsonb", "변경전"),
                col("after_data", "jsonb", "변경후"),
                col("result_code", "varchar(2)", "결과").nn().default("'01'").desc("01 성공, 02 실패"),
            ])
            .index(index(["logged_at"]).using("brin"))
            .index(index(["user_id", "logged_at"]))
            .index(index(["target_table", "target_key"]))
            .partition(monthly("logged_at", WIN)),
        table("audit", "personal_data_access_log", "개인정보접근기록")
            .desc("직원이 고객 정보를 볼 때마다 남기는 기록")
            .kind(Kind::History)
            .rows(1_080_000)
            .cols([
                col("access_id", "bigint", "접근기록ID").pk().seq(),
                col("accessed_at", "timestamptz", "접근일시").nn(),
                col("user_id", "varchar(30)", "사용자ID").nn().reference("common.app_user.user_id"),
                col("customer_id", "bigint", "고객ID")
                    .desc("영상 열람처럼 고객을 특정할 수 없으면 비운다")
                    .reference("customer.customer.customer_id"),
                col("access_type", "varchar(2)", "접근유형").nn().desc("01 조회, 02 신분증 번호 열람, 03 다운로드, 04 영상 열람"),
                col("purpose_code", "varchar(2)", "접근목적")
                    .nn()
                    .desc("01 입장 확인, 02 거래 처리, 03 투숙 업무, 04 준법 업무, 05 감시·사건, 06 고객 응대"),
                col("menu_code", "varchar(30)", "화면"),
                col("client_ip", "inet", "접속IP"),
                col("record_count", "integer", "조회건수").nn().default("1"),
            ])
            .index(index(["customer_id", "accessed_at"]))
            .index(index(["user_id", "accessed_at"]))
            .partition(monthly("accessed_at", WIN)),
    ]
}

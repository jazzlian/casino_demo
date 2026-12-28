//! tito — 티켓(TITO): 무인 교환기, 티켓, 티켓 이력

use crate::dsl::*;

pub fn tables() -> Vec<Table> {
    vec![
        table("tito", "kiosk", "무인교환기")
            .desc("티켓을 현금으로 바꿔 주는 기기")
            .kind(Kind::Master)
            .rows(19)
            .cols([
                col("kiosk_id", "integer", "교환기ID").pk().identity(),
                col("property_code", "char(3)", "사업장코드").nn().fk("resort.property.property_code"),
                col("kiosk_no", "varchar(10)", "교환기번호").nn(),
                col("max_payout", "numeric(15,0)", "1회지급한도").nn(),
                col("floor_x", "smallint", "배치X").nn(),
                col("floor_y", "smallint", "배치Y").nn(),
                col("kiosk_status", "varchar(2)", "기기상태").nn().default("'01'").desc("01 운영, 02 점검중"),
            ])
            .unique(["property_code", "kiosk_no"]),
        table("tito", "ticket", "티켓")
            .desc("머신이 현금 대신 내주는 바코드 티켓. 한 번만 쓸 수 있다")
            .kind(Kind::Transaction)
            .rows(684_000)
            .cols([
                col("ticket_id", "bigint", "티켓ID").pk().identity(),
                col("validation_no", "char(18)", "검증번호").nn().unique().desc("사업장 2 + 연중일 3 + 난수 12 + 검사숫자 1"),
                col("property_code", "char(3)", "사업장코드").nn().fk("resort.property.property_code"),
                col("machine_id", "integer", "발권머신ID").nn().fk("casino.gaming_machine.machine_id"),
                col("business_date", "date", "발권영업일").nn(),
                col("issued_at", "timestamptz", "발권일시").nn(),
                col("session_id", "bigint", "게임기록ID").reference("casino.play_session.session_id"),
                col("customer_id", "bigint", "고객ID").reference("customer.customer.customer_id"),
                col("amount", "numeric(15,0)", "금액").nn().check("amount > 0"),
                col("valid_until", "date", "유효일").nn(),
                col("ticket_status", "varchar(2)", "티켓상태").nn().default("'01'").desc("01 미사용, 02 회수, 03 만료, 04 무효"),
                col("redeem_type", "varchar(2)", "회수구분").desc("01 케이지, 02 무인교환기, 03 머신 투입"),
                col("redeem_device_id", "bigint", "회수기기ID").desc("교환기ID 또는 머신ID"),
                col("redeemed_at", "timestamptz", "회수일시"),
                col("redeemed_date", "date", "회수영업일"),
            ])
            .check("(ticket_status = '02') = (redeemed_date IS NOT NULL)")
            .index(index(["property_code", "business_date"]))
            .index(index(["property_code", "redeemed_date"]))
            .index(index(["ticket_status", "valid_until"]).filter("ticket_status = '01'"))
            .index(index(["customer_id"])),
        table("tito", "ticket_event", "티켓이력")
            .desc("티켓의 발권·조회·지급·거절 기록. 고치거나 지울 수 없다")
            .kind(Kind::History)
            .rows(1_360_000)
            .cols([
                col("event_id", "bigint", "이력ID").pk().seq(),
                col("event_at", "timestamptz", "발생일시").nn(),
                col("ticket_id", "bigint", "티켓ID").reference("tito.ticket.ticket_id"),
                col("validation_no", "char(18)", "검증번호").nn(),
                col("event_type", "varchar(2)", "이력구분").nn().desc("01 발권, 02 지급, 03 머신 투입, 04 만료, 05 무효, 06 지급 거절"),
                col("device_type", "varchar(2)", "기기구분").nn().desc("01 머신, 02 케이지, 03 무인교환기, 04 시스템"),
                col("device_id", "bigint", "기기ID"),
                col("user_id", "varchar(30)", "처리자").reference("common.app_user.user_id"),
                col("message", "varchar(200)", "내용"),
            ])
            .index(index(["ticket_id"]))
            .partition(monthly("event_at", WIN)),
    ]
}

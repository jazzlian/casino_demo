//! hotel — 호텔(PMS): 객실, 요금, 예약, 투숙, 고객계정(folio), 객실정비, 야간감사

use crate::dsl::*;

pub fn tables() -> Vec<Table> {
    vec![
        table("hotel", "room_type", "객실유형").desc("객실 유형과 기준 요금").kind(Kind::Master).rows(8).cols([
            col("room_type_id", "integer", "객실유형ID").pk().identity(),
            col("property_code", "char(3)", "사업장코드").nn().fk("resort.property.property_code"),
            col("type_code", "varchar(4)", "유형코드").nn(),
            col("type_name", "varchar(50)", "유형명").nn(),
            col("room_area", "numeric(6,1)", "면적").nn().desc("㎡"),
            col("max_guests", "smallint", "최대인원").nn(),
            col("bed_type", "varchar(50)", "침대").nn(),
            col("view_name", "varchar(50)", "전망").nn(),
            col("base_rate", "numeric(15,0)", "기준요금").nn().desc("수요지수 1.000 인 날의 1박 요금(부가세 별도)"),
            col("description", "varchar(500)", "소개").nn(),
            col("sort_order", "smallint", "정렬순서").nn(),
        ])
        .unique(["property_code", "type_code"]),
        table("hotel", "room", "객실").desc("객실별 현재 상태").kind(Kind::Master).rows(1230).cols([
            col("room_id", "integer", "객실ID").pk().identity(),
            col("property_code", "char(3)", "사업장코드").nn().fk("resort.property.property_code"),
            col("room_type_id", "integer", "객실유형ID").nn().fk("hotel.room_type.room_type_id"),
            col("room_no", "varchar(6)", "객실번호").nn(),
            col("floor_no", "smallint", "층").nn(),
            col("room_status", "varchar(2)", "객실상태").nn().default("'01'").desc("01 공실(정비 완료), 02 공실(정비 필요), 03 투숙, 04 판매 중지"),
            col("status_changed_at", "timestamptz", "상태변경일시").nn().default("now()"),
        ])
        .unique(["property_code", "room_no"])
        .index(index(["room_type_id", "room_status"])),
        table("hotel", "rate_calendar", "일자별요금").desc("객실유형·날짜별 판매 요금").kind(Kind::Reference).rows(8760).cols([
            col("room_type_id", "integer", "객실유형ID").pk().fk("hotel.room_type.room_type_id"),
            col("stay_date", "date", "숙박일").pk(),
            col("rate_amount", "numeric(15,0)", "1박요금").nn().desc("부가세 별도"),
            col("closed_yn", "char(1)", "판매중지여부").nn().default("'N'"),
        ]),
        table("hotel", "reservation", "예약").desc("객실 예약").kind(Kind::Transaction).rows(407_000).cols([
            col("reservation_id", "bigint", "예약ID").pk().identity(),
            col("reservation_no", "varchar(16)", "예약번호").nn().unique(),
            col("property_code", "char(3)", "사업장코드").nn().fk("resort.property.property_code"),
            col("room_type_id", "integer", "객실유형ID").nn().fk("hotel.room_type.room_type_id"),
            col("customer_id", "bigint", "고객ID").nn().fk("customer.customer.customer_id"),
            col("arrival_date", "date", "도착일").nn(),
            col("departure_date", "date", "출발일").nn(),
            col("guest_count", "smallint", "인원").nn().default("2"),
            col("channel_code", "varchar(2)", "예약채널").nn().desc("01 홈페이지, 02 전화, 03 온라인여행사, 04 여행사, 05 카지노 콤프, 06 현장"),
            col("room_amount", "numeric(15,0)", "객실료합계").nn().desc("부가세 별도"),
            col("discount_rate", "numeric(5,3)", "할인율").nn().default("0"),
            col("comp_id", "bigint", "콤프ID").fk("customer.comp.comp_id"),
            col("booked_at", "timestamptz", "예약일시").nn(),
            col("reservation_status", "varchar(2)", "예약상태").nn().desc("01 예약, 02 투숙, 03 퇴실, 04 취소, 05 노쇼"),
            col("cancelled_at", "timestamptz", "취소일시"),
            col("request_note", "varchar(500)", "요청사항"),
            col("external_no", "varchar(30)", "외부예약번호").desc("온라인여행사 예약번호"),
        ])
        .check("departure_date > arrival_date")
        .index(index(["property_code", "arrival_date"]))
        .index(index(["property_code", "departure_date"]))
        .index(index(["room_type_id", "arrival_date"]).filter("reservation_status IN ('01','02')"))
        .index(index(["customer_id"])),
        table("hotel", "stay", "투숙").desc("체크인부터 체크아웃까지").kind(Kind::Transaction).rows(352_000).cols([
            col("stay_id", "bigint", "투숙ID").pk().identity(),
            col("reservation_id", "bigint", "예약ID").nn().unique().fk("hotel.reservation.reservation_id"),
            col("property_code", "char(3)", "사업장코드").nn().fk("resort.property.property_code"),
            col("room_id", "integer", "객실ID").nn().fk("hotel.room.room_id"),
            col("customer_id", "bigint", "고객ID").nn().fk("customer.customer.customer_id"),
            col("check_in_date", "date", "입실영업일").nn(),
            col("planned_departure_date", "date", "퇴실예정일").nn(),
            col("check_in_at", "timestamptz", "입실일시").nn(),
            col("check_out_date", "date", "퇴실영업일"),
            col("check_out_at", "timestamptz", "퇴실일시"),
            col("stay_status", "varchar(2)", "투숙상태").nn().desc("01 투숙중, 02 퇴실"),
            col("checked_in_by", "varchar(30)", "입실처리자").nn().fk("common.app_user.user_id"),
            col("checked_out_by", "varchar(30)", "퇴실처리자").fk("common.app_user.user_id"),
        ])
        .index(index(["property_code", "check_in_date"]))
        .index(index(["room_id", "check_in_date"]))
        .index(index(["room_id"]).unique().filter("stay_status = '01'"))
        .index(index(["customer_id"])),
        table("hotel", "folio", "고객계정").desc("투숙객 앞으로 청구할 금액을 모으는 계정").kind(Kind::Transaction).rows(358_000).cols([
            col("folio_id", "bigint", "고객계정ID").pk().identity(),
            col("folio_no", "varchar(16)", "고객계정번호").nn().unique(),
            col("reservation_id", "bigint", "예약ID").nn().fk("hotel.reservation.reservation_id"),
            col("stay_id", "bigint", "투숙ID").fk("hotel.stay.stay_id").desc("노쇼 위약금 계정은 비어 있다"),
            col("property_code", "char(3)", "사업장코드").nn().fk("resort.property.property_code"),
            col("customer_id", "bigint", "고객ID").nn().fk("customer.customer.customer_id"),
            col("opened_date", "date", "개설일").nn(),
            col("closed_date", "date", "정산일"),
            col("folio_status", "varchar(2)", "계정상태").nn().desc("01 열림, 02 정산 완료"),
        ])
        .index(index(["stay_id"]))
        .index(index(["reservation_id"]))
        .index(index(["property_code"]).filter("folio_status = '01'")),
        table("hotel", "folio_line", "고객계정내역")
            .desc("객실료·이용료(+)와 결제(-). 객실료는 야간감사가 날마다 올린다")
            .kind(Kind::Transaction)
            .rows(1_170_000)
            .cols([
                col("line_id", "bigint", "내역ID").pk().seq(),
                col("business_date", "date", "영업일자").nn(),
                col("folio_id", "bigint", "고객계정ID").nn().reference("hotel.folio.folio_id"),
                col("property_code", "char(3)", "사업장코드").nn().reference("resort.property.property_code"),
                col("line_type", "varchar(2)", "내역구분")
                    .nn()
                    .desc("01 객실료, 02 식음, 03 부대시설, 04 미니바·기타, 05 노쇼 위약금, 11 카드 결제, 12 현금 결제, 13 콤프 정산, 14 포인트 결제"),
                col("description", "varchar(200)", "내용").nn(),
                col("net_amount", "numeric(15,0)", "공급가액").nn(),
                col("vat_amount", "numeric(15,0)", "부가세").nn().default("0"),
                col("amount", "numeric(15,0)", "금액").generated("net_amount + vat_amount").desc("청구는 양수, 결제는 음수"),
                col("posted_at", "timestamptz", "기록일시").nn(),
                col("posted_by", "varchar(30)", "기록자").nn().desc("야간감사가 올린 줄은 NIGHT_AUDIT"),
                col("source_id", "bigint", "발생원천ID").desc("부대업장 전표ID"),
            ])
            .index(index(["folio_id"]))
            .index(index(["property_code", "business_date", "line_type"]))
            .partition(monthly("business_date", WIN)),
        table("hotel", "housekeeping_task", "객실정비").desc("객실 정비 배정과 완료").kind(Kind::Transaction).rows(351_000).cols([
            col("task_id", "bigint", "정비ID").pk().identity(),
            col("room_id", "integer", "객실ID").nn().fk("hotel.room.room_id"),
            col("business_date", "date", "영업일자").nn(),
            col("task_type", "varchar(2)", "정비구분").nn().desc("01 퇴실 정비, 02 점검·보수"),
            col("assignee_name", "varchar(50)", "담당자"),
            col("task_status", "varchar(2)", "정비상태").nn().desc("01 대기, 02 완료"),
            col("completed_at", "timestamptz", "완료일시"),
        ])
        .index(index(["business_date", "task_status"]))
        .index(index(["room_id"])),
        table("hotel", "night_audit", "야간감사")
            .desc("호텔 영업일 마감. 객실료를 올리고 미결 계정을 맞춘 뒤 다음 영업일로 넘긴다")
            .kind(Kind::Transaction)
            .rows(1450)
            .cols([
                col("audit_id", "bigint", "야간감사ID").pk().identity(),
                col("property_code", "char(3)", "사업장코드").nn().fk("resort.property.property_code"),
                col("business_date", "date", "영업일자").nn(),
                col("audit_status", "varchar(2)", "감사상태").nn().desc("01 대기, 02 완료"),
                col("auditor_user_id", "varchar(30)", "감사자").fk("common.app_user.user_id"),
                col("started_at", "timestamptz", "시작일시"),
                col("completed_at", "timestamptz", "완료일시"),
                col("opening_ledger", "numeric(15,0)", "전일미결잔액").nn().default("0").desc("투숙객 계정의 전날 잔액 합계"),
                col("charge_amount", "numeric(15,0)", "당일청구액").nn().default("0"),
                col("payment_amount", "numeric(15,0)", "당일결제액").nn().default("0"),
                col("closing_ledger", "numeric(15,0)", "당일미결잔액").generated("opening_ledger + charge_amount - payment_amount"),
            ])
            .unique(["property_code", "business_date"]),
        table("hotel", "night_audit_step", "야간감사단계").desc("야간감사 단계별 결과").kind(Kind::Transaction).rows(10_200).cols([
            col("audit_id", "bigint", "야간감사ID").pk().fk("hotel.night_audit.audit_id"),
            col("step_no", "smallint", "단계번호").pk(),
            col("step_name", "varchar(50)", "단계명").nn(),
            col("step_result", "varchar(2)", "결과").nn().desc("01 정상, 02 확인 필요"),
            col("item_count", "integer", "건수").nn(),
            col("amount", "numeric(15,0)", "금액"),
            col("message", "varchar(300)", "내용").nn(),
        ]),
        table("hotel", "hotel_day", "호텔일일실적").desc("야간감사가 만드는 일일 영업보고").kind(Kind::Transaction).rows(1450).cols([
            col("property_code", "char(3)", "사업장코드").pk().fk("resort.property.property_code"),
            col("business_date", "date", "영업일자").pk(),
            col("rooms_total", "integer", "전체객실").nn(),
            col("rooms_out", "integer", "판매중지객실").nn().default("0"),
            col("rooms_sold", "integer", "판매객실").nn().desc("콤프 객실 포함"),
            col("rooms_comp", "integer", "콤프객실").nn(),
            col("arrival_count", "integer", "입실").nn(),
            col("departure_count", "integer", "퇴실").nn(),
            col("no_show_count", "integer", "노쇼").nn(),
            col("guest_count", "integer", "투숙인원").nn(),
            col("room_revenue", "numeric(15,0)", "객실매출").nn().desc("부가세 제외, 콤프 포함"),
            col("facility_revenue", "numeric(15,0)", "부대매출").nn().desc("부가세 제외"),
            col("occupancy_rate", "numeric(5,2)", "객실점유율").generated("round(100.0 * rooms_sold / nullif(rooms_total - rooms_out, 0), 2)"),
            col("adr", "numeric(15,0)", "평균객실단가").generated("round(room_revenue / nullif(rooms_sold, 0))"),
            col("revpar", "numeric(15,0)", "객실당매출").generated("round(room_revenue / nullif(rooms_total - rooms_out, 0))"),
        ]),
    ]
}

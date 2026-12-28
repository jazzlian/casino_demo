//! resort — 복합리조트(IR): 법인, 사업장, 부대업장, 인허가, 부대업장 매출, 경영목표

use crate::dsl::*;

pub fn tables() -> Vec<Table> {
    vec![
        table("resort", "company", "법인").desc("지주회사와 운영 법인").kind(Kind::Master).rows(3).cols([
            col("company_code", "char(3)", "법인코드").pk(),
            col("company_name", "varchar(100)", "법인명").nn(),
            col("company_type", "varchar(2)", "법인구분").nn().desc("01 지주회사, 02 복합리조트, 03 카지노·호텔"),
            col("parent_company_code", "char(3)", "상위법인코드").fk("resort.company.company_code"),
            col("established_date", "date", "설립일").nn(),
        ]),
        table("resort", "property", "사업장")
            .desc("카지노와 호텔이 있는 영업장 단위. 기금과 허가는 이 단위로 정해진다")
            .kind(Kind::Master)
            .rows(4)
            .cols([
                col("property_code", "char(3)", "사업장코드").pk(),
                col("company_code", "char(3)", "법인코드").nn().fk("resort.company.company_code"),
                col("property_name", "varchar(100)", "사업장명").nn(),
                col("short_name", "varchar(20)", "약칭").nn(),
                col("property_type", "varchar(2)", "사업장구분").nn().desc("01 복합리조트, 02 카지노, 03 호텔·카지노"),
                col("region_name", "varchar(50)", "소재지").nn(),
                col("supervisor_code", "varchar(2)", "감독기관").nn().desc("01 문화체육관광부, 02 제주특별자치도"),
                col("casino_area", "numeric(10,2)", "전용영업장면적")
                    .nn()
                    .check("casino_area >= 330")
                    .desc("㎡. 관광진흥법 시행규칙 제29조"),
                col("hotel_yn", "char(1)", "호텔운영여부").nn(),
                col("standard_cash", "numeric(15,0)", "케이지기준시재").nn().desc("영업을 시작할 때 케이지에 두는 원화 현금"),
                col("chip_stock", "numeric(15,0)", "칩스보유총액").nn().desc("케이지·테이블·고객이 가진 칩스를 모두 더한 값과 같아야 한다"),
                col("opened_date", "date", "개장일").nn(),
                col("sort_order", "smallint", "정렬순서").nn(),
            ]),
        table("resort", "facility", "부대업장")
            .desc("식음, 스파, 클럽, 컨벤션, 리테일 등 카지노와 객실이 아닌 업장")
            .kind(Kind::Master)
            .rows(18)
            .cols([
                col("facility_id", "integer", "업장ID").pk().identity(),
                col("property_code", "char(3)", "사업장코드").nn().fk("resort.property.property_code"),
                col("facility_name", "varchar(100)", "업장명").nn(),
                col("facility_type", "varchar(2)", "업장구분").nn().desc("01 식음, 02 스파, 03 클럽, 04 컨벤션, 05 리테일, 06 테마시설"),
                col("capacity", "integer", "수용인원"),
                col("open_hours", "varchar(50)", "운영시간"),
                col("description", "varchar(500)", "소개"),
                col("facility_status", "varchar(2)", "운영상태").nn().default("'01'").desc("01 운영, 02 휴업"),
            ]),
        table("resort", "license", "인허가").desc("영업장별 허가·등록·검사와 만료일").kind(Kind::Master).rows(22).cols([
            col("license_id", "integer", "인허가ID").pk().identity(),
            col("property_code", "char(3)", "사업장코드").nn().fk("resort.property.property_code"),
            col("license_type", "varchar(2)", "인허가구분").nn().desc(
                "01 카지노업 허가, 02 관광호텔업 등록, 03 환전영업 등록, 04 카지노 전산시설 검사, 05 식품접객업 신고, 06 소방안전점검",
            ),
            col("license_no", "varchar(40)", "인허가번호").nn(),
            col("authority_name", "varchar(100)", "발급기관").nn(),
            col("issued_date", "date", "발급일").nn(),
            col("valid_until", "date", "유효일").desc("비어 있으면 기한이 없다"),
            col("remark", "varchar(500)", "비고"),
        ]),
        table("resort", "facility_sale", "부대업장매출")
            .desc("부대업장 POS 전표. 객실후불은 고객계정(folio)으로 넘어간다")
            .kind(Kind::Transaction)
            .rows(1_530_000)
            .cols([
                col("sale_id", "bigint", "전표ID").pk().seq(),
                col("business_date", "date", "영업일자").nn(),
                col("property_code", "char(3)", "사업장코드").nn().reference("resort.property.property_code"),
                col("facility_id", "integer", "업장ID").nn().reference("resort.facility.facility_id"),
                col("sold_at", "timestamptz", "판매일시").nn(),
                col("customer_id", "bigint", "고객ID").reference("customer.customer.customer_id"),
                col("guest_count", "smallint", "인원").nn().default("1"),
                col("payment_method", "varchar(2)", "결제수단").nn().desc("01 카드, 02 현금, 03 객실후불, 04 포인트, 05 콤프"),
                col("net_amount", "numeric(15,0)", "공급가액").nn(),
                col("vat_amount", "numeric(15,0)", "부가세").nn(),
                col("folio_id", "bigint", "고객계정ID").reference("hotel.folio.folio_id"),
                col("sale_status", "varchar(2)", "전표상태").nn().default("'01'").desc("01 정상, 02 취소"),
            ])
            .index(index(["facility_id", "business_date"]))
            .index(index(["customer_id"]).filter("customer_id IS NOT NULL"))
            .partition(monthly("business_date", WIN)),
        table("resort", "kpi_target", "경영목표").desc("사업장·월별 목표값").kind(Kind::Reference).rows(420).cols([
            col("property_code", "char(3)", "사업장코드").pk().fk("resort.property.property_code"),
            col("target_month", "date", "목표월").pk().desc("그 달의 1일"),
            col("kpi_code", "varchar(20)", "지표코드").pk().desc("CASINO_WIN, ROOM_REVENUE, FACILITY_SALES, VISITS"),
            col("target_value", "numeric(18,0)", "목표값").nn(),
        ]),
    ]
}

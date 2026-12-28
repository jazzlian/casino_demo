//! cage — 케이지: 환전, 칩스 교환, 크레딧, 시재 마감

use crate::dsl::*;

pub fn tables() -> Vec<Table> {
    vec![
        table("cage", "fx_rate", "환율").desc("날마다 받는 고시환율과 카지노 적용환율").kind(Kind::Reference).rows(4360).cols([
            col("rate_date", "date", "기준일").pk(),
            col("currency_code", "char(3)", "통화코드").pk(),
            col("base_rate", "numeric(12,4)", "매매기준율").nn().desc("외화 1단위의 원화 금액"),
            col("buy_rate", "numeric(12,4)", "매입율").nn().desc("고객에게서 외화를 살 때"),
            col("sell_rate", "numeric(12,4)", "매도율").nn().desc("고객에게 외화를 팔 때"),
        ]),
        table("cage", "cage_transaction", "케이지거래")
            .desc("환전, 칩스 교환, 티켓 지급, 크레딧. 현금과 칩스의 증감을 함께 적어 시재와 맞춘다")
            .kind(Kind::Transaction)
            .rows(4_400_000)
            .cols([
                col("txn_id", "bigint", "거래ID").pk().seq(),
                col("business_date", "date", "영업일자").nn(),
                col("property_code", "char(3)", "사업장코드").nn().reference("resort.property.property_code"),
                col("txn_at", "timestamptz", "거래일시").nn(),
                col("txn_type", "varchar(2)", "거래구분").nn().desc(
                    "01 외화 매입, 02 외화 매도, 03 칩스 교환, 04 티켓 지급, 05 크레딧 발행, 06 크레딧 상환, 07 칩스 판매, 08 잭팟 지급",
                ),
                col("customer_id", "bigint", "고객ID").nn().reference("customer.customer.customer_id"),
                col("admission_id", "bigint", "입장ID").reference("casino.admission.admission_id"),
                col("currency_code", "char(3)", "통화코드").nn().default("'KRW'"),
                col("foreign_amount", "numeric(15,2)", "외화금액"),
                col("fx_rate", "numeric(12,4)", "적용환율"),
                col("usd_amount", "numeric(15,2)", "미화환산액").desc("1만달러 고객확인 판단에 쓴다"),
                col("cash_in", "numeric(15,0)", "받은현금").nn().default("0"),
                col("cash_out", "numeric(15,0)", "준현금").nn().default("0"),
                col("chip_in", "numeric(15,0)", "받은칩스").nn().default("0"),
                col("chip_out", "numeric(15,0)", "준칩스").nn().default("0"),
                col("reference_id", "bigint", "관련번호").desc("티켓, 크레딧, 잭팟의 ID"),
                col("kyc_checked_yn", "char(1)", "고객확인여부").nn(),
                col("cashier_user_id", "varchar(30)", "출납원").nn().reference("common.app_user.user_id"),
                col("txn_status", "varchar(2)", "거래상태").nn().default("'01'").desc("01 정상, 02 취소"),
            ])
            .index(index(["customer_id", "business_date"]))
            .index(index(["property_code", "business_date", "txn_type"]))
            .partition(monthly("business_date", WIN)),
        table("cage", "credit_line", "크레딧한도").desc("고객별 크레딧(신용 칩스) 한도").kind(Kind::Master).rows(2220).cols([
            col("customer_id", "bigint", "고객ID").pk().fk("customer.customer.customer_id"),
            col("limit_amount", "numeric(15,0)", "한도").nn().check("limit_amount > 0"),
            col("approved_by", "varchar(30)", "승인자").nn().fk("common.app_user.user_id"),
            col("approved_date", "date", "승인일").nn(),
            col("review_date", "date", "재심사일").nn(),
            col("line_status", "varchar(2)", "한도상태").nn().default("'01'").desc("01 유효, 02 정지"),
        ]),
        table("cage", "marker", "크레딧전표")
            .desc("크레딧으로 내준 칩스와 상환")
            .kind(Kind::Transaction)
            .rows(17_700)
            .cols([
                col("marker_id", "bigint", "크레딧ID").pk().identity(),
                col("marker_no", "varchar(20)", "크레딧번호").nn().unique(),
                col("customer_id", "bigint", "고객ID").nn().fk("customer.customer.customer_id"),
                col("property_code", "char(3)", "사업장코드").nn().fk("resort.property.property_code"),
                col("issued_date", "date", "발행일").nn(),
                col("amount", "numeric(15,0)", "발행금액").nn(),
                col("due_date", "date", "상환기한").nn(),
                col("settled_amount", "numeric(15,0)", "상환금액").nn().default("0"),
                col("settled_date", "date", "상환완료일"),
                col("marker_status", "varchar(2)", "크레딧상태").nn().desc("01 미상환, 02 상환, 03 연체"),
                col("issued_by", "varchar(30)", "발행자").nn().fk("common.app_user.user_id"),
                col("approved_by", "varchar(30)", "승인자").nn().fk("common.app_user.user_id"),
            ])
            .check("settled_amount <= amount")
            .check("issued_by <> approved_by")
            .index(index(["customer_id"]))
            .index(index(["marker_status", "due_date"])),
        table("cage", "cage_day", "케이지일마감")
            .desc("케이지의 현금·칩스 시재. 예상 시재와 실사 시재의 차이가 과부족이다")
            .kind(Kind::Transaction)
            .rows(2900)
            .cols([
                col("property_code", "char(3)", "사업장코드").pk().fk("resort.property.property_code"),
                col("business_date", "date", "영업일자").pk(),
                col("opening_cash", "numeric(15,0)", "개시현금").nn(),
                col("cash_in", "numeric(15,0)", "입금").nn().default("0"),
                col("cash_out", "numeric(15,0)", "출금").nn().default("0"),
                col("count_in", "numeric(15,0)", "계수실인계액").nn().default("0").desc("드롭박스와 머신 현금함에서 넘겨받은 현금"),
                col("bank_in", "numeric(15,0)", "은행인출액").nn().default("0"),
                col("bank_out", "numeric(15,0)", "은행예치액").nn().default("0"),
                col("expected_cash", "numeric(15,0)", "예상현금")
                    .generated("opening_cash + cash_in - cash_out + count_in + bank_in - bank_out"),
                col("counted_cash", "numeric(15,0)", "실사현금"),
                col("opening_chip", "numeric(15,0)", "개시칩스").nn(),
                col("chip_in", "numeric(15,0)", "칩스입고").nn().default("0").desc("고객 교환과 테이블 회수"),
                col("chip_out", "numeric(15,0)", "칩스출고").nn().default("0").desc("필, 크레딧, 칩스 판매"),
                col("expected_chip", "numeric(15,0)", "예상칩스").generated("opening_chip + chip_in - chip_out"),
                col("counted_chip", "numeric(15,0)", "실사칩스"),
                col("day_status", "varchar(2)", "마감상태").nn().default("'01'").desc("01 영업중, 02 실사 완료, 04 확정"),
                col("counted_by", "varchar(30)", "실사자").fk("common.app_user.user_id"),
                col("verified_by", "varchar(30)", "확인자").fk("common.app_user.user_id"),
                col("counted_at", "timestamptz", "실사일시"),
            ])
            .check("counted_by <> verified_by"),
        table("cage", "cage_count", "시재실사내역").desc("권종·칩스 액면별로 센 시재").kind(Kind::Transaction).rows(29_000).cols([
            col("property_code", "char(3)", "사업장코드").pk().fk("resort.property.property_code"),
            col("business_date", "date", "영업일자").pk(),
            col("item_type", "varchar(2)", "실사구분").pk().desc("01 원화 지폐, 02 칩스"),
            col("face_value", "numeric(15,0)", "액면가").pk(),
            col("quantity", "integer", "수량").nn().check("quantity >= 0"),
            col("amount", "numeric(15,0)", "금액").nn(),
        ]),
    ]
}

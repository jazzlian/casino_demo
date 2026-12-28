//! pricing — 단가관리: 품목·공급사, 단가계약, 단가변경 결재, 발주, 메뉴 원가

use crate::dsl::*;

pub fn tables() -> Vec<Table> {
    vec![
        table("pricing", "item", "품목").desc("구매 품목").kind(Kind::Master).rows(60).cols([
            col("item_id", "integer", "품목ID").pk().identity(),
            col("item_code", "varchar(10)", "품목코드").nn().unique(),
            col("item_name", "varchar(100)", "품목명").nn(),
            col("category_code", "varchar(2)", "품목분류")
                .nn()
                .desc("01 식재료, 02 음료, 03 객실 비품, 04 린넨, 05 게임용품, 06 유니폼, 07 시설"),
            col("unit_name", "varchar(10)", "단위").nn(),
            col("item_status", "varchar(2)", "품목상태").nn().default("'01'").desc("01 사용, 02 중지"),
        ]),
        table("pricing", "supplier", "공급사").desc("거래하는 공급사").kind(Kind::Master).rows(16).cols([
            col("supplier_id", "integer", "공급사ID").pk().identity(),
            col("supplier_name", "varchar(100)", "공급사명").nn(),
            col("business_no", "varchar(20)", "사업자등록번호").nn().desc("가상 번호"),
            col("payment_days", "smallint", "대금지급일수").nn(),
            col("supplier_status", "varchar(2)", "거래상태").nn().default("'01'").desc("01 거래, 02 중지"),
        ]),
        table("pricing", "price_agreement", "단가계약")
            .desc("품목·공급사별 계약단가와 적용 기간")
            .kind(Kind::Master)
            .rows(600)
            .cols([
                col("agreement_id", "integer", "단가계약ID").pk().identity(),
                col("item_id", "integer", "품목ID").nn().fk("pricing.item.item_id"),
                col("supplier_id", "integer", "공급사ID").nn().fk("pricing.supplier.supplier_id"),
                col("unit_price", "numeric(15,0)", "계약단가").nn().check("unit_price > 0"),
                col("valid_from", "date", "적용시작일").nn(),
                col("valid_to", "date", "적용종료일"),
                col("approved_by", "varchar(30)", "승인자").nn().fk("common.app_user.user_id"),
            ])
            .unique(["item_id", "supplier_id", "valid_from"]),
        table("pricing", "price_change", "단가변경신청")
            .desc("계약단가를 바꾸려는 신청과 결재")
            .kind(Kind::Transaction)
            .rows(52)
            .cols([
                col("change_id", "integer", "신청ID").pk().identity(),
                col("item_id", "integer", "품목ID").nn().fk("pricing.item.item_id"),
                col("supplier_id", "integer", "공급사ID").nn().fk("pricing.supplier.supplier_id"),
                col("current_price", "numeric(15,0)", "현재단가").nn(),
                col("proposed_price", "numeric(15,0)", "신청단가").nn().check("proposed_price > 0"),
                col("change_rate", "numeric(7,2)", "변동률")
                    .generated("round(100.0 * (proposed_price - current_price) / nullif(current_price, 0), 2)"),
                col("apply_from", "date", "적용희망일").nn(),
                col("reason", "varchar(500)", "사유").nn(),
                col("change_status", "varchar(2)", "신청상태").nn().default("'01'").desc("01 신청, 02 승인, 03 반려"),
                col("requested_by", "varchar(30)", "신청자").nn().fk("common.app_user.user_id"),
                col("requested_at", "timestamptz", "신청일시").nn(),
                col("decided_by", "varchar(30)", "결재자").fk("common.app_user.user_id"),
                col("decided_at", "timestamptz", "결재일시"),
                col("decision_note", "varchar(500)", "결재의견"),
            ])
            .check("requested_by <> decided_by")
            .index(index(["change_status", "requested_at"])),
        table("pricing", "purchase_order", "발주")
            .desc("사업장별 발주서")
            .kind(Kind::Transaction)
            .rows(8070)
            .cols([
                col("po_id", "bigint", "발주ID").pk().identity(),
                col("po_no", "varchar(20)", "발주번호").nn().unique(),
                col("property_code", "char(3)", "사업장코드").nn().fk("resort.property.property_code"),
                col("supplier_id", "integer", "공급사ID").nn().fk("pricing.supplier.supplier_id"),
                col("order_date", "date", "발주일").nn(),
                col("receive_date", "date", "입고일"),
                col("po_status", "varchar(2)", "발주상태").nn().desc("01 발주, 02 입고, 03 취소"),
            ])
            .index(index(["order_date"])),
        table("pricing", "purchase_order_line", "발주내역")
            .desc("발주 품목과 단가. 계약단가와 다른 발주를 찾을 수 있다")
            .kind(Kind::Transaction)
            .rows(19_800)
            .cols([
                col("po_id", "bigint", "발주ID").pk().fk("pricing.purchase_order.po_id"),
                col("line_no", "smallint", "줄번호").pk(),
                col("item_id", "integer", "품목ID").nn().fk("pricing.item.item_id"),
                col("quantity", "numeric(12,2)", "수량").nn().check("quantity > 0"),
                col("order_price", "numeric(15,0)", "발주단가").nn(),
                col("contract_price", "numeric(15,0)", "계약단가").nn().desc("발주일에 유효한 단가"),
                col("line_amount", "numeric(15,0)", "금액").generated("round(quantity * order_price)"),
            ])
            .index(index(["item_id"])),
        table("pricing", "menu", "메뉴").desc("식음업장 메뉴와 판매가").kind(Kind::Master).rows(20).cols([
            col("menu_id", "integer", "메뉴ID").pk().identity(),
            col("facility_id", "integer", "업장ID").nn().fk("resort.facility.facility_id"),
            col("menu_name", "varchar(100)", "메뉴명").nn(),
            col("sale_price", "numeric(15,0)", "판매가").nn().desc("부가세 별도"),
            col("sales_weight", "smallint", "판매비중").nn().desc("업장 매출을 메뉴에 나눌 때 쓰는 가중치"),
        ]),
        table("pricing", "recipe_line", "레시피").desc("메뉴 1인분에 들어가는 품목과 양").kind(Kind::Reference).rows(67).cols([
            col("menu_id", "integer", "메뉴ID").pk().fk("pricing.menu.menu_id"),
            col("item_id", "integer", "품목ID").pk().fk("pricing.item.item_id"),
            col("quantity", "numeric(10,3)", "소요량").nn().check("quantity > 0"),
        ]),
        table("pricing", "menu_sales_day", "메뉴일판매").desc("메뉴별 하루 판매량과 표준원가").kind(Kind::Transaction).rows(14_500).cols([
            col("menu_id", "integer", "메뉴ID").pk().fk("pricing.menu.menu_id"),
            col("business_date", "date", "영업일자").pk(),
            col("quantity", "integer", "판매수량").nn(),
            col("sales_amount", "numeric(15,0)", "판매금액").nn(),
            col("cost_amount", "numeric(15,0)", "표준원가").nn().desc("레시피 소요량 × 그날의 계약단가"),
        ]),
    ]
}

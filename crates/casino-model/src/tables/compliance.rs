//! compliance — 준법: 고객확인, 의심거래 탐지, CTR·STR, 검사, 기금·세금, 감독기관 보고

use crate::dsl::*;

pub fn tables() -> Vec<Table> {
    vec![
        table("compliance", "kyc_review", "고객확인")
            .desc("고객확인(CDD)과 강화된 고객확인(EDD) 결과")
            .kind(Kind::History)
            .rows(538_000)
            .cols([
                col("review_id", "bigint", "고객확인ID").pk().identity(),
                col("customer_id", "bigint", "고객ID").nn().fk("customer.customer.customer_id"),
                col("review_type", "varchar(2)", "확인구분").nn().desc("01 일반(CDD), 02 강화(EDD)"),
                col("reviewed_date", "date", "확인일").nn(),
                col("next_review_date", "date", "다음확인일").nn(),
                col("risk_grade", "varchar(2)", "위험등급").nn().desc("01 낮음, 02 보통, 03 높음"),
                col("fund_source", "varchar(100)", "자금원천").desc("강화된 고객확인에서는 반드시 적는다"),
                col("reviewed_by", "varchar(30)", "확인자").nn().fk("common.app_user.user_id"),
            ])
            .check("review_type <> '02' OR fund_source IS NOT NULL")
            .index(index(["customer_id", "reviewed_date"])),
        table("compliance", "aml_alert", "의심거래탐지")
            .desc("규칙으로 찾은 의심 거래. 보고책임자가 보고 여부를 정한다")
            .kind(Kind::Transaction)
            .rows(210)
            .cols([
                col("alert_id", "bigint", "탐지ID").pk().identity(),
                col("rule_code", "varchar(2)", "탐지규칙")
                    .nn()
                    .desc("01 기준금액 바로 아래 나눠 거래, 02 게임 없이 칩스 교환, 03 짧은 기간 고액 반복"),
                col("customer_id", "bigint", "고객ID").nn().fk("customer.customer.customer_id"),
                col("property_code", "char(3)", "사업장코드").nn().fk("resort.property.property_code"),
                col("business_date", "date", "영업일자").nn(),
                col("amount", "numeric(15,0)", "금액").nn(),
                col("detail", "varchar(500)", "내용").nn(),
                col("alert_status", "varchar(2)", "검토상태").nn().default("'01'").desc("01 검토 대기, 02 보고 결정, 03 보고하지 않음"),
                col("decided_by", "varchar(30)", "보고책임자").fk("common.app_user.user_id"),
                col("decided_at", "timestamptz", "결정일시"),
                col("decision_note", "varchar(500)", "판단근거"),
            ])
            .unique(["rule_code", "customer_id", "business_date"])
            .index(index(["alert_status", "business_date"])),
        table("compliance", "ctr_report", "고액현금거래보고")
            .desc("같은 고객이 하루에 주거나 받은 현금이 1천만원 이상이면 30일 안에 금융정보분석원에 보고한다")
            .kind(Kind::Transaction)
            .rows(211_000)
            .cols([
                col("ctr_id", "bigint", "CTR ID").pk().identity(),
                col("report_no", "varchar(24)", "보고번호").nn().unique(),
                col("company_code", "char(3)", "보고법인").nn().fk("resort.company.company_code"),
                col("customer_id", "bigint", "고객ID").nn().fk("customer.customer.customer_id"),
                col("business_date", "date", "거래일").nn(),
                col("flow_type", "varchar(2)", "거래방향").nn().desc("01 영수(고객에게 받은 현금), 02 지급(고객에게 준 현금)"),
                col("amount", "numeric(15,0)", "금액").nn(),
                col("txn_count", "integer", "거래건수").nn(),
                col("due_date", "date", "보고기한").nn(),
                col("report_status", "varchar(2)", "보고상태").nn().default("'01'").desc("01 보고 대기, 02 전송중, 03 접수, 04 반려"),
                col("submitted_at", "timestamptz", "전송일시"),
                col("accepted_at", "timestamptz", "접수일시"),
                col("receipt_no", "varchar(30)", "접수번호"),
            ])
            .unique(["company_code", "customer_id", "business_date", "flow_type"])
            .index(index(["report_status", "due_date"]))
            .index(index(["business_date"])),
        table("compliance", "str_report", "의심거래보고")
            .desc("보고하기로 정한 의심거래. 결정한 날부터 3영업일 안에 보고한다. 보고 사실은 준법 담당자만 볼 수 있다")
            .kind(Kind::Transaction)
            .rows(80)
            .cols([
                col("str_id", "bigint", "STR ID").pk().identity(),
                col("report_no", "varchar(24)", "보고번호").nn().unique(),
                col("alert_id", "bigint", "탐지ID").nn().unique().fk("compliance.aml_alert.alert_id"),
                col("company_code", "char(3)", "보고법인").nn().fk("resort.company.company_code"),
                col("customer_id", "bigint", "고객ID").nn().fk("customer.customer.customer_id"),
                col("decided_date", "date", "보고결정일").nn(),
                col("due_date", "date", "보고기한").nn(),
                col("summary", "varchar(1000)", "의심사유").nn(),
                col("report_status", "varchar(2)", "보고상태").nn().default("'01'").desc("01 보고 대기, 02 전송중, 03 접수, 04 반려"),
                col("submitted_at", "timestamptz", "전송일시"),
                col("accepted_at", "timestamptz", "접수일시"),
                col("receipt_no", "varchar(30)", "접수번호"),
            ])
            .index(index(["report_status", "due_date"])),
        table("compliance", "inspection", "검사·점검")
            .desc("카지노기구와 전산시설 검사, 자체 점검 이력")
            .kind(Kind::Transaction)
            .rows(376)
            .cols([
                col("inspection_id", "bigint", "검사ID").pk().identity(),
                col("property_code", "char(3)", "사업장코드").nn().fk("resort.property.property_code"),
                col("target_type", "varchar(2)", "검사대상").nn().desc("01 머신, 02 카지노 전산시설, 03 폐쇄회로, 04 카운트룸"),
                col("machine_id", "integer", "머신ID").fk("casino.gaming_machine.machine_id"),
                col("inspected_date", "date", "검사일").nn(),
                col("valid_until", "date", "유효일"),
                col("inspector_name", "varchar(100)", "검사기관").nn(),
                col("inspection_result", "varchar(2)", "검사결과").nn().desc("01 적합, 02 부적합, 03 조건부 적합"),
                col("remark", "varchar(500)", "비고"),
            ])
            .index(index(["valid_until"])),
        table("compliance", "levy", "기금·세금적립")
            .desc("영업장별 연간 누계 매출로 계산한 관광진흥개발기금과 개별소비세(누진)")
            .kind(Kind::Transaction)
            .rows(192)
            .cols([
                col("property_code", "char(3)", "사업장코드").pk().fk("resort.property.property_code"),
                col("levy_type", "varchar(2)", "적립구분").pk().desc("01 관광진흥개발기금, 02 개별소비세"),
                col("base_month", "date", "기준월").pk().desc("그 달의 1일"),
                col("month_revenue", "numeric(15,0)", "월매출").nn(),
                col("year_revenue", "numeric(15,0)", "연누계매출").nn(),
                col("year_amount", "numeric(15,0)", "연누계적립액").nn(),
                col("month_amount", "numeric(15,0)", "월적립액").nn(),
                col("updated_at", "timestamptz", "계산일시").nn().default("now()"),
            ]),
        table("compliance", "levy_bracket", "기금·세금구간").desc("누진 구간과 요율").kind(Kind::Reference).rows(6).cols([
            col("levy_type", "varchar(2)", "적립구분").pk().desc("01 관광진흥개발기금, 02 개별소비세"),
            col("lower_amount", "numeric(15,0)", "구간하한").pk(),
            col("upper_amount", "numeric(15,0)", "구간상한"),
            col("levy_rate", "numeric(5,4)", "요율").nn(),
            col("legal_basis", "varchar(100)", "근거").nn(),
        ]),
        table("compliance", "regulatory_report", "감독기관보고")
            .desc("다음 달 10일까지 감독기관에 내는 월별 보고(영업준칙 제37조)")
            .kind(Kind::Transaction)
            .rows(276)
            .cols([
                col("report_id", "bigint", "보고ID").pk().identity(),
                col("property_code", "char(3)", "사업장코드").nn().fk("resort.property.property_code"),
                col("report_type", "varchar(2)", "보고구분").nn().desc("01 입장객 현황, 02 매출액 현황, 03 크레딧 내역"),
                col("report_month", "date", "대상월").nn().desc("그 달의 1일"),
                col("due_date", "date", "제출기한").nn(),
                col("content", "jsonb", "보고내용").nn(),
                col("report_status", "varchar(2)", "보고상태").nn().default("'01'").desc("01 보고 대기, 02 전송중, 03 접수, 04 반려"),
                col("submitted_at", "timestamptz", "제출일시"),
                col("accepted_at", "timestamptz", "접수일시"),
                col("receipt_no", "varchar(30)", "접수번호"),
            ])
            .unique(["property_code", "report_type", "report_month"])
            .index(index(["report_status", "due_date"])),
    ]
}

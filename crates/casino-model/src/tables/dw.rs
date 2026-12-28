//! dw — 데이터웨어하우스: 차원, 일별 사실, 고객가치, 데이터 품질

use crate::dsl::*;

pub fn tables() -> Vec<Table> {
    vec![
        table("dw", "dim_date", "날짜차원").desc("날짜 속성").kind(Kind::Reference).rows(1100).cols([
            col("date_key", "date", "날짜").pk(),
            col("year_no", "smallint", "연도").nn(),
            col("quarter_no", "smallint", "분기").nn(),
            col("month_start", "date", "월").nn().desc("그 달의 1일"),
            col("weekday_name", "varchar(3)", "요일").nn(),
            col("holiday_yn", "char(1)", "공휴일여부").nn(),
            col("season_name", "varchar(20)", "시즌").nn(),
        ]),
        table("dw", "dim_property", "사업장차원").desc("사업장과 법인 속성").kind(Kind::Reference).rows(4).cols([
            col("property_code", "char(3)", "사업장코드").pk(),
            col("property_name", "varchar(100)", "사업장명").nn(),
            col("short_name", "varchar(20)", "약칭").nn(),
            col("company_name", "varchar(100)", "법인명").nn(),
            col("type_name", "varchar(20)", "사업장구분명").nn(),
            col("sort_order", "smallint", "정렬순서").nn(),
        ]),
        table("dw", "dim_game", "게임차원").desc("게임 속성").kind(Kind::Reference).rows(8).cols([
            col("game_code", "varchar(4)", "게임코드").pk(),
            col("game_name", "varchar(30)", "게임명").nn(),
            col("class_name", "varchar(20)", "게임구분명").nn(),
            col("expected_hold", "numeric(5,3)", "기준홀드율").nn(),
        ]),
        table("dw", "fact_casino_day", "카지노일별사실")
            .desc("날짜·사업장·게임별 드롭, 매출, 이론매출")
            .kind(Kind::Transaction)
            .rows(23_200)
            .cols([
                col("date_key", "date", "날짜").pk(),
                col("property_code", "char(3)", "사업장코드").pk(),
                col("game_code", "varchar(4)", "게임코드").pk(),
                col("unit_count", "integer", "가동기구수").nn(),
                col("drop_amount", "numeric(15,0)", "드롭").nn(),
                col("win_amount", "numeric(15,0)", "매출").nn(),
                col("theo_win", "numeric(15,0)", "이론매출").nn(),
                col("turnover", "numeric(15,0)", "총베팅액").nn(),
                col("session_count", "integer", "게임기록수").nn(),
            ])
            .index(index(["property_code", "date_key"])),
        table("dw", "fact_visit_day", "입장일별사실")
            .desc("날짜·사업장·국적·등급별 입장과 소비")
            .kind(Kind::Transaction)
            .rows(135_000)
            .cols([
                col("date_key", "date", "날짜").pk(),
                col("property_code", "char(3)", "사업장코드").pk(),
                col("nationality_code", "char(3)", "국적코드").pk(),
                col("tier_code", "varchar(2)", "등급코드").pk(),
                col("visit_count", "integer", "입장수").nn(),
                col("drop_amount", "numeric(15,0)", "드롭").nn(),
                col("win_amount", "numeric(15,0)", "매출").nn(),
            ]),
        table("dw", "fact_revenue_day", "매출일별사실")
            .desc("날짜·사업장·부문별 매출")
            .kind(Kind::Transaction)
            .rows(11_600)
            .cols([
                col("date_key", "date", "날짜").pk(),
                col("property_code", "char(3)", "사업장코드").pk(),
                col("revenue_type", "varchar(2)", "매출부문").pk().desc("01 테이블, 02 머신, 03 객실, 04 식음, 05 기타 부대시설"),
                col("gross_amount", "numeric(15,0)", "총매출").nn(),
                col("comp_amount", "numeric(15,0)", "콤프금액").nn().default("0"),
            ])
            .index(index(["property_code", "date_key"])),
        table("dw", "fact_labor_month", "인건비월별사실")
            .desc("월·사업장·부문별 인원, 근로시간, 인건비")
            .kind(Kind::Transaction)
            .rows(253)
            .cols([
                col("month_key", "date", "월").pk(),
                col("property_code", "char(3)", "사업장코드").pk(),
                col("segment_code", "varchar(2)", "원가부문").pk(),
                col("head_count", "integer", "인원").nn(),
                col("worked_hours", "numeric(12,1)", "근로시간").nn(),
                col("overtime_hours", "numeric(12,1)", "연장시간").nn(),
                col("labor_cost", "numeric(15,0)", "인건비").nn(),
            ]),
        table("dw", "customer_value", "고객가치")
            .desc("달마다 만드는 고객별 최근성·빈도·금액 점수")
            .kind(Kind::Transaction)
            .rows(2_740_000)
            .cols([
                col("snapshot_month", "date", "기준월").pk(),
                col("customer_id", "bigint", "고객ID").pk(),
                col("visit_count", "integer", "12개월방문수").nn(),
                col("last_visit_date", "date", "최근방문일").nn(),
                col("theo_win", "numeric(15,0)", "12개월이론매출").nn(),
                col("actual_win", "numeric(15,0)", "12개월매출").nn(),
                col("comp_amount", "numeric(15,0)", "12개월콤프").nn(),
                col("segment_code", "varchar(2)", "고객군").nn().desc("01 핵심, 02 성장, 03 일반, 04 이탈 위험, 05 휴면"),
            ])
            .index(index(["customer_id"])),
        table("dw", "dq_result", "데이터품질결과").desc("영업일마다 돌리는 데이터 품질 점검 결과").kind(Kind::History).rows(720).cols([
            col("check_date", "date", "점검일").pk(),
            col("check_code", "varchar(10)", "점검코드").pk(),
            col("check_name", "varchar(200)", "점검항목").nn(),
            col("error_count", "integer", "오류건수").nn(),
            col("checked_at", "timestamptz", "점검일시").nn().default("now()"),
        ]),
    ]
}

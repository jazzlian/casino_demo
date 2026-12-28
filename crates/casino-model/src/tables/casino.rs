//! casino — 카지노 운영(CMS): 입장, 테이블·머신, 게임 기록, 칩스전표, 계수, 일마감

use crate::dsl::*;

pub fn tables() -> Vec<Table> {
    vec![
        table("casino", "game", "게임종류").desc("허가받아 운영하는 카지노 영업 종류와 이론 수치").kind(Kind::Reference).rows(8).cols([
            col("game_code", "varchar(4)", "게임코드").pk(),
            col("game_name", "varchar(30)", "게임명").nn(),
            col("game_class", "varchar(2)", "게임구분").nn().desc("01 테이블, 02 머신, 03 전자테이블"),
            col("house_edge", "numeric(6,4)", "하우스에지").nn().desc("베팅액 대비 카지노의 이론 승률"),
            col("expected_hold", "numeric(5,3)", "기준홀드율").nn().desc("드롭 대비 매출. 머신은 투입액 대비"),
            col("decisions_per_hour", "integer", "시간당게임수").nn(),
            col("sort_order", "smallint", "정렬순서").nn(),
        ]),
        table("casino", "chip_denomination", "칩스액면").desc("칩스 액면과 색").kind(Kind::Reference).rows(6).cols([
            col("chip_code", "varchar(4)", "칩스코드").pk(),
            col("face_value", "numeric(15,0)", "액면가").nn().unique(),
            col("color_name", "varchar(20)", "색").nn(),
            col("vip_yn", "char(1)", "VIP전용여부").nn().default("'N'"),
        ]),
        table("casino", "gaming_table", "게임테이블").desc("테이블 게임 기구와 배치").kind(Kind::Master).rows(276).cols([
            col("table_id", "integer", "테이블ID").pk().identity(),
            col("property_code", "char(3)", "사업장코드").nn().fk("resort.property.property_code"),
            col("table_no", "varchar(10)", "테이블번호").nn(),
            col("game_code", "varchar(4)", "게임코드").nn().fk("casino.game.game_code"),
            col("zone_code", "varchar(2)", "구역").nn().desc("01 일반 플로어, 02 VIP 룸"),
            col("min_bet", "numeric(15,0)", "최소베팅액").nn(),
            col("max_bet", "numeric(15,0)", "최대베팅액").nn(),
            col("standard_float", "numeric(15,0)", "기준칩스보유액").nn().desc("이보다 줄면 케이지에서 칩스를 채운다"),
            col("floor_x", "smallint", "배치X").nn(),
            col("floor_y", "smallint", "배치Y").nn(),
            col("installed_date", "date", "설치일").nn(),
            col("table_status", "varchar(2)", "기구상태").nn().default("'01'").desc("01 운영, 02 휴장, 03 폐기"),
        ])
        .unique(["property_code", "table_no"])
        .check("max_bet > min_bet"),
        table("casino", "gaming_machine", "게임머신").desc("슬롯머신, 비디오게임, 전자테이블").kind(Kind::Master).rows(340).cols([
            col("machine_id", "integer", "머신ID").pk().identity(),
            col("property_code", "char(3)", "사업장코드").nn().fk("resort.property.property_code"),
            col("machine_no", "varchar(10)", "머신번호").nn(),
            col("game_code", "varchar(4)", "게임코드").nn().fk("casino.game.game_code"),
            col("manufacturer", "varchar(50)", "제조사").nn(),
            col("model_name", "varchar(50)", "모델명").nn(),
            col("serial_no", "varchar(30)", "제조번호").nn().unique(),
            col("denomination", "numeric(9,0)", "1크레딧금액").nn(),
            col("theo_payout_rate", "numeric(5,2)", "이론배당률")
                .nn()
                .check("theo_payout_rate >= 75")
                .desc("%. 영업준칙(시행규칙 별표 9)의 하한은 75"),
            col("sas_address", "smallint", "통신주소").nn().desc("머신 관제 게이트웨이의 폴링 주소"),
            col("floor_x", "smallint", "배치X").nn(),
            col("floor_y", "smallint", "배치Y").nn(),
            col("installed_date", "date", "설치일").nn(),
            col("inspection_valid_until", "date", "검사유효일").nn().desc("카지노기구 검사 유효기간은 3년"),
            col("machine_status", "varchar(2)", "기구상태").nn().default("'01'").desc("01 운영, 02 점검중, 03 폐기"),
        ])
        .unique(["property_code", "machine_no"]),
        table("casino", "admission", "카지노입장")
            .desc("출입구에서 신분을 확인하고 내린 판정. 거절도 모두 남긴다(관광진흥법 제28·29조)")
            .kind(Kind::Transaction)
            .rows(2_340_000)
            .cols([
                col("admission_id", "bigint", "입장ID").pk().seq(),
                col("business_date", "date", "영업일자").nn(),
                col("property_code", "char(3)", "사업장코드").nn().reference("resort.property.property_code"),
                col("admitted_at", "timestamptz", "확인일시").nn(),
                col("customer_id", "bigint", "고객ID").reference("customer.customer.customer_id").desc("등록하지 못한 거절자는 비어 있다"),
                col("nationality_code", "char(3)", "국적코드").reference("common.country.country_code"),
                col("document_type", "varchar(2)", "제시신분증").desc("01 여권, 02 외국인등록증, 03 영주권 증명"),
                col("decision", "varchar(2)", "판정").nn().desc("01 입장, 02 거절"),
                col("deny_reason", "varchar(2)", "거절사유").desc("01 신분 확인 불가, 02 내국인, 03 19세 미만, 04 출입제한자, 05 카지노종사원"),
                col("left_at", "timestamptz", "퇴장일시"),
                col("checked_by", "varchar(30)", "확인자").nn().reference("common.app_user.user_id"),
            ])
            .check("(decision = '02') = (deny_reason IS NOT NULL)")
            .index(index(["customer_id", "business_date"]))
            .index(index(["property_code", "business_date"]))
            .partition(monthly("business_date", WIN)),
        table("casino", "play_session", "게임기록")
            .desc("고객이 한 테이블이나 머신에서 한 게임의 요약(레이팅). 테이블 일마감과 머신 미터의 근거다")
            .kind(Kind::Transaction)
            .rows(3_650_000)
            .cols([
                col("session_id", "bigint", "게임기록ID").pk().seq(),
                col("business_date", "date", "영업일자").nn(),
                col("property_code", "char(3)", "사업장코드").nn().reference("resort.property.property_code"),
                col("admission_id", "bigint", "입장ID").nn().reference("casino.admission.admission_id"),
                col("customer_id", "bigint", "고객ID").nn().reference("customer.customer.customer_id"),
                col("game_code", "varchar(4)", "게임코드").nn().reference("casino.game.game_code"),
                col("table_id", "integer", "테이블ID").reference("casino.gaming_table.table_id"),
                col("machine_id", "integer", "머신ID").reference("casino.gaming_machine.machine_id"),
                col("started_at", "timestamptz", "시작일시").nn(),
                col("ended_at", "timestamptz", "종료일시").nn(),
                col("avg_bet", "numeric(15,0)", "평균베팅액").nn(),
                col("turnover", "numeric(15,0)", "총베팅액").nn().desc("머신은 미터의 코인인"),
                col("cash_in", "numeric(15,0)", "현금투입액").nn().desc("테이블은 드롭박스에 넣은 현금, 머신은 지폐"),
                col("chips_in", "numeric(15,0)", "지참액").nn().desc("테이블은 들고 온 칩스, 머신은 넣은 티켓"),
                col("chips_out", "numeric(15,0)", "회수액").nn().desc("테이블은 들고 나간 칩스, 머신은 발권한 티켓"),
                col("jackpot_amount", "numeric(15,0)", "잭팟지급액").nn().default("0").desc("머신에서 직원이 직접 지급한 금액"),
                col("casino_win", "numeric(15,0)", "카지노승금").generated("cash_in + chips_in - chips_out - jackpot_amount"),
                col("theo_win", "numeric(15,0)", "이론매출").nn().desc("총베팅액 × 하우스에지"),
                col("point_earned", "integer", "적립포인트").nn().default("0"),
            ])
            .check("(table_id IS NULL) <> (machine_id IS NULL)")
            .index(index(["customer_id", "business_date"]))
            .index(index(["table_id", "business_date"]).filter("table_id IS NOT NULL"))
            .index(index(["machine_id", "business_date"]).filter("machine_id IS NOT NULL"))
            .partition(monthly("business_date", WIN)),
        table("casino", "chip_slip", "칩스전표")
            .desc("케이지와 테이블 사이의 칩스 이동(필·회수). 딜러, 감독자, 칩스관리직원이 서명한다(영업준칙 제19조)")
            .kind(Kind::Transaction)
            .rows(170_000)
            .cols([
                col("slip_id", "bigint", "전표ID").pk().identity(),
                col("slip_no", "varchar(20)", "전표번호").nn().unique(),
                col("business_date", "date", "영업일자").nn(),
                col("property_code", "char(3)", "사업장코드").nn().fk("resort.property.property_code"),
                col("table_id", "integer", "테이블ID").nn().fk("casino.gaming_table.table_id"),
                col("slip_type", "varchar(2)", "전표구분").nn().desc("01 필(케이지→테이블), 02 회수(테이블→케이지)"),
                col("amount", "numeric(15,0)", "금액").nn().check("amount > 0"),
                col("issued_at", "timestamptz", "발행일시").nn(),
                col("dealer_name", "varchar(50)", "딜러서명").nn(),
                col("supervisor_user_id", "varchar(30)", "감독자서명").nn().fk("common.app_user.user_id"),
                col("cage_user_id", "varchar(30)", "칩스관리자서명").nn().fk("common.app_user.user_id"),
                col("slip_status", "varchar(2)", "전표상태").nn().default("'01'").desc("01 유효, 02 무효(VOID)"),
                col("void_reason", "varchar(200)", "무효사유"),
                col("voided_by", "varchar(30)", "무효처리책임자").fk("common.app_user.user_id"),
            ])
            .check("supervisor_user_id <> cage_user_id")
            .check("(slip_status = '02') = (void_reason IS NOT NULL)")
            .index(index(["table_id", "business_date"]))
            .index(index(["property_code", "business_date"])),
        table("casino", "table_day", "테이블일마감")
            .desc("테이블별 하루 영업의 개시·마감 칩스와 드롭. 매출은 DB 가 계산하고 사람이 고칠 수 없다")
            .kind(Kind::Transaction)
            .rows(200_000)
            .cols([
                col("table_id", "integer", "테이블ID").pk().fk("casino.gaming_table.table_id"),
                col("business_date", "date", "영업일자").pk(),
                col("property_code", "char(3)", "사업장코드").nn().fk("resort.property.property_code"),
                col("opening_amount", "numeric(15,0)", "개시칩스").nn().desc("전날 마감칩스와 같아야 한다"),
                col("fill_amount", "numeric(15,0)", "필합계").nn().default("0"),
                col("credit_amount", "numeric(15,0)", "회수합계").nn().default("0"),
                col("closing_amount", "numeric(15,0)", "마감칩스"),
                col("drop_amount", "numeric(15,0)", "드롭액").desc("계수실에서 센 드롭박스 현금"),
                col("win_amount", "numeric(15,0)", "테이블매출")
                    .generated("drop_amount + closing_amount + credit_amount - opening_amount - fill_amount")
                    .desc("드롭 + 마감칩스 + 회수 - 개시칩스 - 필"),
                col("rated_drop", "numeric(15,0)", "기록드롭").desc("게임기록에 적힌 현금 합계"),
                col("day_status", "varchar(2)", "마감상태").nn().default("'01'").desc("01 영업중, 02 칩스 마감, 03 계수 완료, 04 확정"),
                col("closed_at", "timestamptz", "마감일시"),
                col("closed_by", "varchar(30)", "마감입력자").fk("common.app_user.user_id"),
                col("remark", "varchar(500)", "비고"),
            ])
            .index(index(["property_code", "business_date"])),
        table("casino", "table_day_chip", "마감칩스내역")
            .desc("테이블 마감 때 액면별로 센 칩스")
            .kind(Kind::Transaction)
            .rows(1_200_000)
            .cols([
                col("table_id", "integer", "테이블ID").pk().fk("casino.gaming_table.table_id"),
                col("business_date", "date", "영업일자").pk(),
                col("chip_code", "varchar(4)", "칩스코드").pk().fk("casino.chip_denomination.chip_code"),
                col("quantity", "integer", "수량").nn().check("quantity >= 0"),
                col("amount", "numeric(15,0)", "금액").nn(),
            ]),
        table("casino", "count_session", "계수")
            .desc("드롭박스와 머신 현금함 계수. 계산·기록·감독을 서로 다른 세 사람이 맡고, 분리 열쇠와 개봉 열쇠를 나눠 갖는다(영업준칙 제21·22조)")
            .kind(Kind::Transaction)
            .rows(5800)
            .cols([
                col("count_id", "bigint", "계수ID").pk().identity(),
                col("property_code", "char(3)", "사업장코드").nn().fk("resort.property.property_code"),
                col("business_date", "date", "영업일자").nn(),
                col("count_type", "varchar(2)", "계수구분").nn().desc("01 테이블 드롭박스, 02 머신 현금함"),
                col("started_at", "timestamptz", "시작일시").nn(),
                col("ended_at", "timestamptz", "종료일시"),
                col("counter_user_id", "varchar(30)", "계산담당").nn().fk("common.app_user.user_id"),
                col("recorder_user_id", "varchar(30)", "집계표작성담당").nn().fk("common.app_user.user_id"),
                col("supervisor_user_id", "varchar(30)", "감독담당").nn().fk("common.app_user.user_id"),
                col("removal_key_user_id", "varchar(30)", "분리열쇠담당").nn().fk("common.app_user.user_id"),
                col("expected_amount", "numeric(15,0)", "예상금액").nn(),
                col("counted_amount", "numeric(15,0)", "계수금액").nn(),
                col("count_status", "varchar(2)", "계수상태").nn().desc("01 진행중, 02 완료"),
            ])
            .unique(["property_code", "business_date", "count_type"])
            .check("counter_user_id <> recorder_user_id AND recorder_user_id <> supervisor_user_id AND counter_user_id <> supervisor_user_id")
            .check("removal_key_user_id NOT IN (counter_user_id, recorder_user_id, supervisor_user_id)"),
        table("casino", "count_line", "계수내역")
            .desc("드롭박스·현금함별 계수 결과(영업준칙 별지 제7호 집계표에 해당)")
            .kind(Kind::Transaction)
            .rows(436_000)
            .cols([
                col("count_id", "bigint", "계수ID").pk().fk("casino.count_session.count_id"),
                col("line_no", "integer", "줄번호").pk(),
                col("table_id", "integer", "테이블ID").fk("casino.gaming_table.table_id"),
                col("machine_id", "integer", "머신ID").fk("casino.gaming_machine.machine_id"),
                col("expected_amount", "numeric(15,0)", "예상금액").nn(),
                col("counted_amount", "numeric(15,0)", "계수금액").nn(),
                col("diff_amount", "numeric(15,0)", "차이").generated("counted_amount - expected_amount"),
            ])
            .check("(table_id IS NULL) <> (machine_id IS NULL)"),
        table("casino", "machine_day", "머신일마감")
            .desc("머신 관제에서 받은 하루 미터와 현금함 계수액")
            .kind(Kind::Transaction)
            .rows(246_000)
            .cols([
                col("machine_id", "integer", "머신ID").pk().fk("casino.gaming_machine.machine_id"),
                col("business_date", "date", "영업일자").pk(),
                col("property_code", "char(3)", "사업장코드").nn().fk("resort.property.property_code"),
                col("coin_in", "numeric(15,0)", "총베팅액").nn(),
                col("coin_out", "numeric(15,0)", "총당첨액").nn().desc("직원 지급 잭팟 포함"),
                col("bill_in", "numeric(15,0)", "지폐투입액").nn(),
                col("ticket_in", "numeric(15,0)", "티켓투입액").nn(),
                col("ticket_out", "numeric(15,0)", "티켓발권액").nn(),
                col("handpay", "numeric(15,0)", "직원지급액").nn(),
                col("win_amount", "numeric(15,0)", "머신매출")
                    .generated("bill_in + ticket_in - ticket_out - handpay")
                    .desc("지폐 + 투입티켓 - 발권티켓 - 직원지급. 총베팅액 - 총당첨액과 같아야 한다"),
                col("counted_cash", "numeric(15,0)", "현금함계수액"),
                col("coin_in_meter", "numeric(18,0)", "누적코인인").nn().desc("머신에 기록된 누적 미터"),
                col("coin_out_meter", "numeric(18,0)", "누적코인아웃").nn(),
                col("day_status", "varchar(2)", "마감상태").nn().default("'01'").desc("01 미터 수신, 03 계수 완료, 04 확정"),
            ])
            .index(index(["property_code", "business_date"])),
        table("casino", "jackpot", "잭팟지급").desc("머신에서 바로 지급하지 못해 직원이 확인하고 지급한 당첨금").kind(Kind::Transaction).rows(3710).cols([
            col("jackpot_id", "bigint", "잭팟ID").pk().identity(),
            col("property_code", "char(3)", "사업장코드").nn().fk("resort.property.property_code"),
            col("machine_id", "integer", "머신ID").nn().fk("casino.gaming_machine.machine_id"),
            col("business_date", "date", "영업일자").nn(),
            col("occurred_at", "timestamptz", "발생일시").nn(),
            col("session_id", "bigint", "게임기록ID").reference("casino.play_session.session_id"),
            col("customer_id", "bigint", "고객ID").nn().fk("customer.customer.customer_id"),
            col("amount", "numeric(15,0)", "금액").nn(),
            col("paid_at", "timestamptz", "지급일시"),
            col("paid_by", "varchar(30)", "지급자").fk("common.app_user.user_id"),
            col("verified_by", "varchar(30)", "확인자").fk("common.app_user.user_id"),
            col("jackpot_status", "varchar(2)", "지급상태").nn().desc("01 지급 대기, 02 지급 완료"),
        ])
        .check("paid_by <> verified_by")
        .index(index(["property_code", "business_date"])),
        table("casino", "casino_day", "카지노일마감")
            .desc("사업장별 하루 카지노 매출. 확정하면 기금·세금·전표의 기준이 된다")
            .kind(Kind::Transaction)
            .rows(2900)
            .cols([
                col("property_code", "char(3)", "사업장코드").pk().fk("resort.property.property_code"),
                col("business_date", "date", "영업일자").pk(),
                col("close_status", "varchar(2)", "마감상태").nn().default("'01'").desc("01 영업중, 02 마감 입력중, 03 확정"),
                col("table_count", "integer", "가동테이블수").nn().default("0"),
                col("machine_count", "integer", "가동머신수").nn().default("0"),
                col("visitor_count", "integer", "입장객수").nn().default("0"),
                col("denied_count", "integer", "입장거절수").nn().default("0"),
                col("table_drop", "numeric(15,0)", "테이블드롭").nn().default("0"),
                col("booth_drop", "numeric(15,0)", "칩스교환대드롭").nn().default("0"),
                col("table_win", "numeric(15,0)", "테이블매출").nn().default("0"),
                col("machine_drop", "numeric(15,0)", "머신투입현금").nn().default("0"),
                col("machine_win", "numeric(15,0)", "머신매출").nn().default("0"),
                col("total_win", "numeric(15,0)", "총매출액").generated("table_win + machine_win").desc("고객에게 받은 총금액 - 고객에게 준 총금액"),
                col("confirmed_at", "timestamptz", "확정일시"),
                col("confirmed_by", "varchar(30)", "확정자").fk("common.app_user.user_id"),
            ])
            .index(index(["business_date"])),
        table("casino", "variance", "마감차이")
            .desc("마감에서 예상과 실제가 다른 건. 사유를 적어야 마감을 확정할 수 있다")
            .kind(Kind::Transaction)
            .rows(430)
            .cols([
                col("variance_id", "bigint", "차이ID").pk().identity(),
                col("property_code", "char(3)", "사업장코드").nn().fk("resort.property.property_code"),
                col("business_date", "date", "영업일자").nn(),
                col("variance_type", "varchar(2)", "차이구분")
                    .nn()
                    .desc("01 드롭 계수, 02 머신 현금함, 03 케이지 현금, 04 케이지 칩스, 05 개시·마감 칩스"),
                col("table_id", "integer", "테이블ID").fk("casino.gaming_table.table_id"),
                col("machine_id", "integer", "머신ID").fk("casino.gaming_machine.machine_id"),
                col("expected_amount", "numeric(15,0)", "예상금액").nn(),
                col("actual_amount", "numeric(15,0)", "실제금액").nn(),
                col("diff_amount", "numeric(15,0)", "차이").generated("actual_amount - expected_amount"),
                col("reason_code", "varchar(2)", "사유").desc("01 권종 분류 착오, 02 전표 누락, 03 계수 착오, 04 장비 오류, 05 고객 분쟁 지급, 09 원인 조사중"),
                col("explanation", "varchar(500)", "설명"),
                col("variance_status", "varchar(2)", "처리상태").nn().default("'01'").desc("01 사유 미입력, 02 소명, 03 서베일런스 확인중, 04 종결"),
                col("explained_by", "varchar(30)", "소명자").fk("common.app_user.user_id"),
                col("explained_at", "timestamptz", "소명일시"),
            ])
            .index(index(["property_code", "business_date"]))
            .index(index(["variance_status"])),
    ]
}

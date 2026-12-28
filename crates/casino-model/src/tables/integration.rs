//! integration — 외부연동: 연동기관, 연동정의, 전문, 송수신 이력, 머신 이벤트, 카드 정산

use crate::dsl::*;

pub fn tables() -> Vec<Table> {
    vec![
        table("integration", "partner", "연동기관").desc("연동하는 외부 기관과 설비").kind(Kind::Reference).rows(7).cols([
            col("partner_code", "varchar(10)", "기관코드").pk(),
            col("partner_name", "varchar(100)", "기관명").nn(),
            col("partner_type", "varchar(2)", "기관구분").nn().desc("01 공공기관, 02 카지노 설비, 03 금융, 04 판매채널"),
            col("owner_dept", "varchar(50)", "담당부서").nn(),
            col("description", "varchar(500)", "설명"),
        ]),
        table("integration", "interface", "연동정의").desc("연동 종류별 방향, 주기, 재시도 정책").kind(Kind::Reference).rows(10).cols([
            col("interface_code", "varchar(20)", "연동코드").pk(),
            col("partner_code", "varchar(10)", "기관코드").nn().fk("integration.partner.partner_code"),
            col("interface_name", "varchar(100)", "연동명").nn(),
            col("direction", "varchar(2)", "방향").nn().desc("01 송신, 02 수신"),
            col("trigger_type", "varchar(2)", "주기").nn().desc("01 실시간, 02 하루 한 번, 03 한 달에 한 번"),
            col("legal_basis", "varchar(200)", "근거"),
            col("endpoint_path", "varchar(100)", "주소경로").nn(),
            col("timeout_ms", "integer", "응답제한시간").nn(),
            col("max_attempts", "smallint", "최대시도횟수").nn(),
            col("retry_minutes", "smallint", "재시도간격").nn(),
            col("interface_status", "varchar(2)", "사용상태").nn().default("'01'").desc("01 사용, 02 중지"),
        ]),
        table("integration", "message", "연동전문")
            .desc("주고받은 전문. 같은 열쇠의 전문은 한 번만 만든다")
            .kind(Kind::Transaction)
            .rows(412_000)
            .cols([
                col("message_id", "bigint", "전문ID").pk().seq(),
                col("created_at", "timestamptz", "생성일시").nn().default("now()"),
                col("business_date", "date", "영업일자").nn(),
                col("interface_code", "varchar(20)", "연동코드").nn().reference("integration.interface.interface_code"),
                col("property_code", "char(3)", "사업장코드").reference("resort.property.property_code"),
                col("message_key", "varchar(80)", "전문열쇠").nn().desc("보고번호처럼 업무에서 정한 고유 번호"),
                col("payload", "jsonb", "내용").nn(),
                col("message_status", "varchar(2)", "전문상태").nn().default("'01'").desc("01 대기, 02 성공, 03 재시도 대기, 04 중단"),
                col("attempt_count", "smallint", "시도횟수").nn().default("0"),
                col("next_attempt_at", "timestamptz", "다음시도일시"),
                col("completed_at", "timestamptz", "완료일시"),
                col("response_code", "varchar(10)", "응답코드"),
                col("response_message", "varchar(300)", "응답내용"),
                col("receipt_no", "varchar(30)", "접수번호"),
                col("source_type", "varchar(20)", "발생원천").desc("CTR, STR, REPORT, CARD, METER, FX, OTA"),
                col("source_id", "bigint", "발생원천ID"),
            ])
            .index(index(["message_status", "next_attempt_at"]).filter("message_status IN ('01','03')"))
            .index(index(["interface_code", "business_date"]))
            .index(index(["message_key"]))
            .index(index(["source_type", "source_id"]))
            .partition(monthly("created_at", WIN)),
        table("integration", "message_attempt", "연동시도이력").desc("전문을 보낼 때마다 남기는 결과").kind(Kind::History).rows(433_000).cols([
            col("attempt_id", "bigint", "시도ID").pk().seq(),
            col("attempted_at", "timestamptz", "시도일시").nn(),
            col("message_id", "bigint", "전문ID").nn().reference("integration.message.message_id"),
            col("attempt_no", "smallint", "시도순번").nn(),
            col("elapsed_ms", "integer", "응답시간").nn(),
            col("result_code", "varchar(10)", "결과코드").nn(),
            col("result_message", "varchar(300)", "결과내용"),
        ])
        .index(index(["message_id"]))
        .partition(monthly("attempted_at", WIN)),
        table("integration", "machine_event", "머신이벤트")
            .desc("머신 관제 게이트웨이가 보낸 상태 변화. 코드는 SAS 예외 코드를 따른다")
            .kind(Kind::History)
            .rows(1_060_000)
            .cols([
                col("event_id", "bigint", "이벤트ID").pk().seq(),
                col("event_at", "timestamptz", "발생일시").nn(),
                col("business_date", "date", "영업일자").nn(),
                col("property_code", "char(3)", "사업장코드").nn().reference("resort.property.property_code"),
                col("machine_id", "integer", "머신ID").nn().reference("casino.gaming_machine.machine_id"),
                col("event_code", "char(2)", "이벤트코드")
                    .nn()
                    .desc("11 문 열림, 12 문 닫힘, 17 전원 켜짐, 18 전원 꺼짐, 1B 현금함 분리, 1C 현금함 장착, 27 현금함 가득 참, 28 지폐 걸림, 60 프린터 통신 오류, 61 용지 없음"),
                col("work_order_no", "varchar(20)", "작업번호").desc("예정된 작업이면 적힌다. 문 열림에 작업번호가 없으면 서베일런스에 알린다"),
            ])
            .index(index(["machine_id", "event_at"]))
            .index(index(["property_code", "event_code", "event_at"]))
            .partition(monthly("event_at", WIN)),
        table("integration", "card_settlement", "카드매입정산").desc("호텔 카드 결제의 매입 요청과 입금 확인").kind(Kind::Transaction).rows(2900).cols([
            col("settlement_id", "bigint", "정산ID").pk().identity(),
            col("property_code", "char(3)", "사업장코드").nn().fk("resort.property.property_code"),
            col("business_date", "date", "영업일자").nn(),
            col("approval_count", "integer", "승인건수").nn(),
            col("approval_amount", "numeric(15,0)", "승인금액").nn(),
            col("fee_amount", "numeric(15,0)", "수수료").nn(),
            col("deposit_due_date", "date", "입금예정일").nn(),
            col("deposit_amount", "numeric(15,0)", "입금액"),
            col("deposit_date", "date", "입금일"),
            col("settlement_status", "varchar(2)", "정산상태").nn().default("'01'").desc("01 매입 요청, 02 입금 완료, 03 금액 차이"),
        ])
        .unique(["property_code", "business_date"]),
    ]
}

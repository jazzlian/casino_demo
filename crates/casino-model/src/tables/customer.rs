//! customer — 고객: 통합 고객, 신분증, 동의, 멤버십·포인트·콤프, 출입제한

use crate::dsl::*;

pub fn tables() -> Vec<Table> {
    vec![
        table("customer", "customer", "고객")
            .desc("카지노와 호텔이 함께 쓰는 고객 원장")
            .kind(Kind::Master)
            .rows(500_000)
            .cols([
                col("customer_id", "bigint", "고객ID").pk().identity(),
                col("customer_no", "varchar(12)", "고객번호").nn().unique(),
                col("customer_name", "varchar(100)", "성명").nn().desc("외국인은 여권의 영문 성명"),
                col("nationality_code", "char(3)", "국적코드").nn().fk("common.country.country_code"),
                col("resident_type", "varchar(2)", "거주구분")
                    .nn()
                    .desc("01 외국인, 02 해외이주자, 03 내국인. 내국인은 카지노에 들어갈 수 없다"),
                col("birth_date", "date", "생년월일").nn(),
                col("gender", "char(1)", "성별").nn(),
                col("mobile_no", "varchar(30)", "휴대폰번호"),
                col("email", "varchar(100)", "이메일"),
                col("casino_yn", "char(1)", "카지노이용여부").nn().default("'N'"),
                col("channel_code", "varchar(2)", "유입채널").nn().desc("01 개별 방문, 02 여행사·에이전트, 03 온라인, 04 호텔 투숙"),
                col("registered_date", "date", "등록일").nn(),
                col("occupation", "varchar(50)", "직업").desc("고객확인에서 묻는다. 비어 있으면 고액현금거래보고가 반려된다"),
                col("risk_grade", "varchar(2)", "자금세탁위험등급").nn().default("'01'").desc("01 낮음, 02 보통, 03 높음"),
                col("next_kyc_date", "date", "다음고객확인일").desc("이 날이 지나면 고객확인을 다시 해야 거래할 수 있다"),
                col("marketing_yn", "char(1)", "마케팅동의여부").nn().default("'N'"),
                col("customer_status", "varchar(2)", "고객상태").nn().default("'01'").desc("01 정상, 02 휴면, 03 탈퇴"),
                col("created_at", "timestamptz", "생성일시").nn().default("now()"),
                col("updated_at", "timestamptz", "수정일시").nn().default("now()"),
            ])
            .index(index(["customer_name"]))
            .index(index(["mobile_no"]))
            .index(index(["next_kyc_date"]).filter("casino_yn = 'Y'")),
        table("customer", "identity_document", "신분증")
            .desc("입장과 고객확인에 쓰는 신분증. 번호는 AES-256-GCM 으로 암호화하고 찾을 때는 HMAC 값으로 비교한다")
            .kind(Kind::Master)
            .rows(314_000)
            .cols([
                col("document_id", "bigint", "신분증ID").pk().identity(),
                col("customer_id", "bigint", "고객ID").nn().fk("customer.customer.customer_id"),
                col("document_type", "varchar(2)", "신분증구분").nn().desc("01 여권, 02 외국인등록증, 03 영주권 증명"),
                col("issuing_country_code", "char(3)", "발급국가코드").nn().fk("common.country.country_code"),
                col("document_no_enc", "bytea", "신분증번호암호문").nn(),
                col("document_no_hash", "char(64)", "신분증번호검색값").nn().unique(),
                col("document_no_masked", "varchar(20)", "신분증번호표시").nn(),
                col("expiry_date", "date", "만료일").nn(),
                col("verified_at", "timestamptz", "확인일시").nn(),
                col("verified_by", "varchar(30)", "확인자").nn(),
            ])
            .index(index(["customer_id"])),
        table("customer", "consent", "고객동의")
            .desc("개인정보 처리와 마케팅 동의 이력")
            .kind(Kind::History)
            .rows(1_150_000)
            .cols([
                col("consent_id", "bigint", "동의ID").pk().identity(),
                col("customer_id", "bigint", "고객ID").nn().fk("customer.customer.customer_id"),
                col("consent_type", "varchar(2)", "동의구분").nn().desc("01 개인정보 수집·이용, 02 마케팅, 03 계열사 제공"),
                col("consent_yn", "char(1)", "동의여부").nn(),
                col("consent_at", "timestamptz", "동의일시").nn(),
                col("channel_code", "varchar(2)", "동의채널").nn().desc("01 데스크, 02 홈페이지, 03 전화"),
            ])
            .index(index(["customer_id", "consent_type"])),
        table("customer", "tier", "멤버십등급").desc("등급별 적립률과 객실 할인율").kind(Kind::Reference).rows(5).cols([
            col("tier_code", "varchar(2)", "등급코드").pk(),
            col("tier_name", "varchar(30)", "등급명").nn(),
            col("min_point", "integer", "승급기준포인트").nn().desc("지난 12개월 적립"),
            col("comp_rate", "numeric(5,3)", "콤프율").nn().desc("이론매출 가운데 콤프로 돌려줄 수 있는 비율"),
            col("room_discount_rate", "numeric(5,3)", "객실할인율").nn(),
        ]),
        table("customer", "membership", "멤버십")
            .desc("고객별 등급과 포인트 잔액")
            .kind(Kind::Master)
            .rows(391_000)
            .cols([
                col("customer_id", "bigint", "고객ID").pk().fk("customer.customer.customer_id"),
                col("tier_code", "varchar(2)", "등급코드").nn().fk("customer.tier.tier_code"),
                col("joined_date", "date", "가입일").nn(),
                col("tier_valid_until", "date", "등급유효일").nn(),
                col("point_balance", "numeric(12,0)", "포인트잔액")
                    .nn()
                    .default("0")
                    .check("point_balance >= 0")
                    .desc("포인트원장의 합계와 같다"),
                col("host_user_id", "varchar(30)", "담당호스트").fk("common.app_user.user_id").desc("플래티넘 이상에게 배정한다"),
            ])
            .index(index(["tier_code", "joined_date"])),
        table("customer", "point_ledger", "포인트원장")
            .desc("포인트 적립·사용·소멸 내역")
            .kind(Kind::Transaction)
            .rows(2_740_000)
            .cols([
                col("ledger_id", "bigint", "원장ID").pk().seq(),
                col("business_date", "date", "영업일자").nn(),
                col("customer_id", "bigint", "고객ID").nn().reference("customer.customer.customer_id"),
                col("property_code", "char(3)", "사업장코드").nn().reference("resort.property.property_code"),
                col("entry_type", "varchar(2)", "거래구분").nn().desc("01 카지노 적립, 02 부대시설 적립, 03 사용, 04 소멸, 05 조정"),
                col("point_amount", "integer", "포인트").nn().desc("사용과 소멸은 음수"),
                col("source_type", "varchar(20)", "발생원천"),
                col("source_id", "bigint", "발생원천ID"),
                col("created_at", "timestamptz", "생성일시").nn().default("now()"),
            ])
            .index(index(["customer_id", "business_date"]))
            .partition(monthly("business_date", WIN)),
        table("customer", "comp", "콤프")
            .desc("고객에게 무상으로 제공한 객실·식음·교통·물품")
            .kind(Kind::Transaction)
            .rows(127_000)
            .cols([
                col("comp_id", "bigint", "콤프ID").pk().identity(),
                col("comp_no", "varchar(20)", "콤프번호").nn().unique(),
                col("customer_id", "bigint", "고객ID").nn().fk("customer.customer.customer_id"),
                col("property_code", "char(3)", "사업장코드").nn().fk("resort.property.property_code"),
                col("comp_type", "varchar(2)", "콤프구분").nn().desc("01 객실, 02 식음, 03 교통, 04 물품"),
                col("issued_date", "date", "발급일").nn(),
                col("amount", "numeric(15,0)", "금액").nn(),
                col("theo_basis", "numeric(15,0)", "산정기준이론매출").nn().desc("지난 90일 이론매출"),
                col("issued_by", "varchar(30)", "발급자").nn().fk("common.app_user.user_id"),
                col("approved_by", "varchar(30)", "승인자").fk("common.app_user.user_id").desc("한도를 넘으면 승인이 필요하다"),
                col("comp_status", "varchar(2)", "콤프상태").nn().default("'01'").desc("01 발급, 02 사용, 03 취소"),
                col("used_date", "date", "사용일"),
            ])
            .index(index(["customer_id", "issued_date"]))
            .index(index(["issued_date"])),
        table("customer", "exclusion", "출입제한")
            .desc("본인·가족 신청, 영업방해, 자금세탁 고위험으로 카지노에 들어올 수 없는 고객")
            .kind(Kind::Master)
            .rows(457)
            .cols([
                col("exclusion_id", "bigint", "출입제한ID").pk().identity(),
                col("customer_id", "bigint", "고객ID").nn().fk("customer.customer.customer_id"),
                col("exclusion_type", "varchar(2)", "제한사유").nn().desc("01 본인 신청, 02 가족 신청, 03 영업방해, 04 자금세탁 고위험"),
                col("property_code", "char(3)", "제한사업장").fk("resort.property.property_code").desc("비어 있으면 모든 사업장"),
                col("start_date", "date", "시작일").nn(),
                col("end_date", "date", "종료일").desc("비어 있으면 해제할 때까지"),
                col("reason", "varchar(500)", "사유").nn(),
                col("exclusion_status", "varchar(2)", "제한상태").nn().default("'01'").desc("01 적용중, 02 해제"),
                col("registered_by", "varchar(30)", "등록자").nn().fk("common.app_user.user_id"),
                col("released_by", "varchar(30)", "해제자").fk("common.app_user.user_id"),
                col("released_at", "timestamptz", "해제일시"),
            ])
            .index(index(["customer_id"]))
            .index(index(["exclusion_status", "end_date"])),
        table("customer", "service_note", "고객응대이력")
            .desc("컨시어지·호스트·프런트의 고객 응대 기록")
            .kind(Kind::History)
            .rows(116_000)
            .cols([
                col("note_id", "bigint", "응대ID").pk().identity(),
                col("customer_id", "bigint", "고객ID").nn().fk("customer.customer.customer_id"),
                col("contact_at", "timestamptz", "응대일시").nn(),
                col("channel_code", "varchar(2)", "응대채널").nn().desc("01 방문, 02 전화, 03 이메일, 04 홈페이지"),
                col("category_code", "varchar(2)", "응대분류").nn().desc("01 문의, 02 불만, 03 요청, 04 분실물, 05 VIP 관리"),
                col("summary", "varchar(500)", "내용").nn(),
                col("handler_user_id", "varchar(30)", "담당자").fk("common.app_user.user_id"),
            ])
            .index(index(["customer_id", "contact_at"])),
    ]
}

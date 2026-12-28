-- ============================================================================
--  casino : 복합리조트 업무 테스트용 데모 데이터베이스
--  04. 기준정보 (공통코드, 달력, 사업장, 기구, 객실, 직원·사용자, 품목, 카메라, 연동정의, 계정과목, 고객 사이트 글)
--    sf : 리조트 규모 배수. SF 1 = 테이블 276대, 머신 340대, 객실 1,230실, 하루 입장객 약 3천명
--  대상: PostgreSQL 16 이상
-- ============================================================================
\set ON_ERROR_STOP on
\if :{?sf}
\else
\set sf 0.1
\endif
SET client_min_messages = warning;
SET timezone TO 'Asia/Seoul';

-- ============================================================================
-- 0. 생성 도우미 (schema sim)
--    난수는 행의 번호를 해시한 값이다. 행을 읽는 순서나 병렬 실행과 관계없이 같은 번호에는 늘 같은 값이 나온다
-- ============================================================================
CREATE OR REPLACE FUNCTION sim.as_of() RETURNS date LANGUAGE sql IMMUTABLE PARALLEL SAFE AS $$ SELECT DATE '2026-12-27' $$;
COMMENT ON FUNCTION sim.as_of() IS '데모 데이터의 오늘. 전날까지 마감되어 있고 이날은 영업중이다';

CREATE OR REPLACE FUNCTION sim.u(k bigint, salt integer) RETURNS float8 LANGUAGE sql IMMUTABLE PARALLEL SAFE AS
$$ SELECT ((hashint8extended(k, salt) >> 11) + 4503599627370496)::float8 / 9007199254740992.0 $$;
COMMENT ON FUNCTION sim.u(bigint, integer) IS '번호 k 의 salt 번째 균등난수 [0, 1)';

CREATE OR REPLACE FUNCTION sim.z(k bigint, salt integer) RETURNS float8 LANGUAGE sql IMMUTABLE PARALLEL SAFE AS
$$ SELECT sqrt(-2 * ln(1 - sim.u(k, salt))) * cos(6.283185307179586 * sim.u(k, salt + 1000)) $$;
COMMENT ON FUNCTION sim.z(bigint, integer) IS '번호 k 의 salt 번째 정규난수';

CREATE OR REPLACE FUNCTION sim.pick(arr anyarray, k bigint, salt integer) RETURNS anyelement LANGUAGE sql IMMUTABLE PARALLEL SAFE AS
$$ SELECT arr[1 + floor(sim.u(k, salt) * cardinality(arr))::int] $$;

-- 한글 이름: 성은 빈도를 반영한다
CREATE OR REPLACE FUNCTION sim.kname(k bigint, g text) RETURNS text LANGUAGE sql IMMUTABLE PARALLEL SAFE AS $$
    SELECT sim.pick(string_to_array('김,김,김,김,김,김,김,김,김,김,김,이,이,이,이,이,이,이,박,박,박,박,최,최,최,정,정,정,강,조,윤,장,임,한,오,서,신,권,황,안,송,류,전,홍,고,문,양,손,배,백,허,유,남,심,노,하', ','), k, 901)
        || CASE g WHEN 'F' THEN sim.pick(string_to_array('서,지,수,민,은,유,하,윤,예,채,소,다,나,현,진,영,미,혜,선,가,세,연,아,주', ','), k, 902) || sim.pick(string_to_array('연,지,수,민,은,아,윤,영,미,경,희,정,주,원,율,빈,린,리,현,진,인,솔', ','), k, 903)
                  ELSE sim.pick(string_to_array('민,준,서,현,우,도,지,하,성,진,재,승,영,동,태,규,찬,건,시,상,경,정,종', ','), k, 902) || sim.pick(string_to_array('준,호,우,현,석,훈,환,범,혁,빈,욱,민,결,수,진,기,철,규,원,재', ','), k, 903) END
$$;

-- 규모 배수. 영업일 마감의 시뮬레이터도 읽는다
CREATE TABLE IF NOT EXISTS sim.setting (sf numeric NOT NULL, first_day date NOT NULL);
TRUNCATE sim.setting;
INSERT INTO sim.setting VALUES (:sf, DATE '2025-01-01');

-- ============================================================================
-- 1. 공통코드:  '그룹|그룹명|코드 이름;코드 이름;…'
-- ============================================================================
CREATE TEMP TABLE code_src (line text);
INSERT INTO code_src VALUES
('SEASON|시즌|01 비수기;02 평수기;03 성수기'),
('USER_ROLE|사용자 역할|EXECUTIVE 경영진;CASINO_MANAGER 카지노 총괄;PIT 피트 감독;COUNT 계산실;CAGE 케이지;ENTRY 입장 관리;HOST 고객 관리;FRONT 호텔 프런트;NIGHT_AUDIT 야간감사;HR 인사;PURCHASE 구매·단가;COMPLIANCE 준법감시;SURVEILLANCE 서베일런스;IT_OPS 전산 운영;SYSTEM 시스템'),
('USER_STATUS|사용자 상태|01 재직;02 휴직;03 퇴직'),
('DAY_STATUS|영업일 상태|01 영업중;02 마감'),
('PARAM_SOURCE|기준값 근거|01 법령;02 회사 정책'),
('JOB_STATUS|배치 상태|01 성공;02 실패;03 실행중'),
('COMPANY_TYPE|법인 구분|01 지주회사;02 복합리조트;03 카지노·호텔'),
('PROPERTY_TYPE|사업장 구분|01 복합리조트;02 카지노;03 호텔·카지노'),
('SUPERVISOR|감독기관|01 문화체육관광부;02 제주특별자치도'),
('FACILITY_TYPE|부대업장 구분|01 식음;02 스파;03 클럽;04 컨벤션;05 리테일;06 테마시설'),
('LICENSE_TYPE|인허가 구분|01 카지노업 허가;02 관광호텔업 등록;03 환전영업 등록;04 카지노 전산시설 검사;05 식품접객업 신고;06 소방안전점검'),
('PAYMENT_METHOD|결제수단|01 카드;02 현금;03 객실후불;04 포인트;05 콤프'),
('RESIDENT_TYPE|거주 구분|01 외국인;02 해외이주자;03 내국인'),
('CUSTOMER_CHANNEL|유입 채널|01 개별 방문;02 여행사·에이전트;03 온라인;04 호텔 투숙'),
('RISK_GRADE|자금세탁 위험등급|01 낮음;02 보통;03 높음'),
('CUSTOMER_STATUS|고객 상태|01 정상;02 휴면;03 탈퇴'),
('DOCUMENT_TYPE|신분증 구분|01 여권;02 외국인등록증;03 영주권 증명'),
('CONSENT_TYPE|동의 구분|01 개인정보 수집·이용;02 마케팅;03 계열사 제공'),
('CONSENT_CHANNEL|동의 채널|01 데스크;02 홈페이지;03 전화'),
('POINT_ENTRY_TYPE|포인트 거래|01 카지노 적립;02 부대시설 적립;03 사용;04 소멸;05 조정'),
('COMP_TYPE|콤프 구분|01 객실;02 식음;03 교통;04 물품'),
('COMP_STATUS|콤프 상태|01 발급;02 사용;03 취소'),
('EXCLUSION_TYPE|출입제한 사유|01 본인 신청;02 가족 신청;03 영업방해;04 자금세탁 고위험'),
('EXCLUSION_STATUS|출입제한 상태|01 적용중;02 해제'),
('CONTACT_CHANNEL|응대 채널|01 방문;02 전화;03 이메일;04 홈페이지'),
('NOTE_CATEGORY|응대 분류|01 문의;02 불만;03 요청;04 분실물;05 VIP 관리'),
('GAME_CLASS|게임 구분|01 테이블;02 머신;03 전자테이블'),
('TABLE_ZONE|테이블 구역|01 일반 플로어;02 VIP 룸'),
('EQUIPMENT_STATUS|기구 상태|01 운영;02 휴장·점검;03 폐기'),
('ADMISSION_DECISION|입장 판정|01 입장;02 거절'),
('DENY_REASON|입장 거절 사유|01 신분 확인 불가;02 내국인;03 19세 미만;04 출입제한자;05 카지노종사원'),
('SLIP_TYPE|칩스전표 구분|01 필;02 회수'),
('SLIP_STATUS|칩스전표 상태|01 유효;02 무효'),
('TABLE_DAY_STATUS|테이블 마감 상태|01 영업중;02 칩스 마감;03 계수 완료;04 확정'),
('COUNT_TYPE|계수 구분|01 테이블 드롭박스;02 머신 현금함'),
('CLOSE_STATUS|카지노 마감 상태|01 영업중;02 마감 입력중;03 확정'),
('CAGE_DAY_STATUS|케이지 마감 상태|01 영업중;02 실사 완료;04 확정'),
('VARIANCE_TYPE|마감 차이 구분|01 드롭 계수;02 머신 현금함;03 케이지 현금;04 케이지 칩스;05 개시·마감 칩스'),
('VARIANCE_REASON|마감 차이 사유|01 권종 분류 착오;02 전표 누락;03 계수 착오;04 장비 오류;05 고객 분쟁 지급;09 원인 조사중'),
('VARIANCE_STATUS|마감 차이 상태|01 사유 미입력;02 소명;03 서베일런스 확인중;04 종결'),
('CAGE_TXN_TYPE|케이지 거래|01 외화 매입;02 외화 매도;03 칩스 교환;04 티켓 지급;05 크레딧 발행;06 크레딧 상환;07 칩스 판매;08 잭팟 지급'),
('TXN_STATUS|거래 상태|01 정상;02 취소'),
('MARKER_STATUS|크레딧 상태|01 미상환;02 상환;03 연체'),
('JACKPOT_STATUS|잭팟 지급 상태|01 지급 대기;02 지급 완료'),
('TICKET_STATUS|티켓 상태|01 미사용;02 회수;03 만료;04 무효'),
('REDEEM_TYPE|티켓 회수 구분|01 케이지;02 무인교환기;03 머신 투입'),
('TICKET_EVENT_TYPE|티켓 이력|01 발권;02 지급;03 머신 투입;04 만료;05 무효;06 지급 거절'),
('ROOM_STATUS|객실 상태|01 공실(정비 완료);02 공실(정비 필요);03 투숙;04 판매 중지'),
('RESERVATION_CHANNEL|예약 채널|01 홈페이지;02 전화;03 온라인여행사;04 여행사;05 카지노 콤프;06 현장'),
('RESERVATION_STATUS|예약 상태|01 예약;02 투숙;03 퇴실;04 취소;05 노쇼'),
('STAY_STATUS|투숙 상태|01 투숙중;02 퇴실'),
('FOLIO_STATUS|고객계정 상태|01 열림;02 정산 완료'),
('FOLIO_LINE_TYPE|고객계정 내역|01 객실료;02 식음;03 부대시설;04 미니바·기타;05 노쇼 위약금;11 카드 결제;12 현금 결제;13 콤프 정산;14 포인트 결제'),
('HK_TASK_TYPE|객실정비 구분|01 퇴실 정비;02 점검·보수'),
('HK_TASK_STATUS|객실정비 상태|01 대기;02 완료'),
('AUDIT_STATUS|야간감사 상태|01 대기;02 완료'),
('AUDIT_STEP_RESULT|야간감사 단계 결과|01 정상;02 확인 필요'),
('ITEM_CATEGORY|품목 분류|01 식재료;02 음료;03 객실 비품;04 린넨;05 게임용품;06 유니폼;07 시설'),
('PRICE_CHANGE_STATUS|단가변경 상태|01 신청;02 승인;03 반려'),
('PO_STATUS|발주 상태|01 발주;02 입고;03 취소'),
('SEGMENT|원가 부문|01 카지노;02 호텔;03 부대시설;04 관리'),
('EMPLOYMENT_TYPE|고용 형태|01 정규직;02 계약직'),
('EMPLOYEE_STATUS|재직 상태|01 재직;02 휴직;03 퇴직'),
('SHIFT|근무조|01 주간;02 오후;03 야간;04 일반'),
('ATTENDANCE_STATUS|근태|01 정상;02 지각;03 결근;04 휴가'),
('LEAVE_TYPE|휴가 구분|01 연차;02 병가;03 경조'),
('LEAVE_STATUS|휴가 상태|01 신청;02 승인;03 반려'),
('COURSE|법정교육|01 자금세탁방지;02 책임도박;03 산업안전보건;04 직장 내 성희롱 예방;05 개인정보 보호'),
('KYC_TYPE|고객확인 구분|01 일반(CDD);02 강화(EDD)'),
('AML_RULE|의심거래 규칙|01 기준금액 바로 아래 나눠 거래;02 게임 없이 칩스 교환;03 짧은 기간 고액 반복'),
('AML_STATUS|의심거래 검토|01 검토 대기;02 보고 결정;03 보고하지 않음'),
('CASH_FLOW|현금 방향|01 영수;02 지급'),
('REPORT_STATUS|보고 상태|01 보고 대기;02 전송중;03 접수;04 반려'),
('INSPECTION_TARGET|검사 대상|01 머신;02 카지노 전산시설;03 폐쇄회로;04 카운트룸'),
('INSPECTION_RESULT|검사 결과|01 적합;02 부적합;03 조건부 적합'),
('LEVY_TYPE|기금·세금|01 관광진흥개발기금;02 개별소비세'),
('REG_REPORT_TYPE|감독기관 보고|01 입장객 현황;02 매출액 현황;03 크레딧 내역'),
('CAMERA_SCENE|촬영 장면|01 영업장 출입;02 환전·출납;03 게임 진행;04 카운트룸 계산;05 호텔 공용부;06 직원 통제구역'),
('CAMERA_TYPE|카메라 종류|01 고정;02 회전(PTZ);03 전방위'),
('CAMERA_STATUS|카메라 상태|01 정상;02 장애;03 점검중'),
('OUTAGE_CAUSE|카메라 장애 원인|01 통신;02 전원;03 저장장치;04 정기점검'),
('RECORDING_STATUS|녹화 보관 상태|01 보관;02 사건 보존'),
('ALERT_TYPE|감시 알림|01 출입제한자 입장 시도;02 테이블 홀드 이상;03 계수 차이;04 머신 문열림;05 고액 현금;06 카메라 장애;07 모니터링 발견;08 티켓 이상'),
('SEVERITY|중요도|01 낮음;02 보통;03 높음'),
('ALERT_STATUS|감시 알림 상태|01 미확인;02 확인중;03 사건 전환;04 이상 없음'),
('INCIDENT_TYPE|사건 구분|01 부정행위 의심;02 칩스 분실·절도;03 딜러 착오 지급;04 고객 분쟁;05 응급환자;06 소란;07 출입제한자;08 직원 비위 의심;09 시설·안전'),
('INCIDENT_STATUS|사건 상태|01 접수;02 조사중;03 종결'),
('INCIDENT_ACTION|사건 조치|01 접수;02 영상 확인;03 현장 확인;04 영상 보존;05 신고;06 종결'),
('REQUESTER_TYPE|영상 신청자|01 정보주체 본인;02 수사기관;03 감독기관;04 내부 감사'),
('FOOTAGE_STATUS|영상 신청 상태|01 접수;02 제공;03 거절'),
('PROVIDED_TYPE|영상 제공 방법|01 열람;02 사본'),
('PARTNER_TYPE|연동기관 구분|01 공공기관;02 카지노 설비;03 금융;04 판매채널'),
('DIRECTION|연동 방향|01 송신;02 수신'),
('TRIGGER_TYPE|연동 주기|01 실시간;02 하루 한 번;03 한 달에 한 번'),
('MESSAGE_STATUS|전문 상태|01 대기;02 성공;03 재시도 대기;04 중단'),
('MACHINE_EVENT|머신 이벤트|11 문 열림;12 문 닫힘;17 전원 켜짐;18 전원 꺼짐;1B 현금함 분리;1C 현금함 장착;27 현금함 가득 참;28 지폐 걸림;60 프린터 통신 오류;61 용지 없음'),
('SETTLEMENT_STATUS|카드 정산 상태|01 매입 요청;02 입금 완료;03 금액 차이'),
('REVENUE_TYPE|매출 부문|01 테이블;02 머신;03 객실;04 식음;05 기타 부대시설'),
('VALUE_SEGMENT|고객군|01 핵심;02 성장;03 일반;04 이탈 위험;05 휴면'),
('ACCESS_TYPE|개인정보 접근 유형|01 조회;02 신분증 번호 열람;03 다운로드;04 영상 열람'),
('PURPOSE|개인정보 접근 목적|01 입장 확인;02 거래 처리;03 투숙 업무;04 준법 업무;05 감시·사건;06 고객 응대'),
('FAQ_CATEGORY|문의 분류|01 객실 예약;02 멤버십;03 카지노 이용;04 개인정보'),
('INQUIRY_STATUS|문의 상태|01 답변 대기;02 답변 완료');
INSERT INTO common.code_group (code_group_id, code_group_name) SELECT split_part(line, '|', 1), split_part(line, '|', 2) FROM code_src;
INSERT INTO common.code (code_group_id, code, code_name, sort_order)
SELECT split_part(line, '|', 1), split_part(c, ' ', 1), substr(c, strpos(c, ' ') + 1), ord FROM code_src CROSS JOIN LATERAL string_to_table(split_part(line, '|', 3), ';') WITH ORDINALITY t(c, ord);

INSERT INTO common.country (country_code, country_name, currency_code, exchange_yn, sort_order) VALUES
('CHN','중국','CNY','Y',1),('JPN','일본','JPY','Y',2),('TWN','대만','TWD','Y',3),('HKG','홍콩','HKD','Y',4),('USA','미국','USD','Y',5),('MNG','몽골','MNT','N',6),('THA','태국','THB','N',7),('VNM','베트남','VND','N',8),
('PHL','필리핀','PHP','N',9),('SGP','싱가포르','SGD','N',10),('MYS','말레이시아','MYR','N',11),('RUS','러시아','RUB','N',12),('DEU','독일','EUR','Y',13),('GBR','영국','GBP','N',14),('AUS','호주','AUD','N',15),('KOR','대한민국','KRW','N',16);

-- ============================================================================
-- 2. 달력: 공휴일은 2025~2027년. 수요지수는 달 × 요일 × 연휴로 만들고 평균이 1 이 되게 맞춘다
-- ============================================================================
CREATE TEMP TABLE holiday (d date PRIMARY KEY, name text);
INSERT INTO holiday VALUES
('2025-01-01','신정'),('2025-01-27','임시공휴일'),('2025-01-28','설날 연휴'),('2025-01-29','설날'),('2025-01-30','설날 연휴'),('2025-03-01','삼일절'),('2025-03-03','대체공휴일'),('2025-05-05','어린이날·부처님오신날'),('2025-05-06','대체공휴일'),
('2025-06-03','대통령 선거일'),('2025-06-06','현충일'),('2025-08-15','광복절'),('2025-10-03','개천절'),('2025-10-05','추석 연휴'),('2025-10-06','추석'),('2025-10-07','추석 연휴'),('2025-10-08','대체공휴일'),('2025-10-09','한글날'),('2025-12-25','성탄절'),
('2026-01-01','신정'),('2026-02-16','설날 연휴'),('2026-02-17','설날'),('2026-02-18','설날 연휴'),('2026-03-01','삼일절'),('2026-03-02','대체공휴일'),('2026-05-05','어린이날'),('2026-05-24','부처님오신날'),('2026-05-25','대체공휴일'),
('2026-06-03','지방선거일'),('2026-06-06','현충일'),('2026-08-15','광복절'),('2026-08-17','대체공휴일'),('2026-09-24','추석 연휴'),('2026-09-25','추석'),('2026-09-26','추석 연휴'),('2026-10-03','개천절'),('2026-10-05','대체공휴일'),('2026-10-09','한글날'),('2026-12-25','성탄절'),
('2027-01-01','신정'),('2027-02-06','설날 연휴'),('2027-02-07','설날'),('2027-02-08','설날 연휴'),('2027-02-09','대체공휴일'),('2027-03-01','삼일절'),('2027-05-05','어린이날'),('2027-05-13','부처님오신날'),('2027-06-06','현충일'),('2027-08-15','광복절'),('2027-08-16','대체공휴일'),
('2027-09-14','추석 연휴'),('2027-09-15','추석'),('2027-09-16','추석 연휴'),('2027-10-03','개천절'),('2027-10-04','대체공휴일'),('2027-10-09','한글날'),('2027-10-11','대체공휴일'),('2027-12-25','성탄절'),('2027-12-27','대체공휴일');
INSERT INTO common.calendar (calendar_date, weekday_no, holiday_name, season_code, demand_index)
SELECT d, dow, name, CASE WHEN m >= 1.05 THEN '03' WHEN m < 0.96 THEN '01' ELSE '02' END, round((raw / avg(raw) OVER ())::numeric, 3)
  FROM (SELECT g.d::date AS d, extract(isodow FROM g.d)::int AS dow, h.name, mf.m,
               mf.m * (ARRAY[0.88,0.87,0.90,0.96,1.10,1.24,1.05])[extract(isodow FROM g.d)::int] * CASE WHEN h.name IS NOT NULL THEN 1.12 ELSE 1 END
               * CASE WHEN to_char(g.d, 'MMDD') BETWEEN '1001' AND '1007' OR to_char(g.d, 'MMDD') BETWEEN '0429' AND '0506' OR g.d BETWEEN '2025-01-28' AND '2025-02-04' OR g.d BETWEEN '2026-02-15' AND '2026-02-23' OR g.d BETWEEN '2027-02-05' AND '2027-02-12' THEN 1.16 ELSE 1 END AS raw
          FROM generate_series(DATE '2025-01-01', DATE '2027-12-31', interval '1 day') g(d)
          LEFT JOIN holiday h ON h.d = g.d::date
          CROSS JOIN LATERAL (SELECT (ARRAY[0.94,0.96,0.92,0.98,1.05,0.97,1.07,1.13,0.95,1.08,0.95,1.04])[extract(month FROM g.d)::int] AS m) mf) x;

-- ============================================================================
-- 3. 업무 기준값. 근거는 docs/02_법령검토서.md
-- ============================================================================
INSERT INTO common.business_parameter (param_code, effective_from, effective_to, param_name, param_value, unit, source_type, description) VALUES
('ADMIT_MIN_AGE','2000-01-01',NULL,'카지노 입장 최소 나이',19,'세','01','관광진흥법 제28조 제1항 제8호. 만 나이'),
('KYC_CHIP_AMOUNT','2019-07-01',NULL,'칩스 거래 고객확인 기준금액',3000000,'원','01','특정금융정보법 시행령. 일회성 거래'),
('KYC_FX_USD','2019-07-01',NULL,'외화 거래 고객확인 기준금액',10000,'USD','01','특정금융정보법 시행령. 매매기준율로 미화 환산'),
('CTR_AMOUNT','2019-07-01',NULL,'고액현금거래보고 기준금액',10000000,'원','01','특정금융정보법 제4조의2. 같은 고객의 하루 합계, 영수와 지급을 따로 본다'),
('CTR_REPORT_DAYS','2006-01-18',NULL,'고액현금거래보고 기한',30,'일','01','거래일부터'),
('STR_REPORT_DAYS','2021-03-25',NULL,'의심거래보고 기한',3,'영업일','01','특정금융거래정보 보고 및 감독규정 제3조. 보고하기로 결정한 때부터'),
('AML_WEEK_AMOUNT','2025-01-01',NULL,'7일 현금 영수 탐지 기준',30000000,'원','02','의심거래 탐지 규칙 03'),
('KYC_CYCLE_HIGH','2025-01-01',NULL,'고객확인 주기(위험 높음)',12,'개월','02',NULL),
('KYC_CYCLE_MID','2025-01-01',NULL,'고객확인 주기(위험 보통)',24,'개월','02',NULL),
('KYC_CYCLE_LOW','2025-01-01',NULL,'고객확인 주기(위험 낮음)',36,'개월','02',NULL),
('MIN_PAYOUT_RATE','2008-01-01',NULL,'머신 이론배당률 하한',75,'%','01','관광진흥법 시행규칙 별표 9'),
('PAYOUT_DEVIATION','2008-01-01',NULL,'이론·실제 배당률 차이 통보 기준',5,'%p','01','관광진흥법 시행규칙 별표 9. 넘으면 검사기관에 알린다'),
('COUNT_MIN_STAFF','2008-01-01',NULL,'드롭박스 계수 최소 인원',3,'명','01','카지노업 영업준칙 제22조. 계산, 집계표 작성, 감독'),
('CCTV_COUNT_DAYS','2008-01-01',NULL,'카운트룸 녹화물 최소 보관기간',20,'일','01','카지노업 영업준칙'),
('CCTV_OTHER_DAYS','2008-01-01',NULL,'그 밖의 녹화물 최소 보관기간',6,'일','01','카지노업 영업준칙'),
('CCTV_RETENTION_DAYS','2025-01-01',NULL,'녹화물 보관기간',30,'일','02','표준 개인정보 보호지침 제41조를 참고해 정한 기간'),
('EVIDENCE_HOLD_DAYS','2025-01-01',NULL,'사건 영상 보존기간',365,'일','02','사건이 끝나지 않으면 연장한다'),
('FOOTAGE_REQUEST_DAYS','2011-09-30',NULL,'영상 열람 요구 처리기한',10,'일','01','개인정보 보호법 제35조'),
('MONTHLY_REPORT_DAY','2008-01-01',NULL,'감독기관 월별 보고 기한',10,'일','01','카지노업 영업준칙 제37조. 다음 달'),
('TICKET_VALID_DAYS','2025-01-01',NULL,'티켓 유효기간',180,'일','02',NULL),
('HOLD_ALERT_LOW','2025-01-01',NULL,'테이블 홀드율 알림 하한',-120,'%','02','드롭 1천만원 이상인 테이블만'),
('HOLD_ALERT_HIGH','2025-01-01',NULL,'테이블 홀드율 알림 상한',95,'%','02','드롭 1천만원 이상인 테이블만'),
('VARIANCE_ALERT','2025-01-01',NULL,'계수 차이 알림 기준',100000,'원','02','이 금액 이상이면 서베일런스에 알린다'),
('LARGE_CASH_ALERT','2025-01-01',NULL,'고액 현금 지급 알림 기준',100000000,'원','02','한 번에 주는 현금'),
('MARKER_DUE_DAYS','2025-01-01',NULL,'크레딧 상환기한',30,'일','02',NULL),
('COMP_HOST_LIMIT','2025-01-01',NULL,'호스트 단독 콤프 발급 한도',500000,'원','02','넘으면 카지노 총괄 승인'),
('LOGIN_MAX_FAIL','2025-01-01',NULL,'로그인 연속 실패 한도',5,'회','02',NULL),
('LOGIN_LOCK_MINUTES','2025-01-01',NULL,'로그인 잠금 시간',10,'분','02',NULL),
('PRICE_APPROVAL_RATE','2025-01-01',NULL,'단가 인상 경영진 승인 기준',10,'%','02',NULL),
('POINT_RATE','2025-01-01',NULL,'포인트 적립률',5,'%','02','이론매출 대비'),
('HOTEL_POINT_RATE','2025-01-01',NULL,'호텔 포인트 적립률',1,'%','02','숙박과 객실로 단 이용 금액 대비'),
('NO_SHOW_FEE_RATE','2025-01-01',NULL,'노쇼 위약금',50,'%','02','첫날 객실료 대비'),
('CANCEL_FREE_DAYS','2025-01-01',NULL,'무료 취소 기한',1,'일','02','도착일 며칠 전까지'),
('CARD_FEE_RATE','2025-01-01',NULL,'카드 수수료율',1.8,'%','02',NULL),
('CARD_DEPOSIT_DAYS','2025-01-01',NULL,'카드 매입대금 입금일수',3,'일','02',NULL),
('WEEKLY_HOURS','2021-07-01',NULL,'주 근로시간 한도',52,'시간','01','근로기준법 제53조. 연장근로 포함'),
('MONTHLY_HOURS','2018-01-01',NULL,'월 소정근로시간',209,'시간','01','통상시급 계산'),
('MIN_WAGE','2025-01-01','2025-12-31','최저임금(시급)',10030,'원','01','최저임금 고시'),
('MIN_WAGE','2026-01-01','2026-12-31','최저임금(시급)',10320,'원','01','최저임금 고시'),
('MIN_WAGE','2027-01-01',NULL,'최저임금(시급)',10700,'원','01','최저임금 고시'),
('VAT_RATE','1977-07-01',NULL,'부가가치세율',10,'%','01',NULL);

-- ============================================================================
-- 4. 법인, 사업장, 부대업장, 등급, 기금 구간
-- ============================================================================
INSERT INTO resort.company VALUES ('CBG','㈜클라우드브로그룹','01',NULL,'1998-05-04'),('CBC','클라우드브로시티㈜','02','CBG','2012-07-10'),('CBR','클라우드브로리조트㈜','03','CBG','2000-03-02');
INSERT INTO resort.property (property_code, company_code, property_name, short_name, property_type, region_name, supervisor_code, casino_area, hotel_yn, standard_cash, chip_stock, opened_date, sort_order) VALUES
('ICN','CBC','클라우드브로시티 인천','인천','01','인천 중구','01',8726.8,'Y',GREATEST(3000000000, round(30000000000 * :sf, -8)),0,'2018-04-20',1),
('SEL','CBR','클라우드브로카지노 서울','서울','02','서울 광진구','01',2685.9,'N',GREATEST(2000000000, round(20000000000 * :sf, -8)),0,'2005-03-02',2),
('PUS','CBR','클라우드브로호텔 부산','부산','03','부산 해운대구','01',1483.7,'Y',GREATEST(1000000000, round(8000000000 * :sf, -8)),0,'2001-07-14',3),
('CJU','CBR','클라우드브로카지노 제주','제주','02','제주 제주시','02',1265.1,'N',GREATEST(1000000000, round(6000000000 * :sf, -8)),0,'2007-09-01',4);
INSERT INTO resort.facility (facility_id, property_code, facility_name, facility_type, capacity, open_hours, description) VALUES
(1,'ICN','뷔페 구름상','01',320,'07:00~22:00','라이브 그릴과 해산물 코너가 있는 뷔페'),(2,'ICN','광둥식당 백운루','01',120,'11:30~22:00','딤섬과 북경오리를 내는 광둥 요리'),(3,'ICN','일식당 나기','01',80,'12:00~22:00','제철 사시미와 스키야키'),
(4,'ICN','라운지 운해','01',90,'09:00~24:00','애프터눈티와 와인'),(5,'ICN','스파 물안개','02',500,'06:00~22:00','실내외 스파와 찜질 공간'),(6,'ICN','클럽 자정','03',1500,'21:00~05:00','금·토요일에 여는 클럽'),(7,'ICN','대연회장 구름마루','04',1600,'행사별','1,600명까지 들어가는 연회장'),
(8,'ICN','부티크 온','05',200,'10:30~20:30','의류와 잡화'),(9,'ICN','편집숍 결','05',150,'10:30~20:30','국내 디자이너 상품'),(10,'ICN','놀이공원 뭉게','06',2000,'10:00~21:00','아이와 함께 가는 실내 놀이 공간'),(11,'SEL','카지노 라운지 서울','01',60,'24시간','카지노 고객 전용 라운지'),
(12,'PUS','뷔페 해무','01',260,'07:00~22:00','바다가 보이는 뷔페'),(13,'PUS','한식당 달맞이','01',90,'11:30~22:00','한우와 전복 요리'),(14,'PUS','라운지 수평선','01',70,'10:00~24:00','해변을 내려다보는 라운지'),(15,'PUS','노천온천 파도','02',400,'06:00~22:00','노천 온천'),
(16,'PUS','부티크 해변','05',80,'10:30~20:30','리조트웨어와 기념품'),(17,'PUS','해변 연회장','04',700,'행사별','바다 쪽으로 열린 연회장'),(18,'CJU','카지노 라운지 제주','01',50,'24시간','카지노 고객 전용 라운지');
INSERT INTO customer.tier VALUES ('01','클래식',0,0.100,0.050),('02','실버',30000,0.120,0.080),('03','골드',150000,0.160,0.120),('04','플래티넘',600000,0.200,0.180),('05','다이아몬드',2000000,0.250,0.250);
INSERT INTO compliance.levy_bracket VALUES
('01',0,1000000000,0.01,'관광진흥법 시행령 제30조 제2항'),('01',1000000000,10000000000,0.05,'관광진흥법 시행령 제30조 제2항'),('01',10000000000,NULL,0.10,'관광진흥법 시행령 제30조 제2항'),
('02',0,50000000000,0,'개별소비세법 제1조 제5항'),('02',50000000000,100000000000,0.02,'개별소비세법 제1조 제5항'),('02',100000000000,NULL,0.04,'개별소비세법 제1조 제5항');
INSERT INTO resort.license (property_code, license_type, license_no, authority_name, issued_date, valid_until, remark)
SELECT p.property_code, v.t, '가상-' || p.property_code || '-' || v.t || '-' || to_char(v.issued, 'YYYY'), CASE v.t WHEN '01' THEN common.fn_code_name('SUPERVISOR', p.supervisor_code) WHEN '04' THEN '카지노기구 검사기관(가상)' WHEN '03' THEN '관할 세관' ELSE p.region_name || '청' END, v.issued, v.until, v.note
  FROM resort.property p CROSS JOIN LATERAL (VALUES
    ('01', p.opened_date - 40, NULL::date, '전용영업장 ' || p.casino_area || '㎡'),
    ('02', p.opened_date - 60, NULL, NULL), ('03', p.opened_date - 20, NULL, NULL),
    ('04', CASE p.property_code WHEN 'PUS' THEN DATE '2024-02-10' WHEN 'SEL' THEN DATE '2025-06-18' WHEN 'CJU' THEN DATE '2024-11-05' ELSE DATE '2025-03-12' END,
           CASE p.property_code WHEN 'PUS' THEN DATE '2027-02-09' WHEN 'SEL' THEN DATE '2028-06-17' WHEN 'CJU' THEN DATE '2027-11-04' ELSE DATE '2028-03-11' END, '검사 유효기간 3년'),
    ('05', p.opened_date - 15, NULL, NULL), ('06', DATE '2026-05-20', DATE '2027-05-19', NULL)) v(t, issued, until, note)
 WHERE v.t <> '02' OR p.hotel_yn = 'Y';

-- ============================================================================
-- 5. 게임, 칩스, 테이블, 머신, 무인교환기 (규모 배수를 따른다)
-- ============================================================================
INSERT INTO casino.game VALUES ('BAC','바카라','01',0.0120,0.115,70,1),('BJ','블랙잭','01',0.0080,0.135,60,2),('ROU','룰렛','01',0.0270,0.190,38,3),('SIC','다이사이','01',0.0278,0.185,45,4),('POK','캐리비안 스터드 포커','01',0.0250,0.210,40,5),
('SLOT','슬롯머신','02',0.0800,0.560,500,6),('VID','비디오게임','02',0.0600,0.420,450,7),('ETG','전자테이블','03',0.0400,0.280,120,8);
INSERT INTO casino.chip_denomination VALUES ('C10K',10000,'파랑','N'),('C50K',50000,'초록','N'),('C100',100000,'빨강','N'),('C500',500000,'보라','N'),('C1M',1000000,'주황','N'),('C10M',10000000,'금색','Y');

INSERT INTO casino.gaming_table (property_code, table_no, game_code, zone_code, min_bet, max_bet, standard_float, floor_x, floor_y, installed_date)
SELECT property_code, game || '-' || lpad(row_number() OVER (PARTITION BY property_code, game ORDER BY i)::text, 3, '0'), game, zone,
       CASE WHEN zone = '02' THEN 1000000 WHEN game = 'BAC' THEN 50000 ELSE 10000 END, CASE WHEN zone = '02' THEN 300000000 WHEN game = 'BAC' THEN 20000000 ELSE 5000000 END,
       CASE WHEN zone = '02' THEN 1000000000 ELSE 200000000 END,
       -- 일반 플로어는 왼쪽, VIP 룸은 오른쪽에 줄을 맞춰 놓는다
       CASE WHEN zone = '01' THEN 8 + ((pos - 1) % cols) * 10 ELSE 14 + cols * 10 + ((pos - 1) % 3) * 10 END, CASE WHEN zone = '01' THEN 8 + ((pos - 1) / cols) * 10 ELSE 8 + ((pos - 1) / 3) * 10 END, opened_date
  FROM (SELECT x.*, row_number() OVER (PARTITION BY property_code, zone ORDER BY i) AS pos, GREATEST(4, ceil(sqrt(n * 1.4)))::int AS cols
          FROM (SELECT y.*, CASE WHEN game = 'BAC' AND row_number() OVER (PARTITION BY property_code, game ORDER BY i) % 3 = 2 THEN '02' ELSE '01' END AS zone
                  FROM (SELECT p.property_code, p.opened_date, v.n, i, CASE WHEN i <= 6 THEN (ARRAY['BAC','BJ','ROU','SIC','BAC','POK'])[i] ELSE (ARRAY['BAC','BAC','BAC','BJ','BAC','BAC','ROU','BAC','BAC','BAC','BJ','BAC','SIC','BAC','BAC','BAC','POK','BAC','BAC','BAC','BJ','BAC','ROU','BAC','BAC'])[1 + (i - 7) % 25] END AS game
                          FROM resort.property p JOIN (VALUES ('ICN', 130), ('SEL', 80), ('PUS', 36), ('CJU', 30)) b(property_code, base) USING (property_code)
                          CROSS JOIN LATERAL (SELECT GREATEST(5, round(b.base * :sf))::int AS n) v CROSS JOIN LATERAL generate_series(1, v.n) i) y) x) z
 ORDER BY (SELECT sort_order FROM resort.property q WHERE q.property_code = z.property_code), i;
-- 칩스보유총액 = 테이블 기준보유액의 세 배
UPDATE resort.property p SET chip_stock = 3 * (SELECT sum(standard_float) FROM casino.gaming_table t WHERE t.property_code = p.property_code);

INSERT INTO casino.gaming_machine (property_code, machine_no, game_code, manufacturer, model_name, serial_no, denomination, theo_payout_rate, sas_address, floor_x, floor_y, installed_date, inspection_valid_until)
SELECT x.property_code, 'M' || lpad(i::text, 3, '0'), game, (ARRAY['오리온게이밍','스타릴테크','노바아케이드','한빛게임즈'])[1 + k % 4],
       CASE game WHEN 'SLOT' THEN (ARRAY['드래곤 폭포','황금 연못','별빛 사냥','행운의 돛'])[1 + k % 4] WHEN 'VID' THEN (ARRAY['비디오 포커 5X','키노 스타'])[1 + k % 2] ELSE (ARRAY['전자 바카라 8석','전자 룰렛 6석'])[1 + k % 2] END,
       'SN' || x.property_code || lpad((k * 7919 % 1000000)::text, 6, '0'), (ARRAY[10,50,100,500])[1 + k % 4], CASE game WHEN 'SLOT' THEN 91.0 + (k * 37 % 35) / 10.0 WHEN 'VID' THEN 93.0 + (k * 31 % 25) / 10.0 ELSE 95.5 + (k * 29 % 10) / 10.0 END,
       1 + (i - 1) % 127, 6 + ((i - 1) % mcols) * 6, base_y + ((i - 1) / mcols) * 8, installed, installed + interval '3 years' * (1 + (sim.as_of() - installed) / 1096)
  FROM (SELECT p.property_code, i, p.sort_order * 1000 + i AS k, v.n, (ARRAY['SLOT','VID','SLOT','ETG','SLOT','SLOT','VID','SLOT','ETG','SLOT'])[1 + (i - 1) % 10] AS game,
               t.cols AS mcols, t.base_y, GREATEST(p.opened_date, DATE '2016-02-01' + ((p.sort_order * 1000 + i) * 97 % 3200)::int) AS installed
          FROM resort.property p JOIN (VALUES ('ICN', 160), ('SEL', 90), ('PUS', 50), ('CJU', 40)) b(property_code, base) USING (property_code)
          CROSS JOIN LATERAL (SELECT GREATEST(6, round(b.base * :sf))::int AS n) v
          CROSS JOIN LATERAL (SELECT GREATEST(8, (max(floor_x) + 4) / 6)::int AS cols, max(floor_y) + 14 AS base_y FROM casino.gaming_table g WHERE g.property_code = p.property_code) t
          CROSS JOIN LATERAL generate_series(1, v.n) i) x ORDER BY k;
INSERT INTO tito.kiosk (property_code, kiosk_no, max_payout, floor_x, floor_y)
SELECT p.property_code, 'K' || lpad(i::text, 2, '0'), 1000000, 6 + (i - 1) * 8, (SELECT max(floor_y) + 9 FROM casino.gaming_machine m WHERE m.property_code = p.property_code)
  FROM resort.property p CROSS JOIN LATERAL generate_series(1, GREATEST(1, round(CASE p.property_code WHEN 'ICN' THEN 8 WHEN 'SEL' THEN 5 ELSE 3 END * :sf))::int) i ORDER BY p.sort_order, i;

-- ============================================================================
-- 6. 객실과 요금
-- ============================================================================
INSERT INTO hotel.room_type (room_type_id, property_code, type_code, type_name, room_area, max_guests, bed_type, view_name, base_rate, description, sort_order) VALUES
(1,'ICN','DLX','디럭스',46.0,3,'킹 1개 또는 트윈','정원',290000,'정원이 보이는 기본 객실입니다. 욕조와 샤워 부스가 따로 있습니다.',1),(2,'ICN','PRM','프리미엄 디럭스',54.0,3,'킹 1개','공항 활주로',380000,'높은 층에서 활주로와 바다를 함께 봅니다. 라운지 운해 음료가 들어 있습니다.',2),
(3,'ICN','STE','클라우드 스위트',92.0,4,'킹 1개와 소파베드','바다',820000,'거실이 나뉜 스위트입니다. 스파 이용권 두 장이 들어 있습니다.',3),(4,'ICN','PVL','풀 빌라',210.0,6,'킹 2개','전용 수영장',2600000,'수영장이 딸린 독채입니다. 버틀러가 도와 드립니다.',4),
(5,'PUS','CTY','시티 디럭스',38.0,2,'퀸 1개 또는 트윈','해운대 시내',230000,'시내 쪽 기본 객실입니다. 해변까지 걸어서 2분입니다.',1),(6,'PUS','OCN','오션 디럭스',40.0,3,'킹 1개 또는 트윈','해운대 바다',340000,'발코니에서 해운대 바다가 바로 보입니다.',2),
(7,'PUS','FAM','패밀리 오션',62.0,5,'킹 1개와 이층침대','해운대 바다',460000,'아이와 묵기 좋은 넓은 객실입니다. 이층침대와 놀이 매트가 있습니다.',3),(8,'PUS','RYL','로열 스위트',128.0,4,'킹 1개','해운대 바다',1500000,'가장 높은 층의 스위트입니다. 조식과 노천 온천이 들어 있습니다.',4);
INSERT INTO hotel.room (property_code, room_type_id, room_no, floor_no)
SELECT property_code, room_type_id, (floor_no * 100 + slot)::text, floor_no
  FROM (SELECT x.*, 5 + ((seq - 1) / per_floor)::int AS floor_no, 1 + ((seq - 1) % per_floor)::int AS slot
          FROM (SELECT t.property_code, t.room_type_id, row_number() OVER (PARTITION BY t.property_code ORDER BY t.sort_order, i) AS seq, GREATEST(10, ceil(sum(1) OVER (PARTITION BY t.property_code) / 14.0))::int AS per_floor
                  FROM hotel.room_type t JOIN (VALUES (1,440),(2,184),(3,66),(4,10),(5,270),(6,170),(7,75),(8,15)) b(room_type_id, base) USING (room_type_id)
                  CROSS JOIN LATERAL generate_series(1, GREATEST(3, round(b.base * :sf))::int) i) x) y ORDER BY property_code, room_type_id, floor_no, slot;
INSERT INTO hotel.rate_calendar (room_type_id, stay_date, rate_amount) SELECT t.room_type_id, c.calendar_date, round(t.base_rate * (0.62 + 0.38 * c.demand_index * c.demand_index), -3) FROM hotel.room_type t CROSS JOIN common.calendar c;

-- ============================================================================
-- 7. 부서, 직원, 사용자. 준법·전산·구매·인사는 인천 소속이지만 모든 사업장을 맡는다
-- ============================================================================
CREATE TEMP TABLE staffing (property_code text, dept text, seg text, title text, base int, least_cnt int, role_code text, wide boolean, casino boolean, ord int);
INSERT INTO staffing VALUES
('ICN','경영기획실','04','임원',8,3,'EXECUTIVE',true,false,1),('ICN','카지노운영팀','01','카지노 총괄',6,3,'CASINO_MANAGER',false,true,2),('ICN','테이블영업팀','01','피트매니저',64,5,'PIT',false,true,3),('ICN','테이블영업팀','01','딜러',520,24,NULL,false,true,40),
('ICN','머신영업팀','01','머신담당',82,5,NULL,false,true,41),('ICN','출납환전팀','01','출납원',110,7,'CAGE',false,true,5),('ICN','출납환전팀','01','계산원',46,6,'COUNT',false,true,4),('ICN','서베일런스팀','01','관제요원',48,6,'SURVEILLANCE',false,true,12),
('ICN','안전관리팀','01','안전요원',120,7,NULL,false,true,42),('ICN','고객관리팀','01','입장관리',44,5,'ENTRY',false,true,6),('ICN','고객관리팀','01','호스트',40,4,'HOST',false,true,7),('ICN','객실팀','02','프런트',120,7,'FRONT',false,false,8),('ICN','객실팀','02','야간감사',8,3,'NIGHT_AUDIT',false,false,9),
('ICN','객실팀','02','하우스키핑',200,9,NULL,false,false,43),('ICN','식음팀','03','서비스',180,8,NULL,false,false,44),('ICN','식음팀','03','조리사',156,8,NULL,false,false,45),('ICN','부대시설팀','03','시설운영',136,5,NULL,false,false,46),
('ICN','인사팀','04','인사담당',14,3,'HR',true,false,10),('ICN','구매팀','04','구매담당',14,3,'PURCHASE',true,false,11),('ICN','준법감시팀','04','준법담당',12,3,'COMPLIANCE',true,false,13),('ICN','정보시스템팀','04','전산운영',18,3,'IT_OPS',true,false,14),('ICN','경영지원팀','04','사무',70,4,NULL,false,false,47),
('SEL','카지노운영팀','01','카지노 총괄',4,2,'CASINO_MANAGER',false,true,15),('SEL','테이블영업팀','01','피트매니저',46,4,'PIT',false,true,16),('SEL','테이블영업팀','01','딜러',340,16,NULL,false,true,50),('SEL','출납환전팀','01','출납원',73,5,'CAGE',false,true,17),('SEL','출납환전팀','01','계산원',37,5,'COUNT',false,true,18),
('SEL','서베일런스팀','01','관제요원',30,4,'SURVEILLANCE',false,true,19),('SEL','고객관리팀','01','입장관리',28,4,'ENTRY',false,true,20),('SEL','고객관리팀','01','호스트',24,3,'HOST',false,true,21),('SEL','머신영업팀','01','머신담당',46,4,NULL,false,true,51),('SEL','안전관리팀','01','안전요원',64,5,NULL,false,true,52),
('PUS','카지노운영팀','01','카지노 총괄',4,2,'CASINO_MANAGER',false,true,22),('PUS','테이블영업팀','01','피트매니저',28,4,'PIT',false,true,23),('PUS','테이블영업팀','01','딜러',156,10,NULL,false,true,53),('PUS','출납환전팀','01','출납원',46,5,'CAGE',false,true,24),('PUS','출납환전팀','01','계산원',28,5,'COUNT',false,true,25),
('PUS','서베일런스팀','01','관제요원',24,4,'SURVEILLANCE',false,true,26),('PUS','고객관리팀','01','입장관리',16,3,'ENTRY',false,true,27),('PUS','고객관리팀','01','호스트',14,3,'HOST',false,true,28),('PUS','머신영업팀','01','머신담당',28,3,NULL,false,true,54),('PUS','안전관리팀','01','안전요원',36,4,NULL,false,true,55),
('PUS','객실팀','02','프런트',82,6,'FRONT',false,false,29),('PUS','객실팀','02','야간감사',6,2,'NIGHT_AUDIT',false,false,30),('PUS','객실팀','02','하우스키핑',128,7,NULL,false,false,56),('PUS','식음팀','03','서비스',119,6,NULL,false,false,57),('PUS','식음팀','03','조리사',101,6,NULL,false,false,58),('PUS','경영지원팀','04','사무',50,3,NULL,false,false,59),
('CJU','카지노운영팀','01','카지노 총괄',3,2,'CASINO_MANAGER',false,true,31),('CJU','테이블영업팀','01','피트매니저',23,4,'PIT',false,true,32),('CJU','테이블영업팀','01','딜러',128,10,NULL,false,true,60),('CJU','출납환전팀','01','출납원',37,5,'CAGE',false,true,33),('CJU','출납환전팀','01','계산원',18,5,'COUNT',false,true,34),
('CJU','서베일런스팀','01','관제요원',18,4,'SURVEILLANCE',false,true,35),('CJU','고객관리팀','01','입장관리',14,3,'ENTRY',false,true,36),('CJU','고객관리팀','01','호스트',10,3,'HOST',false,true,37),('CJU','머신영업팀','01','머신담당',23,3,NULL,false,true,61),('CJU','안전관리팀','01','안전요원',28,4,NULL,false,true,62),('CJU','경영지원팀','04','사무',24,2,NULL,false,false,63);
INSERT INTO hr.department (property_code, department_name, segment_code) SELECT property_code, dept, min(seg) FROM staffing GROUP BY 1, 2 ORDER BY min(ord);
INSERT INTO hr.employee (employee_id, employee_no, employee_name, department_id, property_code, job_title, grade_name, employment_type, hired_date, left_date, base_salary, casino_staff_yn, employee_status)
SELECT id, 'E' || lpad(id::text, 5, '0'), sim.kname(id, CASE WHEN sim.u(id, 1) < 0.46 THEN 'F' ELSE 'M' END), department_id, property_code, title, grade, CASE WHEN contract THEN '02' ELSE '01' END, hired, leaves,
       round((CASE grade WHEN '임원' THEN 11000000 + 5000000 * u WHEN '팀장' THEN 6800000 + 1500000 * u WHEN '과장' THEN 4800000 + 1400000 * u WHEN '대리' THEN 3700000 + 900000 * u WHEN '주임' THEN 2950000 + 650000 * u ELSE CASE WHEN contract THEN 2170000 + 230000 * u ELSE 2480000 + 420000 * u END END)::numeric, -4),
       CASE WHEN casino THEN 'Y' ELSE 'N' END, CASE WHEN leaves IS NULL THEN '01' ELSE '03' END
  FROM (SELECT z.*, grade = '사원' AND sim.u(id, 3) < 0.30 AS contract, sim.u(id, 4) AS u,
               -- 큰 부서의 마지막 사원 일부는 기간 안에 그만뒀다
               CASE WHEN grade = '사원' AND n >= 20 AND k > n * 0.95 THEN sim.as_of() - 30 - floor(sim.u(id, 6) * 500)::int END AS leaves,
               LEAST(DATE '2024-12-01' - floor(sim.u(id, 5) * 3600)::int, DATE '2024-12-01') AS hired
          FROM (SELECT row_number() OVER (ORDER BY s.ord, k) AS id, d.department_id, s.*, k, n,
                       CASE WHEN s.title = '임원' THEN '임원' WHEN s.title = '카지노 총괄' THEN '팀장' WHEN s.title = '피트매니저' THEN '과장' WHEN k <= n * 0.06 + 0.5 THEN '과장' WHEN k <= n * 0.25 + 1 THEN '대리' WHEN k <= n * 0.52 + 1 THEN '주임' ELSE '사원' END AS grade
                  FROM staffing s JOIN hr.department d ON d.property_code = s.property_code AND d.department_name = s.dept
                  CROSS JOIN LATERAL (SELECT GREATEST(s.least_cnt, round(s.base * :sf))::int AS n) c CROSS JOIN LATERAL generate_series(1, c.n) k) z) w ORDER BY id;
INSERT INTO common.app_user (user_id, user_name, dept_name, role_code, user_status) VALUES
('SYSTEM','시스템',NULL,'SYSTEM','01'),('NIGHT_AUDIT','야간감사 자동처리',NULL,'SYSTEM','01'),('KIOSK','무인교환기',NULL,'SYSTEM','01'),('CUSTOMER_SELF','고객 본인(홈페이지)',NULL,'SYSTEM','01');
INSERT INTO common.app_user (user_id, employee_id, user_name, dept_name, role_code, property_code, email, user_status)
SELECT 'U' || lpad(e.employee_id::text, 5, '0'), e.employee_id, e.employee_name, d.department_name, s.role_code, CASE WHEN s.wide THEN NULL ELSE e.property_code END, lower(e.employee_no) || '@cloudbro-resort.example', '01'
  FROM hr.employee e JOIN hr.department d USING (department_id) JOIN staffing s ON s.property_code = e.property_code AND s.dept = d.department_name AND s.title = e.job_title
 WHERE s.role_code IS NOT NULL AND e.employee_status = '01' ORDER BY e.employee_id;

-- 역할·사업장별 담당자 목록. 데이터 생성과 영업 시뮬레이터가 번호로 한 사람을 고른다
CREATE TABLE IF NOT EXISTS sim.staff_pool (role_code text, property_code char(3), users text[], PRIMARY KEY (role_code, property_code));
TRUNCATE sim.staff_pool;
INSERT INTO sim.staff_pool SELECT u.role_code, p.property_code, array_agg(u.user_id ORDER BY u.user_id)
  FROM common.app_user u JOIN resort.property p ON u.property_code IS NULL OR u.property_code = p.property_code WHERE u.role_code <> 'SYSTEM' GROUP BY 1, 2;
CREATE OR REPLACE FUNCTION sim.nth(users text[], k bigint, shift integer DEFAULT 0) RETURNS text LANGUAGE sql IMMUTABLE PARALLEL SAFE AS
$$ SELECT users[1 + ((k % cardinality(users)) + shift) % cardinality(users)] $$;
CREATE OR REPLACE FUNCTION sim.staff(p_role text, p_property text, p_k bigint, p_shift integer DEFAULT 0) RETURNS text LANGUAGE sql STABLE PARALLEL SAFE AS
$$ SELECT sim.nth(users, p_k, p_shift) FROM sim.staff_pool WHERE role_code = p_role AND property_code = p_property $$;
COMMENT ON FUNCTION sim.staff(text, text, bigint, integer) IS '번호 k 로 담당자를 고른다. shift 를 달리하면 다른 사람이 나온다. 행이 많으면 sim.staff_pool 을 조인하고 sim.nth 를 쓴다';

-- ============================================================================
-- 8. 단가관리: 품목, 공급사, 메뉴, 레시피
-- ============================================================================
INSERT INTO pricing.supplier (supplier_id, supplier_name, business_no, payment_days)
SELECT i, '㈜' || n, '000-**-***' || lpad(i::text, 2, '0'), (ARRAY[30,45,60])[1 + i % 3] FROM unnest(ARRAY['한결푸드','바다담은수산','대지축산유통','초록농산','남양베버리지','와인브릿지','클린어메니티','포근린넨','에이스게이밍서플라이','정밀칩스산업','유니폼공방','세이프기어','빛나전기','청정공조','그린세제','제일종합상사']) WITH ORDINALITY t(n, i);
CREATE TABLE gen.item_src AS
SELECT ord::int AS item_id, split_part(x, ':', 1) AS item_name, split_part(x, ':', 2) AS cat, split_part(x, ':', 3) AS unit_name, split_part(x, ':', 4)::numeric AS base_price
  FROM string_to_table('한우 등심 1++:01:kg:118000,호주산 안심:01:kg:46000,돈육 삼겹:01:kg:19500,닭 정육:01:kg:9800,활전복 대:01:kg:52000,랍스터:01:kg:48000,노르웨이 연어:01:kg:27500,참치 뱃살:01:kg:96000,새우 16-20:01:kg:21000,관자:01:kg:34000,건해삼:01:kg:310000,쌀 이천:01:kg:3900,밀가루 강력분:01:kg:1700,생면:01:kg:4200,계란:01:판:7600,우유:01:L:2600,버터:01:kg:14500,모차렐라:01:kg:12800,올리브유:01:L:15400,대파:01:kg:3100,양파:01:kg:1900,마늘:01:kg:8400,로메인:01:kg:6700,토마토:01:kg:5200,망고:01:kg:11800,딸기:01:kg:16500,간장:01:L:4800,굴소스:01:L:9300,원두 하우스블렌드:02:kg:26000,녹차잎:02:kg:48000,탄산수:02:병:900,생수 500ml:02:병:320,하우스와인 레드:02:병:17500,샴페인 브뤼:02:병:62000,위스키 12년:02:병:58000,병맥주:02:병:1650,샴푸 리필:03:L:7900,바디워시 리필:03:L:8100,칫솔세트:03:개:420,슬리퍼:03:켤레:780,캡슐커피:03:개:540,화장지:03:롤:610,객실 타월:04:장:8900,배스로브:04:벌:34000,침대시트 킹:04:장:29500,베개커버:04:장:5800,플레잉카드 바카라용:05:덱:2350,플레잉카드 블랙잭용:05:덱:2250,다이스 19mm:05:세트:14800,룰렛볼:05:개:9600,칩스 RFID:05:개:4900,TITO 감열지:05:롤:6300,테이블 레이아웃:05:장:285000,딜러 유니폼:06:벌:146000,조리복:06:벌:62000,안전화:06:켤레:71000,LED 전구:07:개:4300,공조필터:07:개:38000,세탁세제:07:kg:5400,냉매:07:kg:27000', ',') WITH ORDINALITY t(x, ord);
INSERT INTO pricing.item (item_id, item_code, item_name, category_code, unit_name) SELECT item_id, 'P' || cat || lpad(item_id::text, 4, '0'), item_name, cat, unit_name FROM gen.item_src;
CREATE TABLE gen.menu_src AS
SELECT ord::int AS menu_id, split_part(x, ':', 1)::int AS facility_id, split_part(x, ':', 2) AS menu_name, split_part(x, ':', 3)::numeric AS price, split_part(x, ':', 4)::int AS weight, split_part(x, ':', 5) AS recipe
  FROM string_to_table('1:디너 뷔페 1인:145000:6:2=0.25 6=0.35 9=0.2 7=0.15 12=0.1 25=0.15 15=0.05;1:런치 뷔페 1인:98000:4:3=0.2 9=0.15 7=0.1 12=0.1 24=0.1;2:건해삼 전복찜:138000:3:11=0.06 5=0.25 28=0.03 20=0.05;2:북경오리 반마리:92000:4:4=0.9 13=0.15 20=0.1 27=0.03;2:새우 볶음밥:32000:3:9=0.12 12=0.2 15=0.07 20=0.03;3:모둠 사시미:128000:5:8=0.12 7=0.18 10=0.12;3:한우 스키야키:115000:5:1=0.28 20=0.1 27=0.05 15=0.07;4:애프터눈티 2인:88000:4:30=0.02 17=0.08 26=0.2 13=0.12;4:아메리카노:14000:2:29=0.02;4:샴페인 보틀:210000:4:34=1;11:라운지 우육면:24000:1:2=0.12 14=0.18 20=0.03;12:디너 뷔페 1인:128000:5:2=0.2 6=0.3 9=0.2 7=0.12 12=0.1;12:조식 뷔페 1인:58000:5:15=0.1 16=0.2 13=0.08 24=0.08 3=0.08;13:한우 등심구이 200g:98000:5:1=0.2 22=0.02 23=0.05;13:전복 돌솥밥:38000:3:5=0.12 12=0.15;13:갈비탕:29000:2:2=0.25 12=0.12 20=0.03;14:하우스와인 글라스:19000:4:33=0.2;14:마르게리타 피자:32000:6:13=0.2 18=0.15 24=0.15 19=0.02;18:전복 라면:26000:5:5=0.1 14=0.15 15=0.03;18:위스키 온더락:27000:5:35=0.07', ';') WITH ORDINALITY t(x, ord);
INSERT INTO pricing.menu (menu_id, facility_id, menu_name, sale_price, sales_weight) SELECT menu_id, facility_id, menu_name, price, weight FROM gen.menu_src;
INSERT INTO pricing.recipe_line SELECT menu_id, split_part(r, '=', 1)::int, split_part(r, '=', 2)::numeric FROM gen.menu_src, string_to_table(recipe, ' ') r;

-- ============================================================================
-- 9. 서베일런스: 카메라와 감시 대상
--    테이블마다 고정 카메라 한 대, 테이블 6대마다 회전 카메라 한 대, 머신 4대마다 한 대. 부산의 마지막 테이블은 일부러 비워 사각지대 점검에 걸리게 한다
-- ============================================================================
INSERT INTO surveillance.camera (property_code, camera_no, scene_code, camera_type, location_name, floor_x, floor_y, retention_days, installed_date)
SELECT property_code, property_code || '-' || lpad(row_number() OVER (PARTITION BY property_code ORDER BY ord, i)::text, 4, '0'), scene, ctype, loc, x, y, 30, opened_date
  FROM (SELECT t.property_code, 1 AS ord, t.table_id AS i, '03' AS scene, '01' AS ctype, t.table_no || ' 테이블 위' AS loc, t.floor_x + 2 AS x, t.floor_y - 3 AS y FROM casino.gaming_table t
         WHERE t.table_id <> (SELECT max(table_id) FROM casino.gaming_table WHERE property_code = 'PUS')
        UNION ALL
        SELECT property_code, 2, g, '03', '02', '플로어 ' || (g + 1) || '구역 회전 카메라', avg(floor_x)::int + 3, max(floor_y) + 4 FROM (SELECT t.*, ((row_number() OVER (PARTITION BY property_code ORDER BY table_id) - 1) / 6)::int AS g FROM casino.gaming_table t) q GROUP BY property_code, g
        UNION ALL
        SELECT property_code, 3, g, '03', '03', '머신 ' || (g * 4 + 1) || '번~' || (g * 4 + 4) || '번 위', avg(floor_x)::int, min(floor_y) - 3 FROM (SELECT m.*, ((row_number() OVER (PARTITION BY property_code ORDER BY machine_id) - 1) / 4)::int AS g FROM casino.gaming_machine m) q GROUP BY property_code, g
        UNION ALL
        SELECT p.property_code, 4, i, v.scene, v.ctype, v.loc || ' ' || i, CASE WHEN v.scene IN ('01','02','04') THEN v.x + (i - 1) * 4 END, CASE WHEN v.scene IN ('01','02','04') THEN v.y END
          FROM resort.property p CROSS JOIN LATERAL (SELECT max(floor_x) + 8 AS w FROM casino.gaming_table g WHERE g.property_code = p.property_code) f
          CROSS JOIN LATERAL (VALUES ('01','01','카지노 입구',2,2,8.0,f.w / 2),('02','01','케이지 창구',4,3,12.0,2),('04','03','카운트룸',0,3,3.0,f.w - 14),('05','01','호텔 공용부',0,4,60.0,0),('06','01','직원 통제구역',0,2,10.0,0)) v(scene, ctype, loc, y, least_cnt, base, x)
          CROSS JOIN LATERAL generate_series(1, CASE v.scene WHEN '04' THEN 3 ELSE GREATEST(v.least_cnt, round(v.base * :sf))::int END) i
         WHERE v.scene <> '05' OR p.hotel_yn = 'Y') c JOIN resort.property USING (property_code) ORDER BY sort_order, ord, i;
INSERT INTO surveillance.camera_target (camera_id, table_id, primary_yn) SELECT c.camera_id, t.table_id, 'Y' FROM surveillance.camera c JOIN casino.gaming_table t ON t.property_code = c.property_code AND c.location_name = t.table_no || ' 테이블 위';
INSERT INTO surveillance.camera_target (camera_id, table_id, primary_yn)
SELECT c.camera_id, q.table_id, 'N' FROM (SELECT t.*, ((row_number() OVER (PARTITION BY property_code ORDER BY table_id) - 1) / 6)::int AS g, max(table_id) OVER () AS last_id FROM casino.gaming_table t) q
  JOIN surveillance.camera c ON c.property_code = q.property_code AND c.location_name = '플로어 ' || (q.g + 1) || '구역 회전 카메라' WHERE q.table_id <> (SELECT max(table_id) FROM casino.gaming_table WHERE property_code = 'PUS');
INSERT INTO surveillance.camera_target (camera_id, machine_id, primary_yn)
SELECT c.camera_id, q.machine_id, 'Y' FROM (SELECT m.*, ((row_number() OVER (PARTITION BY property_code ORDER BY machine_id) - 1) / 4)::int AS g FROM casino.gaming_machine m) q
  JOIN surveillance.camera c ON c.property_code = q.property_code AND c.location_name = '머신 ' || (q.g * 4 + 1) || '번~' || (q.g * 4 + 4) || '번 위';

-- ============================================================================
-- 10. 외부 연동
-- ============================================================================
INSERT INTO integration.partner VALUES
('SLOTHOST','머신 관제 게이트웨이','02','머신영업팀','머신을 폴링해 미터와 상태 변화를 모으는 사내 설비'),('KOFIU','금융정보분석원','01','준법감시팀','고액현금거래보고와 의심거래보고를 받는 기관'),('MCST','문화체육관광부','01','카지노운영팀','인천·서울·부산 카지노 감독기관'),('JEJU','제주특별자치도','01','카지노운영팀','제주 카지노 감독기관'),
('FXBANK','환율 고시 은행','03','출납환전팀','매매기준율 고시'),('CARDVAN','카드 매입사','03','객실팀','호텔과 부대업장 카드 매입'),('OTA','온라인여행사 채널매니저','04','객실팀','예약 수신과 요금·재고 송신');
INSERT INTO integration.interface (interface_code, partner_code, interface_name, direction, trigger_type, legal_basis, endpoint_path, timeout_ms, max_attempts, retry_minutes) VALUES
('SLOT-METER','SLOTHOST','머신 미터 수신','02','02','관광진흥법 시행규칙 제29조(전산시설)','/slot/meters',5000,5,5),('SLOT-EVENT','SLOTHOST','머신 상태 변화 수신','02','01',NULL,'/slot/events',3000,3,1),
('FIU-CTR','KOFIU','고액현금거래보고','01','01','특정금융정보법 제4조의2','/fiu/ctr',8000,5,10),('FIU-STR','KOFIU','의심거래보고','01','01','특정금융정보법 제4조','/fiu/str',8000,5,10),
('REG-MONTHLY','MCST','카지노 월별 영업보고','01','03','카지노업 영업준칙 제37조','/regulator/monthly',8000,5,30),('REG-JEJU','JEJU','제주 카지노 월별 영업보고','01','03','제주특별자치도 카지노업 관리 및 감독에 관한 조례','/regulator/monthly',8000,5,30),
('FX-RATE','FXBANK','고시환율 수신','02','02',NULL,'/fx/rates',5000,5,5),('CARD-CAPTURE','CARDVAN','카드 매입 요청','01','02',NULL,'/card/capture',8000,5,10),
('OTA-BOOKING','OTA','예약 수신','02','01',NULL,'/ota/bookings',5000,3,2),('OTA-INVENTORY','OTA','요금·재고 송신','01','02',NULL,'/ota/inventory',5000,5,5);

-- ============================================================================
-- 11. 계정과목
-- ============================================================================
INSERT INTO accounting.gl_account (account_code, account_name, account_type) VALUES
('1010','케이지현금','01'),('1015','호텔·부대업장현금','01'),('1020','외화현금','01'),('1030','보통예금','01'),('1110','크레딧채권','01'),('1120','투숙객미수금','01'),('1130','카드미수금','01'),
('2010','칩스부채','02'),('2020','티켓부채','02'),('2030','미지급당첨금','02'),('2040','부가세예수금','02'),('2050','포인트부채','02'),('2060','미지급관광진흥개발기금','02'),('2070','미지급개별소비세','02'),('2080','급여예수금','02'),
('4010','테이블매출','04'),('4020','머신매출','04'),('4030','객실매출','04'),('4040','식음매출','04'),('4050','부대시설매출','04'),('4090','기타숙박수입','04'),('4900','잡이익','04'),('4910','외환차익','04'),
('5010','관광진흥개발기금','05'),('5020','개별소비세','05'),('5030','급여','05'),('5050','콤프비용','05'),('5060','포인트비용','05'),('5070','카드수수료','05'),('5900','시재과부족','05');

-- ============================================================================
-- 12. DW 차원
-- ============================================================================
INSERT INTO dw.dim_date SELECT calendar_date, extract(year FROM calendar_date), extract(quarter FROM calendar_date), date_trunc('month', calendar_date)::date, (ARRAY['월','화','수','목','금','토','일'])[weekday_no], CASE WHEN holiday_name IS NULL THEN 'N' ELSE 'Y' END, common.fn_code_name('SEASON', season_code) FROM common.calendar;
INSERT INTO dw.dim_property SELECT p.property_code, p.property_name, p.short_name, c.company_name, common.fn_code_name('PROPERTY_TYPE', p.property_type), p.sort_order FROM resort.property p JOIN resort.company c USING (company_code);
INSERT INTO dw.dim_game SELECT game_code, game_name, common.fn_code_name('GAME_CLASS', game_class), expected_hold FROM casino.game;

-- ============================================================================
-- 13. 고객 사이트 글
-- ============================================================================
INSERT INTO digital.notice (title, body, published_date, pinned_yn) VALUES
('카지노는 외국인과 해외이주자만 들어갈 수 있습니다','관광진흥법에 따라 대한민국 국민은 카지노에 들어갈 수 없습니다. 외국에서 영주권을 받은 해외이주자는 여권과 영주권 증명을 함께 보여 주세요. 19세 미만은 국적과 관계없이 들어갈 수 없습니다.','2026-01-05','Y'),
('설 연휴 객실 예약 안내','2027년 2월 5일부터 12일까지는 예약이 많습니다. 이 기간의 무료 취소는 도착 하루 전까지 할 수 있습니다.','2026-12-15','Y'),
('인천 스파 물안개 정기 점검','2027년 1월 12일 하루 쉽니다. 투숙객께는 라운지 운해 이용권을 드립니다.','2026-12-18','N'),
('부산 뷔페 해무 조식 시간이 바뀝니다','2026년 12월부터 조식은 오전 7시에 시작합니다.','2026-11-26','N'),
('멤버십 포인트로 식사하기','모은 포인트는 1포인트에 1원으로 식음업장에서 쓸 수 있습니다.','2026-10-08','N'),
('고정형 영상정보처리기기 운영·관리 방침','시설 안전과 범죄 예방, 카지노 영업준칙 이행을 위해 영상정보처리기기를 운영합니다. 촬영한 영상은 30일 동안 보관하고 지체 없이 파기합니다. 본인이 나온 영상은 열람을 신청할 수 있으며 10일 안에 답해 드립니다.','2026-09-11','N'),
('카지노 출입제한을 신청할 수 있습니다','본인이나 가족이 신청하면 정한 기간 동안 모든 사업장에 들어갈 수 없습니다. 고객 관리 데스크나 1:1 문의로 알려 주세요.','2026-06-01','N');
INSERT INTO digital.faq (faq_category, question, answer, sort_order) VALUES
('01','예약을 취소하면 수수료가 있나요?','도착 하루 전까지는 수수료 없이 취소할 수 있습니다. 그 뒤에 취소하거나 오지 않으시면 첫날 객실료의 50%를 받습니다.',1),
('01','체크인과 체크아웃은 몇 시인가요?','체크인은 오후 3시, 체크아웃은 오전 11시입니다.',2),
('01','표시된 요금에 세금이 들어 있나요?','객실 요금은 부가가치세 10%를 더한 금액으로 보여 드립니다.',3),
('01','아이와 함께 묵을 수 있나요?','객실마다 최대 인원이 정해져 있습니다. 부산의 패밀리 오션은 다섯 명까지 묵을 수 있습니다.',4),
('02','멤버십 등급은 어떻게 정해지나요?','지난 12개월 동안 쌓은 포인트로 정합니다. 등급이 오르면 객실 할인율이 커집니다.',5),
('02','포인트는 어디에 쓰나요?','식음업장에서 1포인트를 1원으로 쓸 수 있습니다. 직원에게 회원번호를 알려 주세요.',6),
('03','대한민국 국민도 카지노에 들어갈 수 있나요?','들어갈 수 없습니다. 외국 영주권이 있는 해외이주자만 여권과 영주권 증명을 보여 주고 들어갈 수 있습니다.',7),
('03','무엇을 가져가야 하나요?','여권을 가져오세요. 외국인등록증도 됩니다. 신분을 확인하지 못하면 들어갈 수 없습니다.',8),
('03','얼마부터 고객확인을 하나요?','칩스를 300만원 이상 거래하거나 1만달러 이상 환전하면 신분증으로 고객확인을 합니다. 하루에 낸 현금이나 받은 현금이 1천만원 이상이면 법에 따라 금융정보분석원에 보고합니다.',9),
('03','도박을 조절하기 어려워요.','출입제한을 신청하면 정한 기간 동안 들어갈 수 없습니다. 한국도박문제예방치유원 상담전화 1336에서 24시간 상담받을 수 있습니다.',10),
('04','내 개인정보를 확인하거나 지울 수 있나요?','1:1 문의에서 개인정보를 골라 신청해 주세요. 법에서 보관하도록 정한 거래 기록은 그 기간이 지난 뒤 지웁니다.',11),
('04','CCTV 영상을 볼 수 있나요?','본인이 나온 영상은 신청할 수 있습니다. 다른 사람은 가리고 보여 드리며, 10일 안에 답해 드립니다.',12);

DO $$ DECLARE r record; BEGIN
    FOR r IN SELECT format('%I.%I', table_schema, table_name) AS t FROM information_schema.tables WHERE table_type = 'BASE TABLE' AND table_schema IN ('common','resort','customer','casino','hotel','hr','pricing','surveillance','integration','tito','accounting','dw','sim')
              AND table_name IN ('code','calendar','property','facility','gaming_table','gaming_machine','room','room_type','rate_calendar','employee','app_user','camera','camera_target','staff_pool','item','menu','recipe_line','country','game') LOOP EXECUTE 'ANALYZE ' || r.t; END LOOP;
END $$;
\echo '04_reference_data 완료'

-- ============================================================================
--  casino : 복합리조트 업무 테스트용 데모 데이터베이스
--  01. 스키마 / 테이블 / 기본키 / COMMENT
--  (자동 생성: casino gen ddl — 수정은 crates/casino-model 에서)
--  대상: PostgreSQL 16 이상
-- ============================================================================
\set ON_ERROR_STOP on
SET client_min_messages = warning;
SET timezone TO 'Asia/Seoul';


-- ---- 스키마 ----------------------------------------------------------------
CREATE SCHEMA IF NOT EXISTS common;
COMMENT ON SCHEMA common IS '공통 - 공통코드, 국가·통화, 영업달력, 시스템 사용자, 영업일, 업무 기준값, 배치이력';
CREATE SCHEMA IF NOT EXISTS resort;
COMMENT ON SCHEMA resort IS '복합리조트 - IR(복합리조트) 법인·사업장·부대업장, 인허가, 부대업장 매출, 경영목표';
CREATE SCHEMA IF NOT EXISTS customer;
COMMENT ON SCHEMA customer IS '고객 - 카지노와 호텔이 함께 쓰는 고객, 신분증, 동의, 멤버십·포인트·콤프, 출입제한';
CREATE SCHEMA IF NOT EXISTS casino;
COMMENT ON SCHEMA casino IS '카지노운영 - CMS. 입장, 테이블·머신, 게임기록, 칩스전표, 계수, 테이블·머신·카지노 일마감, 마감 차이';
CREATE SCHEMA IF NOT EXISTS cage;
COMMENT ON SCHEMA cage IS '케이지 - 환전, 칩스 교환, 크레딧, 현금·칩스 시재 마감';
CREATE SCHEMA IF NOT EXISTS tito;
COMMENT ON SCHEMA tito IS '티켓 - TITO. 머신 티켓의 발권과 회수, 무인 교환기';
CREATE SCHEMA IF NOT EXISTS hotel;
COMMENT ON SCHEMA hotel IS '호텔 - PMS. 객실·요금·예약·투숙·고객계정, 객실정비, 야간감사(영업일 마감)';
CREATE SCHEMA IF NOT EXISTS pricing;
COMMENT ON SCHEMA pricing IS '단가관리 - 품목·공급사·단가계약, 단가변경 결재, 발주, 메뉴 원가';
CREATE SCHEMA IF NOT EXISTS hr;
COMMENT ON SCHEMA hr IS '인사 - 부서·직원, 근무기록, 휴가, 급여, 법정교육';
CREATE SCHEMA IF NOT EXISTS compliance;
COMMENT ON SCHEMA compliance IS '준법 - 고객확인, 의심거래 탐지, CTR·STR, 검사, 기금·세금, 감독기관 보고';
CREATE SCHEMA IF NOT EXISTS surveillance;
COMMENT ON SCHEMA surveillance IS '서베일런스 - 카메라, 녹화 보관·파기, 모니터링, 감시 알림, 사건, 보존 영상, 영상 열람·반출';
CREATE SCHEMA IF NOT EXISTS integration;
COMMENT ON SCHEMA integration IS '외부연동 - 머신 관제, 금융정보분석원, 감독기관, 카드사, 환율, 온라인여행사 연동과 재시도';
CREATE SCHEMA IF NOT EXISTS accounting;
COMMENT ON SCHEMA accounting IS '회계 - 계정과목, 영업일 마감이 만드는 회계분개';
CREATE SCHEMA IF NOT EXISTS dw;
COMMENT ON SCHEMA dw IS '데이터웨어하우스 - DW. 차원과 일별 사실, 고객가치, 데이터 품질 점검';
CREATE SCHEMA IF NOT EXISTS audit;
COMMENT ON SCHEMA audit IS '감사/보안 - 시스템 감사로그, 개인정보 접근기록';
CREATE SCHEMA IF NOT EXISTS digital;
COMMENT ON SCHEMA digital IS '디지털채널 - 고객 사이트 회원·세션, 로그인 이력, 문의, 공지, FAQ';
CREATE SCHEMA IF NOT EXISTS gen;
COMMENT ON SCHEMA gen IS '데모 데이터 생성용 헬퍼(적재 완료 후 삭제 가능)';
CREATE SCHEMA IF NOT EXISTS sim;
COMMENT ON SCHEMA sim IS '체험용 영업 시뮬레이터(데이터 생성과 영업일 마감이 함께 쓴다). 운영에서는 지운다';

-- ============================== common (공통) ==============================
-- 코드그룹 : 공통코드의 분류 그룹(예: TICKET_STATUS)
CREATE TABLE common.code_group (
    code_group_id                varchar(30) NOT NULL,
    code_group_name              varchar(100) NOT NULL,
    description                  varchar(500),
    use_yn                       char(1) NOT NULL DEFAULT 'Y',
    created_at                   timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT pk_code_group PRIMARY KEY (code_group_id)
);
COMMENT ON TABLE common.code_group IS '코드그룹 - 공통코드의 분류 그룹(예: TICKET_STATUS)';
COMMENT ON COLUMN common.code_group.code_group_id IS '코드그룹ID';
COMMENT ON COLUMN common.code_group.code_group_name IS '코드그룹명';
COMMENT ON COLUMN common.code_group.description IS '설명';
COMMENT ON COLUMN common.code_group.use_yn IS '사용여부';
COMMENT ON COLUMN common.code_group.created_at IS '생성일시';

-- 공통코드 : 코드그룹별 코드값과 코드명
CREATE TABLE common.code (
    code_group_id                varchar(30) NOT NULL,
    code                         varchar(20) NOT NULL,
    code_name                    varchar(100) NOT NULL,
    sort_order                   integer NOT NULL DEFAULT 0,
    attr1                        varchar(100),
    use_yn                       char(1) NOT NULL DEFAULT 'Y',
    CONSTRAINT pk_code PRIMARY KEY (code_group_id, code)
);
COMMENT ON TABLE common.code IS '공통코드 - 코드그룹별 코드값과 코드명';
COMMENT ON COLUMN common.code.code_group_id IS '코드그룹ID';
COMMENT ON COLUMN common.code.code IS '코드';
COMMENT ON COLUMN common.code.code_name IS '코드명';
COMMENT ON COLUMN common.code.sort_order IS '정렬순서';
COMMENT ON COLUMN common.code.attr1 IS '추가속성1';
COMMENT ON COLUMN common.code.use_yn IS '사용여부';

-- 국가 : 국적과 통화. 고객 국적과 환전 통화에 쓴다
CREATE TABLE common.country (
    country_code                 char(3) NOT NULL,
    country_name                 varchar(50) NOT NULL,
    currency_code                char(3) NOT NULL,
    exchange_yn                  char(1) NOT NULL DEFAULT 'N',
    sort_order                   integer NOT NULL DEFAULT 0,
    CONSTRAINT pk_country PRIMARY KEY (country_code)
);
COMMENT ON TABLE common.country IS '국가 - 국적과 통화. 고객 국적과 환전 통화에 쓴다';
COMMENT ON COLUMN common.country.country_code IS '국가코드 (ISO 3166-1 alpha-3)';
COMMENT ON COLUMN common.country.country_name IS '국가명';
COMMENT ON COLUMN common.country.currency_code IS '통화코드 (ISO 4217)';
COMMENT ON COLUMN common.country.exchange_yn IS '환전취급여부 (케이지에서 사고파는 통화인지. 같은 통화를 쓰는 나라 가운데 하나만 Y)';
COMMENT ON COLUMN common.country.sort_order IS '정렬순서';

-- 영업달력 : 날짜별 요일, 공휴일, 수요지수. 객실 요금과 체험용 영업 시뮬레이터가 쓴다
CREATE TABLE common.calendar (
    calendar_date                date NOT NULL,
    weekday_no                   smallint NOT NULL,
    holiday_name                 varchar(50),
    season_code                  varchar(2) NOT NULL,
    demand_index                 numeric(5,3) NOT NULL,
    CONSTRAINT pk_calendar PRIMARY KEY (calendar_date)
);
COMMENT ON TABLE common.calendar IS '영업달력 - 날짜별 요일, 공휴일, 수요지수. 객실 요금과 체험용 영업 시뮬레이터가 쓴다';
COMMENT ON COLUMN common.calendar.calendar_date IS '날짜';
COMMENT ON COLUMN common.calendar.weekday_no IS '요일번호 (1 월요일 … 7 일요일)';
COMMENT ON COLUMN common.calendar.holiday_name IS '공휴일명';
COMMENT ON COLUMN common.calendar.season_code IS '시즌구분 (01 비수기, 02 평수기, 03 성수기)';
COMMENT ON COLUMN common.calendar.demand_index IS '수요지수 (1.000 이 평균인 날)';

-- 시스템사용자 : 업무시스템 사용자. 역할로 업무를, 사업장으로 데이터 범위를 제한한다
CREATE TABLE common.app_user (
    user_id                      varchar(30) NOT NULL,
    employee_id                  bigint,
    user_name                    varchar(50) NOT NULL,
    dept_name                    varchar(100),
    role_code                    varchar(20) NOT NULL,
    property_code                char(3),
    email                        varchar(100),
    user_status                  varchar(2) NOT NULL DEFAULT '01',
    last_login_at                timestamptz,
    created_at                   timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT pk_app_user PRIMARY KEY (user_id)
);
COMMENT ON TABLE common.app_user IS '시스템사용자 - 업무시스템 사용자. 역할로 업무를, 사업장으로 데이터 범위를 제한한다';
COMMENT ON COLUMN common.app_user.user_id IS '사용자ID';
COMMENT ON COLUMN common.app_user.employee_id IS '직원ID';
COMMENT ON COLUMN common.app_user.user_name IS '사용자명';
COMMENT ON COLUMN common.app_user.dept_name IS '부서명';
COMMENT ON COLUMN common.app_user.role_code IS '역할코드 (EXECUTIVE, CASINO_MANAGER, PIT, COUNT, CAGE, ENTRY, HOST, FRONT, NIGHT_AUDIT, HR, PURCHASE, COMPLIANCE, SURVEILLANCE, IT_OPS, SYSTEM)';
COMMENT ON COLUMN common.app_user.property_code IS '담당사업장 (비어 있으면 모든 사업장)';
COMMENT ON COLUMN common.app_user.email IS '이메일';
COMMENT ON COLUMN common.app_user.user_status IS '사용자상태 (01 재직, 02 휴직, 03 퇴직)';
COMMENT ON COLUMN common.app_user.last_login_at IS '최종로그인일시';
COMMENT ON COLUMN common.app_user.created_at IS '생성일시';

-- 사용자인증정보 : 업무시스템 로그인용 비밀번호(Argon2id 해시)와 잠금 상태
CREATE TABLE common.user_credential (
    user_id                      varchar(30) NOT NULL,
    password_hash                varchar(200) NOT NULL,
    login_fail_count             smallint NOT NULL DEFAULT 0,
    locked_until                 timestamptz,
    password_changed_at          timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT pk_user_credential PRIMARY KEY (user_id)
);
COMMENT ON TABLE common.user_credential IS '사용자인증정보 - 업무시스템 로그인용 비밀번호(Argon2id 해시)와 잠금 상태';
COMMENT ON COLUMN common.user_credential.user_id IS '사용자ID';
COMMENT ON COLUMN common.user_credential.password_hash IS '비밀번호해시 (Argon2id PHC 문자열)';
COMMENT ON COLUMN common.user_credential.login_fail_count IS '연속로그인실패횟수';
COMMENT ON COLUMN common.user_credential.locked_until IS '잠금해제일시';
COMMENT ON COLUMN common.user_credential.password_changed_at IS '비밀번호변경일시';

-- 영업일 : 업무 기준일과 마감 상태. 영업중인 날은 항상 하루뿐이다. 모든 사업장의 카지노 마감과 야간감사가 끝나야 닫힌다
CREATE TABLE common.business_day (
    business_date                date NOT NULL,
    day_status                   varchar(2) NOT NULL,
    opened_at                    timestamptz NOT NULL DEFAULT now(),
    closed_at                    timestamptz,
    closed_by                    varchar(30),
    CONSTRAINT pk_business_day PRIMARY KEY (business_date)
);
COMMENT ON TABLE common.business_day IS '영업일 - 업무 기준일과 마감 상태. 영업중인 날은 항상 하루뿐이다. 모든 사업장의 카지노 마감과 야간감사가 끝나야 닫힌다';
COMMENT ON COLUMN common.business_day.business_date IS '영업일자';
COMMENT ON COLUMN common.business_day.day_status IS '영업상태 (01 영업중, 02 마감)';
COMMENT ON COLUMN common.business_day.opened_at IS '개시일시';
COMMENT ON COLUMN common.business_day.closed_at IS '마감일시';
COMMENT ON COLUMN common.business_day.closed_by IS '마감처리자';

-- 업무파라미터 : 고객확인 기준금액, 배당률 하한, 영상 보관일수처럼 법령이나 정책에 따라 바뀌는 기준값
CREATE TABLE common.business_parameter (
    param_code                   varchar(40) NOT NULL,
    effective_from               date NOT NULL,
    effective_to                 date,
    param_name                   varchar(100) NOT NULL,
    param_value                  numeric(18,4) NOT NULL,
    unit                         varchar(10),
    source_type                  varchar(2) NOT NULL,
    description                  varchar(500),
    CONSTRAINT pk_business_parameter PRIMARY KEY (param_code, effective_from)
);
COMMENT ON TABLE common.business_parameter IS '업무파라미터 - 고객확인 기준금액, 배당률 하한, 영상 보관일수처럼 법령이나 정책에 따라 바뀌는 기준값';
COMMENT ON COLUMN common.business_parameter.param_code IS '파라미터코드';
COMMENT ON COLUMN common.business_parameter.effective_from IS '적용시작일';
COMMENT ON COLUMN common.business_parameter.effective_to IS '적용종료일';
COMMENT ON COLUMN common.business_parameter.param_name IS '파라미터명';
COMMENT ON COLUMN common.business_parameter.param_value IS '값';
COMMENT ON COLUMN common.business_parameter.unit IS '단위';
COMMENT ON COLUMN common.business_parameter.source_type IS '근거구분 (01 법령, 02 회사 정책)';
COMMENT ON COLUMN common.business_parameter.description IS '설명';

-- 배치작업이력 : 영업일 마감 단계(카지노 마감, 야간감사, 기금 적립, DW 적재 등) 실행 이력
CREATE TABLE common.batch_job_log (
    job_log_id                   bigint NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    job_name                     varchar(100) NOT NULL,
    business_date                date NOT NULL,
    started_at                   timestamptz NOT NULL,
    ended_at                     timestamptz,
    job_status                   varchar(2) NOT NULL,
    processed_count              bigint,
    error_message                varchar(1000),
    CONSTRAINT pk_batch_job_log PRIMARY KEY (job_log_id)
);
COMMENT ON TABLE common.batch_job_log IS '배치작업이력 - 영업일 마감 단계(카지노 마감, 야간감사, 기금 적립, DW 적재 등) 실행 이력';
COMMENT ON COLUMN common.batch_job_log.job_log_id IS '배치이력ID';
COMMENT ON COLUMN common.batch_job_log.job_name IS '배치작업명';
COMMENT ON COLUMN common.batch_job_log.business_date IS '기준일자';
COMMENT ON COLUMN common.batch_job_log.started_at IS '시작일시';
COMMENT ON COLUMN common.batch_job_log.ended_at IS '종료일시';
COMMENT ON COLUMN common.batch_job_log.job_status IS '실행상태 (01 성공, 02 실패, 03 실행중)';
COMMENT ON COLUMN common.batch_job_log.processed_count IS '처리건수';
COMMENT ON COLUMN common.batch_job_log.error_message IS '오류메시지';

-- ============================== resort (복합리조트) ==============================
-- 법인 : 지주회사와 운영 법인
CREATE TABLE resort.company (
    company_code                 char(3) NOT NULL,
    company_name                 varchar(100) NOT NULL,
    company_type                 varchar(2) NOT NULL,
    parent_company_code          char(3),
    established_date             date NOT NULL,
    CONSTRAINT pk_company PRIMARY KEY (company_code)
);
COMMENT ON TABLE resort.company IS '법인 - 지주회사와 운영 법인';
COMMENT ON COLUMN resort.company.company_code IS '법인코드';
COMMENT ON COLUMN resort.company.company_name IS '법인명';
COMMENT ON COLUMN resort.company.company_type IS '법인구분 (01 지주회사, 02 복합리조트, 03 카지노·호텔)';
COMMENT ON COLUMN resort.company.parent_company_code IS '상위법인코드';
COMMENT ON COLUMN resort.company.established_date IS '설립일';

-- 사업장 : 카지노와 호텔이 있는 영업장 단위. 기금과 허가는 이 단위로 정해진다
CREATE TABLE resort.property (
    property_code                char(3) NOT NULL,
    company_code                 char(3) NOT NULL,
    property_name                varchar(100) NOT NULL,
    short_name                   varchar(20) NOT NULL,
    property_type                varchar(2) NOT NULL,
    region_name                  varchar(50) NOT NULL,
    supervisor_code              varchar(2) NOT NULL,
    casino_area                  numeric(10,2) NOT NULL CHECK (casino_area >= 330),
    hotel_yn                     char(1) NOT NULL,
    standard_cash                numeric(15,0) NOT NULL,
    chip_stock                   numeric(15,0) NOT NULL,
    opened_date                  date NOT NULL,
    sort_order                   smallint NOT NULL,
    CONSTRAINT pk_property PRIMARY KEY (property_code)
);
COMMENT ON TABLE resort.property IS '사업장 - 카지노와 호텔이 있는 영업장 단위. 기금과 허가는 이 단위로 정해진다';
COMMENT ON COLUMN resort.property.property_code IS '사업장코드';
COMMENT ON COLUMN resort.property.company_code IS '법인코드';
COMMENT ON COLUMN resort.property.property_name IS '사업장명';
COMMENT ON COLUMN resort.property.short_name IS '약칭';
COMMENT ON COLUMN resort.property.property_type IS '사업장구분 (01 복합리조트, 02 카지노, 03 호텔·카지노)';
COMMENT ON COLUMN resort.property.region_name IS '소재지';
COMMENT ON COLUMN resort.property.supervisor_code IS '감독기관 (01 문화체육관광부, 02 제주특별자치도)';
COMMENT ON COLUMN resort.property.casino_area IS '전용영업장면적 (㎡. 관광진흥법 시행규칙 제29조)';
COMMENT ON COLUMN resort.property.hotel_yn IS '호텔운영여부';
COMMENT ON COLUMN resort.property.standard_cash IS '케이지기준시재 (영업을 시작할 때 케이지에 두는 원화 현금)';
COMMENT ON COLUMN resort.property.chip_stock IS '칩스보유총액 (케이지·테이블·고객이 가진 칩스를 모두 더한 값과 같아야 한다)';
COMMENT ON COLUMN resort.property.opened_date IS '개장일';
COMMENT ON COLUMN resort.property.sort_order IS '정렬순서';

-- 부대업장 : 식음, 스파, 클럽, 컨벤션, 리테일 등 카지노와 객실이 아닌 업장
CREATE TABLE resort.facility (
    facility_id                  integer NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    property_code                char(3) NOT NULL,
    facility_name                varchar(100) NOT NULL,
    facility_type                varchar(2) NOT NULL,
    capacity                     integer,
    open_hours                   varchar(50),
    description                  varchar(500),
    facility_status              varchar(2) NOT NULL DEFAULT '01',
    CONSTRAINT pk_facility PRIMARY KEY (facility_id)
);
COMMENT ON TABLE resort.facility IS '부대업장 - 식음, 스파, 클럽, 컨벤션, 리테일 등 카지노와 객실이 아닌 업장';
COMMENT ON COLUMN resort.facility.facility_id IS '업장ID';
COMMENT ON COLUMN resort.facility.property_code IS '사업장코드';
COMMENT ON COLUMN resort.facility.facility_name IS '업장명';
COMMENT ON COLUMN resort.facility.facility_type IS '업장구분 (01 식음, 02 스파, 03 클럽, 04 컨벤션, 05 리테일, 06 테마시설)';
COMMENT ON COLUMN resort.facility.capacity IS '수용인원';
COMMENT ON COLUMN resort.facility.open_hours IS '운영시간';
COMMENT ON COLUMN resort.facility.description IS '소개';
COMMENT ON COLUMN resort.facility.facility_status IS '운영상태 (01 운영, 02 휴업)';

-- 인허가 : 영업장별 허가·등록·검사와 만료일
CREATE TABLE resort.license (
    license_id                   integer NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    property_code                char(3) NOT NULL,
    license_type                 varchar(2) NOT NULL,
    license_no                   varchar(40) NOT NULL,
    authority_name               varchar(100) NOT NULL,
    issued_date                  date NOT NULL,
    valid_until                  date,
    remark                       varchar(500),
    CONSTRAINT pk_license PRIMARY KEY (license_id)
);
COMMENT ON TABLE resort.license IS '인허가 - 영업장별 허가·등록·검사와 만료일';
COMMENT ON COLUMN resort.license.license_id IS '인허가ID';
COMMENT ON COLUMN resort.license.property_code IS '사업장코드';
COMMENT ON COLUMN resort.license.license_type IS '인허가구분 (01 카지노업 허가, 02 관광호텔업 등록, 03 환전영업 등록, 04 카지노 전산시설 검사, 05 식품접객업 신고, 06 소방안전점검)';
COMMENT ON COLUMN resort.license.license_no IS '인허가번호';
COMMENT ON COLUMN resort.license.authority_name IS '발급기관';
COMMENT ON COLUMN resort.license.issued_date IS '발급일';
COMMENT ON COLUMN resort.license.valid_until IS '유효일 (비어 있으면 기한이 없다)';
COMMENT ON COLUMN resort.license.remark IS '비고';

-- 부대업장매출 : 부대업장 POS 전표. 객실후불은 고객계정(folio)으로 넘어간다
CREATE SEQUENCE resort.facility_sale_sale_id_seq;
CREATE TABLE resort.facility_sale (
    sale_id                      bigint NOT NULL DEFAULT nextval('resort.facility_sale_sale_id_seq'),
    business_date                date NOT NULL,
    property_code                char(3) NOT NULL,
    facility_id                  integer NOT NULL,
    sold_at                      timestamptz NOT NULL,
    customer_id                  bigint,
    guest_count                  smallint NOT NULL DEFAULT 1,
    payment_method               varchar(2) NOT NULL,
    net_amount                   numeric(15,0) NOT NULL,
    vat_amount                   numeric(15,0) NOT NULL,
    folio_id                     bigint,
    sale_status                  varchar(2) NOT NULL DEFAULT '01',
    CONSTRAINT pk_facility_sale PRIMARY KEY (sale_id, business_date)
) PARTITION BY RANGE (business_date);
ALTER SEQUENCE resort.facility_sale_sale_id_seq OWNED BY resort.facility_sale.sale_id;
COMMENT ON TABLE resort.facility_sale IS '부대업장매출 - 부대업장 POS 전표. 객실후불은 고객계정(folio)으로 넘어간다';
COMMENT ON COLUMN resort.facility_sale.sale_id IS '전표ID';
COMMENT ON COLUMN resort.facility_sale.business_date IS '영업일자';
COMMENT ON COLUMN resort.facility_sale.property_code IS '사업장코드';
COMMENT ON COLUMN resort.facility_sale.facility_id IS '업장ID';
COMMENT ON COLUMN resort.facility_sale.sold_at IS '판매일시';
COMMENT ON COLUMN resort.facility_sale.customer_id IS '고객ID';
COMMENT ON COLUMN resort.facility_sale.guest_count IS '인원';
COMMENT ON COLUMN resort.facility_sale.payment_method IS '결제수단 (01 카드, 02 현금, 03 객실후불, 04 포인트, 05 콤프)';
COMMENT ON COLUMN resort.facility_sale.net_amount IS '공급가액';
COMMENT ON COLUMN resort.facility_sale.vat_amount IS '부가세';
COMMENT ON COLUMN resort.facility_sale.folio_id IS '고객계정ID';
COMMENT ON COLUMN resort.facility_sale.sale_status IS '전표상태 (01 정상, 02 취소)';

-- 경영목표 : 사업장·월별 목표값
CREATE TABLE resort.kpi_target (
    property_code                char(3) NOT NULL,
    target_month                 date NOT NULL,
    kpi_code                     varchar(20) NOT NULL,
    target_value                 numeric(18,0) NOT NULL,
    CONSTRAINT pk_kpi_target PRIMARY KEY (property_code, target_month, kpi_code)
);
COMMENT ON TABLE resort.kpi_target IS '경영목표 - 사업장·월별 목표값';
COMMENT ON COLUMN resort.kpi_target.property_code IS '사업장코드';
COMMENT ON COLUMN resort.kpi_target.target_month IS '목표월 (그 달의 1일)';
COMMENT ON COLUMN resort.kpi_target.kpi_code IS '지표코드 (CASINO_WIN, ROOM_REVENUE, FACILITY_SALES, VISITS)';
COMMENT ON COLUMN resort.kpi_target.target_value IS '목표값';

-- ============================== customer (고객) ==============================
-- 고객 : 카지노와 호텔이 함께 쓰는 고객 원장
CREATE TABLE customer.customer (
    customer_id                  bigint NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    customer_no                  varchar(12) NOT NULL,
    customer_name                varchar(100) NOT NULL,
    nationality_code             char(3) NOT NULL,
    resident_type                varchar(2) NOT NULL,
    birth_date                   date NOT NULL,
    gender                       char(1) NOT NULL,
    mobile_no                    varchar(30),
    email                        varchar(100),
    casino_yn                    char(1) NOT NULL DEFAULT 'N',
    channel_code                 varchar(2) NOT NULL,
    registered_date              date NOT NULL,
    occupation                   varchar(50),
    risk_grade                   varchar(2) NOT NULL DEFAULT '01',
    next_kyc_date                date,
    marketing_yn                 char(1) NOT NULL DEFAULT 'N',
    customer_status              varchar(2) NOT NULL DEFAULT '01',
    created_at                   timestamptz NOT NULL DEFAULT now(),
    updated_at                   timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT pk_customer PRIMARY KEY (customer_id)
);
COMMENT ON TABLE customer.customer IS '고객 - 카지노와 호텔이 함께 쓰는 고객 원장';
COMMENT ON COLUMN customer.customer.customer_id IS '고객ID';
COMMENT ON COLUMN customer.customer.customer_no IS '고객번호';
COMMENT ON COLUMN customer.customer.customer_name IS '성명 (외국인은 여권의 영문 성명)';
COMMENT ON COLUMN customer.customer.nationality_code IS '국적코드';
COMMENT ON COLUMN customer.customer.resident_type IS '거주구분 (01 외국인, 02 해외이주자, 03 내국인. 내국인은 카지노에 들어갈 수 없다)';
COMMENT ON COLUMN customer.customer.birth_date IS '생년월일';
COMMENT ON COLUMN customer.customer.gender IS '성별';
COMMENT ON COLUMN customer.customer.mobile_no IS '휴대폰번호';
COMMENT ON COLUMN customer.customer.email IS '이메일';
COMMENT ON COLUMN customer.customer.casino_yn IS '카지노이용여부';
COMMENT ON COLUMN customer.customer.channel_code IS '유입채널 (01 개별 방문, 02 여행사·에이전트, 03 온라인, 04 호텔 투숙)';
COMMENT ON COLUMN customer.customer.registered_date IS '등록일';
COMMENT ON COLUMN customer.customer.occupation IS '직업 (고객확인에서 묻는다. 비어 있으면 고액현금거래보고가 반려된다)';
COMMENT ON COLUMN customer.customer.risk_grade IS '자금세탁위험등급 (01 낮음, 02 보통, 03 높음)';
COMMENT ON COLUMN customer.customer.next_kyc_date IS '다음고객확인일 (이 날이 지나면 고객확인을 다시 해야 거래할 수 있다)';
COMMENT ON COLUMN customer.customer.marketing_yn IS '마케팅동의여부';
COMMENT ON COLUMN customer.customer.customer_status IS '고객상태 (01 정상, 02 휴면, 03 탈퇴)';
COMMENT ON COLUMN customer.customer.created_at IS '생성일시';
COMMENT ON COLUMN customer.customer.updated_at IS '수정일시';

-- 신분증 : 입장과 고객확인에 쓰는 신분증. 번호는 AES-256-GCM 으로 암호화하고 찾을 때는 HMAC 값으로 비교한다
CREATE TABLE customer.identity_document (
    document_id                  bigint NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    customer_id                  bigint NOT NULL,
    document_type                varchar(2) NOT NULL,
    issuing_country_code         char(3) NOT NULL,
    document_no_enc              bytea NOT NULL,
    document_no_hash             char(64) NOT NULL,
    document_no_masked           varchar(20) NOT NULL,
    expiry_date                  date NOT NULL,
    verified_at                  timestamptz NOT NULL,
    verified_by                  varchar(30) NOT NULL,
    CONSTRAINT pk_identity_document PRIMARY KEY (document_id)
);
COMMENT ON TABLE customer.identity_document IS '신분증 - 입장과 고객확인에 쓰는 신분증. 번호는 AES-256-GCM 으로 암호화하고 찾을 때는 HMAC 값으로 비교한다';
COMMENT ON COLUMN customer.identity_document.document_id IS '신분증ID';
COMMENT ON COLUMN customer.identity_document.customer_id IS '고객ID';
COMMENT ON COLUMN customer.identity_document.document_type IS '신분증구분 (01 여권, 02 외국인등록증, 03 영주권 증명)';
COMMENT ON COLUMN customer.identity_document.issuing_country_code IS '발급국가코드';
COMMENT ON COLUMN customer.identity_document.document_no_enc IS '신분증번호암호문';
COMMENT ON COLUMN customer.identity_document.document_no_hash IS '신분증번호검색값';
COMMENT ON COLUMN customer.identity_document.document_no_masked IS '신분증번호표시';
COMMENT ON COLUMN customer.identity_document.expiry_date IS '만료일';
COMMENT ON COLUMN customer.identity_document.verified_at IS '확인일시';
COMMENT ON COLUMN customer.identity_document.verified_by IS '확인자';

-- 고객동의 : 개인정보 처리와 마케팅 동의 이력
CREATE TABLE customer.consent (
    consent_id                   bigint NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    customer_id                  bigint NOT NULL,
    consent_type                 varchar(2) NOT NULL,
    consent_yn                   char(1) NOT NULL,
    consent_at                   timestamptz NOT NULL,
    channel_code                 varchar(2) NOT NULL,
    CONSTRAINT pk_consent PRIMARY KEY (consent_id)
);
COMMENT ON TABLE customer.consent IS '고객동의 - 개인정보 처리와 마케팅 동의 이력';
COMMENT ON COLUMN customer.consent.consent_id IS '동의ID';
COMMENT ON COLUMN customer.consent.customer_id IS '고객ID';
COMMENT ON COLUMN customer.consent.consent_type IS '동의구분 (01 개인정보 수집·이용, 02 마케팅, 03 계열사 제공)';
COMMENT ON COLUMN customer.consent.consent_yn IS '동의여부';
COMMENT ON COLUMN customer.consent.consent_at IS '동의일시';
COMMENT ON COLUMN customer.consent.channel_code IS '동의채널 (01 데스크, 02 홈페이지, 03 전화)';

-- 멤버십등급 : 등급별 적립률과 객실 할인율
CREATE TABLE customer.tier (
    tier_code                    varchar(2) NOT NULL,
    tier_name                    varchar(30) NOT NULL,
    min_point                    integer NOT NULL,
    comp_rate                    numeric(5,3) NOT NULL,
    room_discount_rate           numeric(5,3) NOT NULL,
    CONSTRAINT pk_tier PRIMARY KEY (tier_code)
);
COMMENT ON TABLE customer.tier IS '멤버십등급 - 등급별 적립률과 객실 할인율';
COMMENT ON COLUMN customer.tier.tier_code IS '등급코드';
COMMENT ON COLUMN customer.tier.tier_name IS '등급명';
COMMENT ON COLUMN customer.tier.min_point IS '승급기준포인트 (지난 12개월 적립)';
COMMENT ON COLUMN customer.tier.comp_rate IS '콤프율 (이론매출 가운데 콤프로 돌려줄 수 있는 비율)';
COMMENT ON COLUMN customer.tier.room_discount_rate IS '객실할인율';

-- 멤버십 : 고객별 등급과 포인트 잔액
CREATE TABLE customer.membership (
    customer_id                  bigint NOT NULL,
    tier_code                    varchar(2) NOT NULL,
    joined_date                  date NOT NULL,
    tier_valid_until             date NOT NULL,
    point_balance                numeric(12,0) NOT NULL DEFAULT 0 CHECK (point_balance >= 0),
    host_user_id                 varchar(30),
    CONSTRAINT pk_membership PRIMARY KEY (customer_id)
);
COMMENT ON TABLE customer.membership IS '멤버십 - 고객별 등급과 포인트 잔액';
COMMENT ON COLUMN customer.membership.customer_id IS '고객ID';
COMMENT ON COLUMN customer.membership.tier_code IS '등급코드';
COMMENT ON COLUMN customer.membership.joined_date IS '가입일';
COMMENT ON COLUMN customer.membership.tier_valid_until IS '등급유효일';
COMMENT ON COLUMN customer.membership.point_balance IS '포인트잔액 (포인트원장의 합계와 같다)';
COMMENT ON COLUMN customer.membership.host_user_id IS '담당호스트 (플래티넘 이상에게 배정한다)';

-- 포인트원장 : 포인트 적립·사용·소멸 내역
CREATE SEQUENCE customer.point_ledger_ledger_id_seq;
CREATE TABLE customer.point_ledger (
    ledger_id                    bigint NOT NULL DEFAULT nextval('customer.point_ledger_ledger_id_seq'),
    business_date                date NOT NULL,
    customer_id                  bigint NOT NULL,
    property_code                char(3) NOT NULL,
    entry_type                   varchar(2) NOT NULL,
    point_amount                 integer NOT NULL,
    source_type                  varchar(20),
    source_id                    bigint,
    created_at                   timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT pk_point_ledger PRIMARY KEY (ledger_id, business_date)
) PARTITION BY RANGE (business_date);
ALTER SEQUENCE customer.point_ledger_ledger_id_seq OWNED BY customer.point_ledger.ledger_id;
COMMENT ON TABLE customer.point_ledger IS '포인트원장 - 포인트 적립·사용·소멸 내역';
COMMENT ON COLUMN customer.point_ledger.ledger_id IS '원장ID';
COMMENT ON COLUMN customer.point_ledger.business_date IS '영업일자';
COMMENT ON COLUMN customer.point_ledger.customer_id IS '고객ID';
COMMENT ON COLUMN customer.point_ledger.property_code IS '사업장코드';
COMMENT ON COLUMN customer.point_ledger.entry_type IS '거래구분 (01 카지노 적립, 02 부대시설 적립, 03 사용, 04 소멸, 05 조정)';
COMMENT ON COLUMN customer.point_ledger.point_amount IS '포인트 (사용과 소멸은 음수)';
COMMENT ON COLUMN customer.point_ledger.source_type IS '발생원천';
COMMENT ON COLUMN customer.point_ledger.source_id IS '발생원천ID';
COMMENT ON COLUMN customer.point_ledger.created_at IS '생성일시';

-- 콤프 : 고객에게 무상으로 제공한 객실·식음·교통·물품
CREATE TABLE customer.comp (
    comp_id                      bigint NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    comp_no                      varchar(20) NOT NULL,
    customer_id                  bigint NOT NULL,
    property_code                char(3) NOT NULL,
    comp_type                    varchar(2) NOT NULL,
    issued_date                  date NOT NULL,
    amount                       numeric(15,0) NOT NULL,
    theo_basis                   numeric(15,0) NOT NULL,
    issued_by                    varchar(30) NOT NULL,
    approved_by                  varchar(30),
    comp_status                  varchar(2) NOT NULL DEFAULT '01',
    used_date                    date,
    CONSTRAINT pk_comp PRIMARY KEY (comp_id)
);
COMMENT ON TABLE customer.comp IS '콤프 - 고객에게 무상으로 제공한 객실·식음·교통·물품';
COMMENT ON COLUMN customer.comp.comp_id IS '콤프ID';
COMMENT ON COLUMN customer.comp.comp_no IS '콤프번호';
COMMENT ON COLUMN customer.comp.customer_id IS '고객ID';
COMMENT ON COLUMN customer.comp.property_code IS '사업장코드';
COMMENT ON COLUMN customer.comp.comp_type IS '콤프구분 (01 객실, 02 식음, 03 교통, 04 물품)';
COMMENT ON COLUMN customer.comp.issued_date IS '발급일';
COMMENT ON COLUMN customer.comp.amount IS '금액';
COMMENT ON COLUMN customer.comp.theo_basis IS '산정기준이론매출 (지난 90일 이론매출)';
COMMENT ON COLUMN customer.comp.issued_by IS '발급자';
COMMENT ON COLUMN customer.comp.approved_by IS '승인자 (한도를 넘으면 승인이 필요하다)';
COMMENT ON COLUMN customer.comp.comp_status IS '콤프상태 (01 발급, 02 사용, 03 취소)';
COMMENT ON COLUMN customer.comp.used_date IS '사용일';

-- 출입제한 : 본인·가족 신청, 영업방해, 자금세탁 고위험으로 카지노에 들어올 수 없는 고객
CREATE TABLE customer.exclusion (
    exclusion_id                 bigint NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    customer_id                  bigint NOT NULL,
    exclusion_type               varchar(2) NOT NULL,
    property_code                char(3),
    start_date                   date NOT NULL,
    end_date                     date,
    reason                       varchar(500) NOT NULL,
    exclusion_status             varchar(2) NOT NULL DEFAULT '01',
    registered_by                varchar(30) NOT NULL,
    released_by                  varchar(30),
    released_at                  timestamptz,
    CONSTRAINT pk_exclusion PRIMARY KEY (exclusion_id)
);
COMMENT ON TABLE customer.exclusion IS '출입제한 - 본인·가족 신청, 영업방해, 자금세탁 고위험으로 카지노에 들어올 수 없는 고객';
COMMENT ON COLUMN customer.exclusion.exclusion_id IS '출입제한ID';
COMMENT ON COLUMN customer.exclusion.customer_id IS '고객ID';
COMMENT ON COLUMN customer.exclusion.exclusion_type IS '제한사유 (01 본인 신청, 02 가족 신청, 03 영업방해, 04 자금세탁 고위험)';
COMMENT ON COLUMN customer.exclusion.property_code IS '제한사업장 (비어 있으면 모든 사업장)';
COMMENT ON COLUMN customer.exclusion.start_date IS '시작일';
COMMENT ON COLUMN customer.exclusion.end_date IS '종료일 (비어 있으면 해제할 때까지)';
COMMENT ON COLUMN customer.exclusion.reason IS '사유';
COMMENT ON COLUMN customer.exclusion.exclusion_status IS '제한상태 (01 적용중, 02 해제)';
COMMENT ON COLUMN customer.exclusion.registered_by IS '등록자';
COMMENT ON COLUMN customer.exclusion.released_by IS '해제자';
COMMENT ON COLUMN customer.exclusion.released_at IS '해제일시';

-- 고객응대이력 : 컨시어지·호스트·프런트의 고객 응대 기록
CREATE TABLE customer.service_note (
    note_id                      bigint NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    customer_id                  bigint NOT NULL,
    contact_at                   timestamptz NOT NULL,
    channel_code                 varchar(2) NOT NULL,
    category_code                varchar(2) NOT NULL,
    summary                      varchar(500) NOT NULL,
    handler_user_id              varchar(30),
    CONSTRAINT pk_service_note PRIMARY KEY (note_id)
);
COMMENT ON TABLE customer.service_note IS '고객응대이력 - 컨시어지·호스트·프런트의 고객 응대 기록';
COMMENT ON COLUMN customer.service_note.note_id IS '응대ID';
COMMENT ON COLUMN customer.service_note.customer_id IS '고객ID';
COMMENT ON COLUMN customer.service_note.contact_at IS '응대일시';
COMMENT ON COLUMN customer.service_note.channel_code IS '응대채널 (01 방문, 02 전화, 03 이메일, 04 홈페이지)';
COMMENT ON COLUMN customer.service_note.category_code IS '응대분류 (01 문의, 02 불만, 03 요청, 04 분실물, 05 VIP 관리)';
COMMENT ON COLUMN customer.service_note.summary IS '내용';
COMMENT ON COLUMN customer.service_note.handler_user_id IS '담당자';

-- ============================== casino (카지노운영) ==============================
-- 게임종류 : 허가받아 운영하는 카지노 영업 종류와 이론 수치
CREATE TABLE casino.game (
    game_code                    varchar(4) NOT NULL,
    game_name                    varchar(30) NOT NULL,
    game_class                   varchar(2) NOT NULL,
    house_edge                   numeric(6,4) NOT NULL,
    expected_hold                numeric(5,3) NOT NULL,
    decisions_per_hour           integer NOT NULL,
    sort_order                   smallint NOT NULL,
    CONSTRAINT pk_game PRIMARY KEY (game_code)
);
COMMENT ON TABLE casino.game IS '게임종류 - 허가받아 운영하는 카지노 영업 종류와 이론 수치';
COMMENT ON COLUMN casino.game.game_code IS '게임코드';
COMMENT ON COLUMN casino.game.game_name IS '게임명';
COMMENT ON COLUMN casino.game.game_class IS '게임구분 (01 테이블, 02 머신, 03 전자테이블)';
COMMENT ON COLUMN casino.game.house_edge IS '하우스에지 (베팅액 대비 카지노의 이론 승률)';
COMMENT ON COLUMN casino.game.expected_hold IS '기준홀드율 (드롭 대비 매출. 머신은 투입액 대비)';
COMMENT ON COLUMN casino.game.decisions_per_hour IS '시간당게임수';
COMMENT ON COLUMN casino.game.sort_order IS '정렬순서';

-- 칩스액면 : 칩스 액면과 색
CREATE TABLE casino.chip_denomination (
    chip_code                    varchar(4) NOT NULL,
    face_value                   numeric(15,0) NOT NULL,
    color_name                   varchar(20) NOT NULL,
    vip_yn                       char(1) NOT NULL DEFAULT 'N',
    CONSTRAINT pk_chip_denomination PRIMARY KEY (chip_code)
);
COMMENT ON TABLE casino.chip_denomination IS '칩스액면 - 칩스 액면과 색';
COMMENT ON COLUMN casino.chip_denomination.chip_code IS '칩스코드';
COMMENT ON COLUMN casino.chip_denomination.face_value IS '액면가';
COMMENT ON COLUMN casino.chip_denomination.color_name IS '색';
COMMENT ON COLUMN casino.chip_denomination.vip_yn IS 'VIP전용여부';

-- 게임테이블 : 테이블 게임 기구와 배치
CREATE TABLE casino.gaming_table (
    table_id                     integer NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    property_code                char(3) NOT NULL,
    table_no                     varchar(10) NOT NULL,
    game_code                    varchar(4) NOT NULL,
    zone_code                    varchar(2) NOT NULL,
    min_bet                      numeric(15,0) NOT NULL,
    max_bet                      numeric(15,0) NOT NULL,
    standard_float               numeric(15,0) NOT NULL,
    floor_x                      smallint NOT NULL,
    floor_y                      smallint NOT NULL,
    installed_date               date NOT NULL,
    table_status                 varchar(2) NOT NULL DEFAULT '01',
    CONSTRAINT pk_gaming_table PRIMARY KEY (table_id),
    CONSTRAINT uq_gaming_table_1 UNIQUE (property_code, table_no),
    CONSTRAINT ck_gaming_table_1 CHECK (max_bet > min_bet)
);
COMMENT ON TABLE casino.gaming_table IS '게임테이블 - 테이블 게임 기구와 배치';
COMMENT ON COLUMN casino.gaming_table.table_id IS '테이블ID';
COMMENT ON COLUMN casino.gaming_table.property_code IS '사업장코드';
COMMENT ON COLUMN casino.gaming_table.table_no IS '테이블번호';
COMMENT ON COLUMN casino.gaming_table.game_code IS '게임코드';
COMMENT ON COLUMN casino.gaming_table.zone_code IS '구역 (01 일반 플로어, 02 VIP 룸)';
COMMENT ON COLUMN casino.gaming_table.min_bet IS '최소베팅액';
COMMENT ON COLUMN casino.gaming_table.max_bet IS '최대베팅액';
COMMENT ON COLUMN casino.gaming_table.standard_float IS '기준칩스보유액 (이보다 줄면 케이지에서 칩스를 채운다)';
COMMENT ON COLUMN casino.gaming_table.floor_x IS '배치X';
COMMENT ON COLUMN casino.gaming_table.floor_y IS '배치Y';
COMMENT ON COLUMN casino.gaming_table.installed_date IS '설치일';
COMMENT ON COLUMN casino.gaming_table.table_status IS '기구상태 (01 운영, 02 휴장, 03 폐기)';

-- 게임머신 : 슬롯머신, 비디오게임, 전자테이블
CREATE TABLE casino.gaming_machine (
    machine_id                   integer NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    property_code                char(3) NOT NULL,
    machine_no                   varchar(10) NOT NULL,
    game_code                    varchar(4) NOT NULL,
    manufacturer                 varchar(50) NOT NULL,
    model_name                   varchar(50) NOT NULL,
    serial_no                    varchar(30) NOT NULL,
    denomination                 numeric(9,0) NOT NULL,
    theo_payout_rate             numeric(5,2) NOT NULL CHECK (theo_payout_rate >= 75),
    sas_address                  smallint NOT NULL,
    floor_x                      smallint NOT NULL,
    floor_y                      smallint NOT NULL,
    installed_date               date NOT NULL,
    inspection_valid_until       date NOT NULL,
    machine_status               varchar(2) NOT NULL DEFAULT '01',
    CONSTRAINT pk_gaming_machine PRIMARY KEY (machine_id),
    CONSTRAINT uq_gaming_machine_1 UNIQUE (property_code, machine_no)
);
COMMENT ON TABLE casino.gaming_machine IS '게임머신 - 슬롯머신, 비디오게임, 전자테이블';
COMMENT ON COLUMN casino.gaming_machine.machine_id IS '머신ID';
COMMENT ON COLUMN casino.gaming_machine.property_code IS '사업장코드';
COMMENT ON COLUMN casino.gaming_machine.machine_no IS '머신번호';
COMMENT ON COLUMN casino.gaming_machine.game_code IS '게임코드';
COMMENT ON COLUMN casino.gaming_machine.manufacturer IS '제조사';
COMMENT ON COLUMN casino.gaming_machine.model_name IS '모델명';
COMMENT ON COLUMN casino.gaming_machine.serial_no IS '제조번호';
COMMENT ON COLUMN casino.gaming_machine.denomination IS '1크레딧금액';
COMMENT ON COLUMN casino.gaming_machine.theo_payout_rate IS '이론배당률 (%. 영업준칙(시행규칙 별표 9)의 하한은 75)';
COMMENT ON COLUMN casino.gaming_machine.sas_address IS '통신주소 (머신 관제 게이트웨이의 폴링 주소)';
COMMENT ON COLUMN casino.gaming_machine.floor_x IS '배치X';
COMMENT ON COLUMN casino.gaming_machine.floor_y IS '배치Y';
COMMENT ON COLUMN casino.gaming_machine.installed_date IS '설치일';
COMMENT ON COLUMN casino.gaming_machine.inspection_valid_until IS '검사유효일 (카지노기구 검사 유효기간은 3년)';
COMMENT ON COLUMN casino.gaming_machine.machine_status IS '기구상태 (01 운영, 02 점검중, 03 폐기)';

-- 카지노입장 : 출입구에서 신분을 확인하고 내린 판정. 거절도 모두 남긴다(관광진흥법 제28·29조)
CREATE SEQUENCE casino.admission_admission_id_seq;
CREATE TABLE casino.admission (
    admission_id                 bigint NOT NULL DEFAULT nextval('casino.admission_admission_id_seq'),
    business_date                date NOT NULL,
    property_code                char(3) NOT NULL,
    admitted_at                  timestamptz NOT NULL,
    customer_id                  bigint,
    nationality_code             char(3),
    document_type                varchar(2),
    decision                     varchar(2) NOT NULL,
    deny_reason                  varchar(2),
    left_at                      timestamptz,
    checked_by                   varchar(30) NOT NULL,
    CONSTRAINT pk_admission PRIMARY KEY (admission_id, business_date),
    CONSTRAINT ck_admission_1 CHECK ((decision = '02') = (deny_reason IS NOT NULL))
) PARTITION BY RANGE (business_date);
ALTER SEQUENCE casino.admission_admission_id_seq OWNED BY casino.admission.admission_id;
COMMENT ON TABLE casino.admission IS '카지노입장 - 출입구에서 신분을 확인하고 내린 판정. 거절도 모두 남긴다(관광진흥법 제28·29조)';
COMMENT ON COLUMN casino.admission.admission_id IS '입장ID';
COMMENT ON COLUMN casino.admission.business_date IS '영업일자';
COMMENT ON COLUMN casino.admission.property_code IS '사업장코드';
COMMENT ON COLUMN casino.admission.admitted_at IS '확인일시';
COMMENT ON COLUMN casino.admission.customer_id IS '고객ID (등록하지 못한 거절자는 비어 있다)';
COMMENT ON COLUMN casino.admission.nationality_code IS '국적코드';
COMMENT ON COLUMN casino.admission.document_type IS '제시신분증 (01 여권, 02 외국인등록증, 03 영주권 증명)';
COMMENT ON COLUMN casino.admission.decision IS '판정 (01 입장, 02 거절)';
COMMENT ON COLUMN casino.admission.deny_reason IS '거절사유 (01 신분 확인 불가, 02 내국인, 03 19세 미만, 04 출입제한자, 05 카지노종사원)';
COMMENT ON COLUMN casino.admission.left_at IS '퇴장일시';
COMMENT ON COLUMN casino.admission.checked_by IS '확인자';

-- 게임기록 : 고객이 한 테이블이나 머신에서 한 게임의 요약(레이팅). 테이블 일마감과 머신 미터의 근거다
CREATE SEQUENCE casino.play_session_session_id_seq;
CREATE TABLE casino.play_session (
    session_id                   bigint NOT NULL DEFAULT nextval('casino.play_session_session_id_seq'),
    business_date                date NOT NULL,
    property_code                char(3) NOT NULL,
    admission_id                 bigint NOT NULL,
    customer_id                  bigint NOT NULL,
    game_code                    varchar(4) NOT NULL,
    table_id                     integer,
    machine_id                   integer,
    started_at                   timestamptz NOT NULL,
    ended_at                     timestamptz NOT NULL,
    avg_bet                      numeric(15,0) NOT NULL,
    turnover                     numeric(15,0) NOT NULL,
    cash_in                      numeric(15,0) NOT NULL,
    chips_in                     numeric(15,0) NOT NULL,
    chips_out                    numeric(15,0) NOT NULL,
    jackpot_amount               numeric(15,0) NOT NULL DEFAULT 0,
    casino_win                   numeric(15,0) GENERATED ALWAYS AS (cash_in + chips_in - chips_out - jackpot_amount) STORED,
    theo_win                     numeric(15,0) NOT NULL,
    point_earned                 integer NOT NULL DEFAULT 0,
    CONSTRAINT pk_play_session PRIMARY KEY (session_id, business_date),
    CONSTRAINT ck_play_session_1 CHECK ((table_id IS NULL) <> (machine_id IS NULL))
) PARTITION BY RANGE (business_date);
ALTER SEQUENCE casino.play_session_session_id_seq OWNED BY casino.play_session.session_id;
COMMENT ON TABLE casino.play_session IS '게임기록 - 고객이 한 테이블이나 머신에서 한 게임의 요약(레이팅). 테이블 일마감과 머신 미터의 근거다';
COMMENT ON COLUMN casino.play_session.session_id IS '게임기록ID';
COMMENT ON COLUMN casino.play_session.business_date IS '영업일자';
COMMENT ON COLUMN casino.play_session.property_code IS '사업장코드';
COMMENT ON COLUMN casino.play_session.admission_id IS '입장ID';
COMMENT ON COLUMN casino.play_session.customer_id IS '고객ID';
COMMENT ON COLUMN casino.play_session.game_code IS '게임코드';
COMMENT ON COLUMN casino.play_session.table_id IS '테이블ID';
COMMENT ON COLUMN casino.play_session.machine_id IS '머신ID';
COMMENT ON COLUMN casino.play_session.started_at IS '시작일시';
COMMENT ON COLUMN casino.play_session.ended_at IS '종료일시';
COMMENT ON COLUMN casino.play_session.avg_bet IS '평균베팅액';
COMMENT ON COLUMN casino.play_session.turnover IS '총베팅액 (머신은 미터의 코인인)';
COMMENT ON COLUMN casino.play_session.cash_in IS '현금투입액 (테이블은 드롭박스에 넣은 현금, 머신은 지폐)';
COMMENT ON COLUMN casino.play_session.chips_in IS '지참액 (테이블은 들고 온 칩스, 머신은 넣은 티켓)';
COMMENT ON COLUMN casino.play_session.chips_out IS '회수액 (테이블은 들고 나간 칩스, 머신은 발권한 티켓)';
COMMENT ON COLUMN casino.play_session.jackpot_amount IS '잭팟지급액 (머신에서 직원이 직접 지급한 금액)';
COMMENT ON COLUMN casino.play_session.casino_win IS '카지노승금';
COMMENT ON COLUMN casino.play_session.theo_win IS '이론매출 (총베팅액 × 하우스에지)';
COMMENT ON COLUMN casino.play_session.point_earned IS '적립포인트';

-- 칩스전표 : 케이지와 테이블 사이의 칩스 이동(필·회수). 딜러, 감독자, 칩스관리직원이 서명한다(영업준칙 제19조)
CREATE TABLE casino.chip_slip (
    slip_id                      bigint NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    slip_no                      varchar(20) NOT NULL,
    business_date                date NOT NULL,
    property_code                char(3) NOT NULL,
    table_id                     integer NOT NULL,
    slip_type                    varchar(2) NOT NULL,
    amount                       numeric(15,0) NOT NULL CHECK (amount > 0),
    issued_at                    timestamptz NOT NULL,
    dealer_name                  varchar(50) NOT NULL,
    supervisor_user_id           varchar(30) NOT NULL,
    cage_user_id                 varchar(30) NOT NULL,
    slip_status                  varchar(2) NOT NULL DEFAULT '01',
    void_reason                  varchar(200),
    voided_by                    varchar(30),
    CONSTRAINT pk_chip_slip PRIMARY KEY (slip_id),
    CONSTRAINT ck_chip_slip_1 CHECK (supervisor_user_id <> cage_user_id),
    CONSTRAINT ck_chip_slip_2 CHECK ((slip_status = '02') = (void_reason IS NOT NULL))
);
COMMENT ON TABLE casino.chip_slip IS '칩스전표 - 케이지와 테이블 사이의 칩스 이동(필·회수). 딜러, 감독자, 칩스관리직원이 서명한다(영업준칙 제19조)';
COMMENT ON COLUMN casino.chip_slip.slip_id IS '전표ID';
COMMENT ON COLUMN casino.chip_slip.slip_no IS '전표번호';
COMMENT ON COLUMN casino.chip_slip.business_date IS '영업일자';
COMMENT ON COLUMN casino.chip_slip.property_code IS '사업장코드';
COMMENT ON COLUMN casino.chip_slip.table_id IS '테이블ID';
COMMENT ON COLUMN casino.chip_slip.slip_type IS '전표구분 (01 필(케이지→테이블), 02 회수(테이블→케이지))';
COMMENT ON COLUMN casino.chip_slip.amount IS '금액';
COMMENT ON COLUMN casino.chip_slip.issued_at IS '발행일시';
COMMENT ON COLUMN casino.chip_slip.dealer_name IS '딜러서명';
COMMENT ON COLUMN casino.chip_slip.supervisor_user_id IS '감독자서명';
COMMENT ON COLUMN casino.chip_slip.cage_user_id IS '칩스관리자서명';
COMMENT ON COLUMN casino.chip_slip.slip_status IS '전표상태 (01 유효, 02 무효(VOID))';
COMMENT ON COLUMN casino.chip_slip.void_reason IS '무효사유';
COMMENT ON COLUMN casino.chip_slip.voided_by IS '무효처리책임자';

-- 테이블일마감 : 테이블별 하루 영업의 개시·마감 칩스와 드롭. 매출은 DB 가 계산하고 사람이 고칠 수 없다
CREATE TABLE casino.table_day (
    table_id                     integer NOT NULL,
    business_date                date NOT NULL,
    property_code                char(3) NOT NULL,
    opening_amount               numeric(15,0) NOT NULL,
    fill_amount                  numeric(15,0) NOT NULL DEFAULT 0,
    credit_amount                numeric(15,0) NOT NULL DEFAULT 0,
    closing_amount               numeric(15,0),
    drop_amount                  numeric(15,0),
    win_amount                   numeric(15,0) GENERATED ALWAYS AS (drop_amount + closing_amount + credit_amount - opening_amount - fill_amount) STORED,
    rated_drop                   numeric(15,0),
    day_status                   varchar(2) NOT NULL DEFAULT '01',
    closed_at                    timestamptz,
    closed_by                    varchar(30),
    remark                       varchar(500),
    CONSTRAINT pk_table_day PRIMARY KEY (table_id, business_date)
);
COMMENT ON TABLE casino.table_day IS '테이블일마감 - 테이블별 하루 영업의 개시·마감 칩스와 드롭. 매출은 DB 가 계산하고 사람이 고칠 수 없다';
COMMENT ON COLUMN casino.table_day.table_id IS '테이블ID';
COMMENT ON COLUMN casino.table_day.business_date IS '영업일자';
COMMENT ON COLUMN casino.table_day.property_code IS '사업장코드';
COMMENT ON COLUMN casino.table_day.opening_amount IS '개시칩스 (전날 마감칩스와 같아야 한다)';
COMMENT ON COLUMN casino.table_day.fill_amount IS '필합계';
COMMENT ON COLUMN casino.table_day.credit_amount IS '회수합계';
COMMENT ON COLUMN casino.table_day.closing_amount IS '마감칩스';
COMMENT ON COLUMN casino.table_day.drop_amount IS '드롭액 (계수실에서 센 드롭박스 현금)';
COMMENT ON COLUMN casino.table_day.win_amount IS '테이블매출 (드롭 + 마감칩스 + 회수 - 개시칩스 - 필)';
COMMENT ON COLUMN casino.table_day.rated_drop IS '기록드롭 (게임기록에 적힌 현금 합계)';
COMMENT ON COLUMN casino.table_day.day_status IS '마감상태 (01 영업중, 02 칩스 마감, 03 계수 완료, 04 확정)';
COMMENT ON COLUMN casino.table_day.closed_at IS '마감일시';
COMMENT ON COLUMN casino.table_day.closed_by IS '마감입력자';
COMMENT ON COLUMN casino.table_day.remark IS '비고';

-- 마감칩스내역 : 테이블 마감 때 액면별로 센 칩스
CREATE TABLE casino.table_day_chip (
    table_id                     integer NOT NULL,
    business_date                date NOT NULL,
    chip_code                    varchar(4) NOT NULL,
    quantity                     integer NOT NULL CHECK (quantity >= 0),
    amount                       numeric(15,0) NOT NULL,
    CONSTRAINT pk_table_day_chip PRIMARY KEY (table_id, business_date, chip_code)
);
COMMENT ON TABLE casino.table_day_chip IS '마감칩스내역 - 테이블 마감 때 액면별로 센 칩스';
COMMENT ON COLUMN casino.table_day_chip.table_id IS '테이블ID';
COMMENT ON COLUMN casino.table_day_chip.business_date IS '영업일자';
COMMENT ON COLUMN casino.table_day_chip.chip_code IS '칩스코드';
COMMENT ON COLUMN casino.table_day_chip.quantity IS '수량';
COMMENT ON COLUMN casino.table_day_chip.amount IS '금액';

-- 계수 : 드롭박스와 머신 현금함 계수. 계산·기록·감독을 서로 다른 세 사람이 맡고, 분리 열쇠와 개봉 열쇠를 나눠 갖는다(영업준칙 제21·22조)
CREATE TABLE casino.count_session (
    count_id                     bigint NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    property_code                char(3) NOT NULL,
    business_date                date NOT NULL,
    count_type                   varchar(2) NOT NULL,
    started_at                   timestamptz NOT NULL,
    ended_at                     timestamptz,
    counter_user_id              varchar(30) NOT NULL,
    recorder_user_id             varchar(30) NOT NULL,
    supervisor_user_id           varchar(30) NOT NULL,
    removal_key_user_id          varchar(30) NOT NULL,
    expected_amount              numeric(15,0) NOT NULL,
    counted_amount               numeric(15,0) NOT NULL,
    count_status                 varchar(2) NOT NULL,
    CONSTRAINT pk_count_session PRIMARY KEY (count_id),
    CONSTRAINT uq_count_session_1 UNIQUE (property_code, business_date, count_type),
    CONSTRAINT ck_count_session_1 CHECK (counter_user_id <> recorder_user_id AND recorder_user_id <> supervisor_user_id AND counter_user_id <> supervisor_user_id),
    CONSTRAINT ck_count_session_2 CHECK (removal_key_user_id NOT IN (counter_user_id, recorder_user_id, supervisor_user_id))
);
COMMENT ON TABLE casino.count_session IS '계수 - 드롭박스와 머신 현금함 계수. 계산·기록·감독을 서로 다른 세 사람이 맡고, 분리 열쇠와 개봉 열쇠를 나눠 갖는다(영업준칙 제21·22조)';
COMMENT ON COLUMN casino.count_session.count_id IS '계수ID';
COMMENT ON COLUMN casino.count_session.property_code IS '사업장코드';
COMMENT ON COLUMN casino.count_session.business_date IS '영업일자';
COMMENT ON COLUMN casino.count_session.count_type IS '계수구분 (01 테이블 드롭박스, 02 머신 현금함)';
COMMENT ON COLUMN casino.count_session.started_at IS '시작일시';
COMMENT ON COLUMN casino.count_session.ended_at IS '종료일시';
COMMENT ON COLUMN casino.count_session.counter_user_id IS '계산담당';
COMMENT ON COLUMN casino.count_session.recorder_user_id IS '집계표작성담당';
COMMENT ON COLUMN casino.count_session.supervisor_user_id IS '감독담당';
COMMENT ON COLUMN casino.count_session.removal_key_user_id IS '분리열쇠담당';
COMMENT ON COLUMN casino.count_session.expected_amount IS '예상금액';
COMMENT ON COLUMN casino.count_session.counted_amount IS '계수금액';
COMMENT ON COLUMN casino.count_session.count_status IS '계수상태 (01 진행중, 02 완료)';

-- 계수내역 : 드롭박스·현금함별 계수 결과(영업준칙 별지 제7호 집계표에 해당)
CREATE TABLE casino.count_line (
    count_id                     bigint NOT NULL,
    line_no                      integer NOT NULL,
    table_id                     integer,
    machine_id                   integer,
    expected_amount              numeric(15,0) NOT NULL,
    counted_amount               numeric(15,0) NOT NULL,
    diff_amount                  numeric(15,0) GENERATED ALWAYS AS (counted_amount - expected_amount) STORED,
    CONSTRAINT pk_count_line PRIMARY KEY (count_id, line_no),
    CONSTRAINT ck_count_line_1 CHECK ((table_id IS NULL) <> (machine_id IS NULL))
);
COMMENT ON TABLE casino.count_line IS '계수내역 - 드롭박스·현금함별 계수 결과(영업준칙 별지 제7호 집계표에 해당)';
COMMENT ON COLUMN casino.count_line.count_id IS '계수ID';
COMMENT ON COLUMN casino.count_line.line_no IS '줄번호';
COMMENT ON COLUMN casino.count_line.table_id IS '테이블ID';
COMMENT ON COLUMN casino.count_line.machine_id IS '머신ID';
COMMENT ON COLUMN casino.count_line.expected_amount IS '예상금액';
COMMENT ON COLUMN casino.count_line.counted_amount IS '계수금액';
COMMENT ON COLUMN casino.count_line.diff_amount IS '차이';

-- 머신일마감 : 머신 관제에서 받은 하루 미터와 현금함 계수액
CREATE TABLE casino.machine_day (
    machine_id                   integer NOT NULL,
    business_date                date NOT NULL,
    property_code                char(3) NOT NULL,
    coin_in                      numeric(15,0) NOT NULL,
    coin_out                     numeric(15,0) NOT NULL,
    bill_in                      numeric(15,0) NOT NULL,
    ticket_in                    numeric(15,0) NOT NULL,
    ticket_out                   numeric(15,0) NOT NULL,
    handpay                      numeric(15,0) NOT NULL,
    win_amount                   numeric(15,0) GENERATED ALWAYS AS (bill_in + ticket_in - ticket_out - handpay) STORED,
    counted_cash                 numeric(15,0),
    coin_in_meter                numeric(18,0) NOT NULL,
    coin_out_meter               numeric(18,0) NOT NULL,
    day_status                   varchar(2) NOT NULL DEFAULT '01',
    CONSTRAINT pk_machine_day PRIMARY KEY (machine_id, business_date)
);
COMMENT ON TABLE casino.machine_day IS '머신일마감 - 머신 관제에서 받은 하루 미터와 현금함 계수액';
COMMENT ON COLUMN casino.machine_day.machine_id IS '머신ID';
COMMENT ON COLUMN casino.machine_day.business_date IS '영업일자';
COMMENT ON COLUMN casino.machine_day.property_code IS '사업장코드';
COMMENT ON COLUMN casino.machine_day.coin_in IS '총베팅액';
COMMENT ON COLUMN casino.machine_day.coin_out IS '총당첨액 (직원 지급 잭팟 포함)';
COMMENT ON COLUMN casino.machine_day.bill_in IS '지폐투입액';
COMMENT ON COLUMN casino.machine_day.ticket_in IS '티켓투입액';
COMMENT ON COLUMN casino.machine_day.ticket_out IS '티켓발권액';
COMMENT ON COLUMN casino.machine_day.handpay IS '직원지급액';
COMMENT ON COLUMN casino.machine_day.win_amount IS '머신매출 (지폐 + 투입티켓 - 발권티켓 - 직원지급. 총베팅액 - 총당첨액과 같아야 한다)';
COMMENT ON COLUMN casino.machine_day.counted_cash IS '현금함계수액';
COMMENT ON COLUMN casino.machine_day.coin_in_meter IS '누적코인인 (머신에 기록된 누적 미터)';
COMMENT ON COLUMN casino.machine_day.coin_out_meter IS '누적코인아웃';
COMMENT ON COLUMN casino.machine_day.day_status IS '마감상태 (01 미터 수신, 03 계수 완료, 04 확정)';

-- 잭팟지급 : 머신에서 바로 지급하지 못해 직원이 확인하고 지급한 당첨금
CREATE TABLE casino.jackpot (
    jackpot_id                   bigint NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    property_code                char(3) NOT NULL,
    machine_id                   integer NOT NULL,
    business_date                date NOT NULL,
    occurred_at                  timestamptz NOT NULL,
    session_id                   bigint,
    customer_id                  bigint NOT NULL,
    amount                       numeric(15,0) NOT NULL,
    paid_at                      timestamptz,
    paid_by                      varchar(30),
    verified_by                  varchar(30),
    jackpot_status               varchar(2) NOT NULL,
    CONSTRAINT pk_jackpot PRIMARY KEY (jackpot_id),
    CONSTRAINT ck_jackpot_1 CHECK (paid_by <> verified_by)
);
COMMENT ON TABLE casino.jackpot IS '잭팟지급 - 머신에서 바로 지급하지 못해 직원이 확인하고 지급한 당첨금';
COMMENT ON COLUMN casino.jackpot.jackpot_id IS '잭팟ID';
COMMENT ON COLUMN casino.jackpot.property_code IS '사업장코드';
COMMENT ON COLUMN casino.jackpot.machine_id IS '머신ID';
COMMENT ON COLUMN casino.jackpot.business_date IS '영업일자';
COMMENT ON COLUMN casino.jackpot.occurred_at IS '발생일시';
COMMENT ON COLUMN casino.jackpot.session_id IS '게임기록ID';
COMMENT ON COLUMN casino.jackpot.customer_id IS '고객ID';
COMMENT ON COLUMN casino.jackpot.amount IS '금액';
COMMENT ON COLUMN casino.jackpot.paid_at IS '지급일시';
COMMENT ON COLUMN casino.jackpot.paid_by IS '지급자';
COMMENT ON COLUMN casino.jackpot.verified_by IS '확인자';
COMMENT ON COLUMN casino.jackpot.jackpot_status IS '지급상태 (01 지급 대기, 02 지급 완료)';

-- 카지노일마감 : 사업장별 하루 카지노 매출. 확정하면 기금·세금·전표의 기준이 된다
CREATE TABLE casino.casino_day (
    property_code                char(3) NOT NULL,
    business_date                date NOT NULL,
    close_status                 varchar(2) NOT NULL DEFAULT '01',
    table_count                  integer NOT NULL DEFAULT 0,
    machine_count                integer NOT NULL DEFAULT 0,
    visitor_count                integer NOT NULL DEFAULT 0,
    denied_count                 integer NOT NULL DEFAULT 0,
    table_drop                   numeric(15,0) NOT NULL DEFAULT 0,
    booth_drop                   numeric(15,0) NOT NULL DEFAULT 0,
    table_win                    numeric(15,0) NOT NULL DEFAULT 0,
    machine_drop                 numeric(15,0) NOT NULL DEFAULT 0,
    machine_win                  numeric(15,0) NOT NULL DEFAULT 0,
    total_win                    numeric(15,0) GENERATED ALWAYS AS (table_win + machine_win) STORED,
    confirmed_at                 timestamptz,
    confirmed_by                 varchar(30),
    CONSTRAINT pk_casino_day PRIMARY KEY (property_code, business_date)
);
COMMENT ON TABLE casino.casino_day IS '카지노일마감 - 사업장별 하루 카지노 매출. 확정하면 기금·세금·전표의 기준이 된다';
COMMENT ON COLUMN casino.casino_day.property_code IS '사업장코드';
COMMENT ON COLUMN casino.casino_day.business_date IS '영업일자';
COMMENT ON COLUMN casino.casino_day.close_status IS '마감상태 (01 영업중, 02 마감 입력중, 03 확정)';
COMMENT ON COLUMN casino.casino_day.table_count IS '가동테이블수';
COMMENT ON COLUMN casino.casino_day.machine_count IS '가동머신수';
COMMENT ON COLUMN casino.casino_day.visitor_count IS '입장객수';
COMMENT ON COLUMN casino.casino_day.denied_count IS '입장거절수';
COMMENT ON COLUMN casino.casino_day.table_drop IS '테이블드롭';
COMMENT ON COLUMN casino.casino_day.booth_drop IS '칩스교환대드롭';
COMMENT ON COLUMN casino.casino_day.table_win IS '테이블매출';
COMMENT ON COLUMN casino.casino_day.machine_drop IS '머신투입현금';
COMMENT ON COLUMN casino.casino_day.machine_win IS '머신매출';
COMMENT ON COLUMN casino.casino_day.total_win IS '총매출액 (고객에게 받은 총금액 - 고객에게 준 총금액)';
COMMENT ON COLUMN casino.casino_day.confirmed_at IS '확정일시';
COMMENT ON COLUMN casino.casino_day.confirmed_by IS '확정자';

-- 마감차이 : 마감에서 예상과 실제가 다른 건. 사유를 적어야 마감을 확정할 수 있다
CREATE TABLE casino.variance (
    variance_id                  bigint NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    property_code                char(3) NOT NULL,
    business_date                date NOT NULL,
    variance_type                varchar(2) NOT NULL,
    table_id                     integer,
    machine_id                   integer,
    expected_amount              numeric(15,0) NOT NULL,
    actual_amount                numeric(15,0) NOT NULL,
    diff_amount                  numeric(15,0) GENERATED ALWAYS AS (actual_amount - expected_amount) STORED,
    reason_code                  varchar(2),
    explanation                  varchar(500),
    variance_status              varchar(2) NOT NULL DEFAULT '01',
    explained_by                 varchar(30),
    explained_at                 timestamptz,
    CONSTRAINT pk_variance PRIMARY KEY (variance_id)
);
COMMENT ON TABLE casino.variance IS '마감차이 - 마감에서 예상과 실제가 다른 건. 사유를 적어야 마감을 확정할 수 있다';
COMMENT ON COLUMN casino.variance.variance_id IS '차이ID';
COMMENT ON COLUMN casino.variance.property_code IS '사업장코드';
COMMENT ON COLUMN casino.variance.business_date IS '영업일자';
COMMENT ON COLUMN casino.variance.variance_type IS '차이구분 (01 드롭 계수, 02 머신 현금함, 03 케이지 현금, 04 케이지 칩스, 05 개시·마감 칩스)';
COMMENT ON COLUMN casino.variance.table_id IS '테이블ID';
COMMENT ON COLUMN casino.variance.machine_id IS '머신ID';
COMMENT ON COLUMN casino.variance.expected_amount IS '예상금액';
COMMENT ON COLUMN casino.variance.actual_amount IS '실제금액';
COMMENT ON COLUMN casino.variance.diff_amount IS '차이';
COMMENT ON COLUMN casino.variance.reason_code IS '사유 (01 권종 분류 착오, 02 전표 누락, 03 계수 착오, 04 장비 오류, 05 고객 분쟁 지급, 09 원인 조사중)';
COMMENT ON COLUMN casino.variance.explanation IS '설명';
COMMENT ON COLUMN casino.variance.variance_status IS '처리상태 (01 사유 미입력, 02 소명, 03 서베일런스 확인중, 04 종결)';
COMMENT ON COLUMN casino.variance.explained_by IS '소명자';
COMMENT ON COLUMN casino.variance.explained_at IS '소명일시';

-- ============================== cage (케이지) ==============================
-- 환율 : 날마다 받는 고시환율과 카지노 적용환율
CREATE TABLE cage.fx_rate (
    rate_date                    date NOT NULL,
    currency_code                char(3) NOT NULL,
    base_rate                    numeric(12,4) NOT NULL,
    buy_rate                     numeric(12,4) NOT NULL,
    sell_rate                    numeric(12,4) NOT NULL,
    CONSTRAINT pk_fx_rate PRIMARY KEY (rate_date, currency_code)
);
COMMENT ON TABLE cage.fx_rate IS '환율 - 날마다 받는 고시환율과 카지노 적용환율';
COMMENT ON COLUMN cage.fx_rate.rate_date IS '기준일';
COMMENT ON COLUMN cage.fx_rate.currency_code IS '통화코드';
COMMENT ON COLUMN cage.fx_rate.base_rate IS '매매기준율 (외화 1단위의 원화 금액)';
COMMENT ON COLUMN cage.fx_rate.buy_rate IS '매입율 (고객에게서 외화를 살 때)';
COMMENT ON COLUMN cage.fx_rate.sell_rate IS '매도율 (고객에게 외화를 팔 때)';

-- 케이지거래 : 환전, 칩스 교환, 티켓 지급, 크레딧. 현금과 칩스의 증감을 함께 적어 시재와 맞춘다
CREATE SEQUENCE cage.cage_transaction_txn_id_seq;
CREATE TABLE cage.cage_transaction (
    txn_id                       bigint NOT NULL DEFAULT nextval('cage.cage_transaction_txn_id_seq'),
    business_date                date NOT NULL,
    property_code                char(3) NOT NULL,
    txn_at                       timestamptz NOT NULL,
    txn_type                     varchar(2) NOT NULL,
    customer_id                  bigint NOT NULL,
    admission_id                 bigint,
    currency_code                char(3) NOT NULL DEFAULT 'KRW',
    foreign_amount               numeric(15,2),
    fx_rate                      numeric(12,4),
    usd_amount                   numeric(15,2),
    cash_in                      numeric(15,0) NOT NULL DEFAULT 0,
    cash_out                     numeric(15,0) NOT NULL DEFAULT 0,
    chip_in                      numeric(15,0) NOT NULL DEFAULT 0,
    chip_out                     numeric(15,0) NOT NULL DEFAULT 0,
    reference_id                 bigint,
    kyc_checked_yn               char(1) NOT NULL,
    cashier_user_id              varchar(30) NOT NULL,
    txn_status                   varchar(2) NOT NULL DEFAULT '01',
    CONSTRAINT pk_cage_transaction PRIMARY KEY (txn_id, business_date)
) PARTITION BY RANGE (business_date);
ALTER SEQUENCE cage.cage_transaction_txn_id_seq OWNED BY cage.cage_transaction.txn_id;
COMMENT ON TABLE cage.cage_transaction IS '케이지거래 - 환전, 칩스 교환, 티켓 지급, 크레딧. 현금과 칩스의 증감을 함께 적어 시재와 맞춘다';
COMMENT ON COLUMN cage.cage_transaction.txn_id IS '거래ID';
COMMENT ON COLUMN cage.cage_transaction.business_date IS '영업일자';
COMMENT ON COLUMN cage.cage_transaction.property_code IS '사업장코드';
COMMENT ON COLUMN cage.cage_transaction.txn_at IS '거래일시';
COMMENT ON COLUMN cage.cage_transaction.txn_type IS '거래구분 (01 외화 매입, 02 외화 매도, 03 칩스 교환, 04 티켓 지급, 05 크레딧 발행, 06 크레딧 상환, 07 칩스 판매, 08 잭팟 지급)';
COMMENT ON COLUMN cage.cage_transaction.customer_id IS '고객ID';
COMMENT ON COLUMN cage.cage_transaction.admission_id IS '입장ID';
COMMENT ON COLUMN cage.cage_transaction.currency_code IS '통화코드';
COMMENT ON COLUMN cage.cage_transaction.foreign_amount IS '외화금액';
COMMENT ON COLUMN cage.cage_transaction.fx_rate IS '적용환율';
COMMENT ON COLUMN cage.cage_transaction.usd_amount IS '미화환산액 (1만달러 고객확인 판단에 쓴다)';
COMMENT ON COLUMN cage.cage_transaction.cash_in IS '받은현금';
COMMENT ON COLUMN cage.cage_transaction.cash_out IS '준현금';
COMMENT ON COLUMN cage.cage_transaction.chip_in IS '받은칩스';
COMMENT ON COLUMN cage.cage_transaction.chip_out IS '준칩스';
COMMENT ON COLUMN cage.cage_transaction.reference_id IS '관련번호 (티켓, 크레딧, 잭팟의 ID)';
COMMENT ON COLUMN cage.cage_transaction.kyc_checked_yn IS '고객확인여부';
COMMENT ON COLUMN cage.cage_transaction.cashier_user_id IS '출납원';
COMMENT ON COLUMN cage.cage_transaction.txn_status IS '거래상태 (01 정상, 02 취소)';

-- 크레딧한도 : 고객별 크레딧(신용 칩스) 한도
CREATE TABLE cage.credit_line (
    customer_id                  bigint NOT NULL,
    limit_amount                 numeric(15,0) NOT NULL CHECK (limit_amount > 0),
    approved_by                  varchar(30) NOT NULL,
    approved_date                date NOT NULL,
    review_date                  date NOT NULL,
    line_status                  varchar(2) NOT NULL DEFAULT '01',
    CONSTRAINT pk_credit_line PRIMARY KEY (customer_id)
);
COMMENT ON TABLE cage.credit_line IS '크레딧한도 - 고객별 크레딧(신용 칩스) 한도';
COMMENT ON COLUMN cage.credit_line.customer_id IS '고객ID';
COMMENT ON COLUMN cage.credit_line.limit_amount IS '한도';
COMMENT ON COLUMN cage.credit_line.approved_by IS '승인자';
COMMENT ON COLUMN cage.credit_line.approved_date IS '승인일';
COMMENT ON COLUMN cage.credit_line.review_date IS '재심사일';
COMMENT ON COLUMN cage.credit_line.line_status IS '한도상태 (01 유효, 02 정지)';

-- 크레딧전표 : 크레딧으로 내준 칩스와 상환
CREATE TABLE cage.marker (
    marker_id                    bigint NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    marker_no                    varchar(20) NOT NULL,
    customer_id                  bigint NOT NULL,
    property_code                char(3) NOT NULL,
    issued_date                  date NOT NULL,
    amount                       numeric(15,0) NOT NULL,
    due_date                     date NOT NULL,
    settled_amount               numeric(15,0) NOT NULL DEFAULT 0,
    settled_date                 date,
    marker_status                varchar(2) NOT NULL,
    issued_by                    varchar(30) NOT NULL,
    approved_by                  varchar(30) NOT NULL,
    CONSTRAINT pk_marker PRIMARY KEY (marker_id),
    CONSTRAINT ck_marker_1 CHECK (settled_amount <= amount),
    CONSTRAINT ck_marker_2 CHECK (issued_by <> approved_by)
);
COMMENT ON TABLE cage.marker IS '크레딧전표 - 크레딧으로 내준 칩스와 상환';
COMMENT ON COLUMN cage.marker.marker_id IS '크레딧ID';
COMMENT ON COLUMN cage.marker.marker_no IS '크레딧번호';
COMMENT ON COLUMN cage.marker.customer_id IS '고객ID';
COMMENT ON COLUMN cage.marker.property_code IS '사업장코드';
COMMENT ON COLUMN cage.marker.issued_date IS '발행일';
COMMENT ON COLUMN cage.marker.amount IS '발행금액';
COMMENT ON COLUMN cage.marker.due_date IS '상환기한';
COMMENT ON COLUMN cage.marker.settled_amount IS '상환금액';
COMMENT ON COLUMN cage.marker.settled_date IS '상환완료일';
COMMENT ON COLUMN cage.marker.marker_status IS '크레딧상태 (01 미상환, 02 상환, 03 연체)';
COMMENT ON COLUMN cage.marker.issued_by IS '발행자';
COMMENT ON COLUMN cage.marker.approved_by IS '승인자';

-- 케이지일마감 : 케이지의 현금·칩스 시재. 예상 시재와 실사 시재의 차이가 과부족이다
CREATE TABLE cage.cage_day (
    property_code                char(3) NOT NULL,
    business_date                date NOT NULL,
    opening_cash                 numeric(15,0) NOT NULL,
    cash_in                      numeric(15,0) NOT NULL DEFAULT 0,
    cash_out                     numeric(15,0) NOT NULL DEFAULT 0,
    count_in                     numeric(15,0) NOT NULL DEFAULT 0,
    bank_in                      numeric(15,0) NOT NULL DEFAULT 0,
    bank_out                     numeric(15,0) NOT NULL DEFAULT 0,
    expected_cash                numeric(15,0) GENERATED ALWAYS AS (opening_cash + cash_in - cash_out + count_in + bank_in - bank_out) STORED,
    counted_cash                 numeric(15,0),
    opening_chip                 numeric(15,0) NOT NULL,
    chip_in                      numeric(15,0) NOT NULL DEFAULT 0,
    chip_out                     numeric(15,0) NOT NULL DEFAULT 0,
    expected_chip                numeric(15,0) GENERATED ALWAYS AS (opening_chip + chip_in - chip_out) STORED,
    counted_chip                 numeric(15,0),
    day_status                   varchar(2) NOT NULL DEFAULT '01',
    counted_by                   varchar(30),
    verified_by                  varchar(30),
    counted_at                   timestamptz,
    CONSTRAINT pk_cage_day PRIMARY KEY (property_code, business_date),
    CONSTRAINT ck_cage_day_1 CHECK (counted_by <> verified_by)
);
COMMENT ON TABLE cage.cage_day IS '케이지일마감 - 케이지의 현금·칩스 시재. 예상 시재와 실사 시재의 차이가 과부족이다';
COMMENT ON COLUMN cage.cage_day.property_code IS '사업장코드';
COMMENT ON COLUMN cage.cage_day.business_date IS '영업일자';
COMMENT ON COLUMN cage.cage_day.opening_cash IS '개시현금';
COMMENT ON COLUMN cage.cage_day.cash_in IS '입금';
COMMENT ON COLUMN cage.cage_day.cash_out IS '출금';
COMMENT ON COLUMN cage.cage_day.count_in IS '계수실인계액 (드롭박스와 머신 현금함에서 넘겨받은 현금)';
COMMENT ON COLUMN cage.cage_day.bank_in IS '은행인출액';
COMMENT ON COLUMN cage.cage_day.bank_out IS '은행예치액';
COMMENT ON COLUMN cage.cage_day.expected_cash IS '예상현금';
COMMENT ON COLUMN cage.cage_day.counted_cash IS '실사현금';
COMMENT ON COLUMN cage.cage_day.opening_chip IS '개시칩스';
COMMENT ON COLUMN cage.cage_day.chip_in IS '칩스입고 (고객 교환과 테이블 회수)';
COMMENT ON COLUMN cage.cage_day.chip_out IS '칩스출고 (필, 크레딧, 칩스 판매)';
COMMENT ON COLUMN cage.cage_day.expected_chip IS '예상칩스';
COMMENT ON COLUMN cage.cage_day.counted_chip IS '실사칩스';
COMMENT ON COLUMN cage.cage_day.day_status IS '마감상태 (01 영업중, 02 실사 완료, 04 확정)';
COMMENT ON COLUMN cage.cage_day.counted_by IS '실사자';
COMMENT ON COLUMN cage.cage_day.verified_by IS '확인자';
COMMENT ON COLUMN cage.cage_day.counted_at IS '실사일시';

-- 시재실사내역 : 권종·칩스 액면별로 센 시재
CREATE TABLE cage.cage_count (
    property_code                char(3) NOT NULL,
    business_date                date NOT NULL,
    item_type                    varchar(2) NOT NULL,
    face_value                   numeric(15,0) NOT NULL,
    quantity                     integer NOT NULL CHECK (quantity >= 0),
    amount                       numeric(15,0) NOT NULL,
    CONSTRAINT pk_cage_count PRIMARY KEY (property_code, business_date, item_type, face_value)
);
COMMENT ON TABLE cage.cage_count IS '시재실사내역 - 권종·칩스 액면별로 센 시재';
COMMENT ON COLUMN cage.cage_count.property_code IS '사업장코드';
COMMENT ON COLUMN cage.cage_count.business_date IS '영업일자';
COMMENT ON COLUMN cage.cage_count.item_type IS '실사구분 (01 원화 지폐, 02 칩스)';
COMMENT ON COLUMN cage.cage_count.face_value IS '액면가';
COMMENT ON COLUMN cage.cage_count.quantity IS '수량';
COMMENT ON COLUMN cage.cage_count.amount IS '금액';

-- ============================== tito (티켓) ==============================
-- 무인교환기 : 티켓을 현금으로 바꿔 주는 기기
CREATE TABLE tito.kiosk (
    kiosk_id                     integer NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    property_code                char(3) NOT NULL,
    kiosk_no                     varchar(10) NOT NULL,
    max_payout                   numeric(15,0) NOT NULL,
    floor_x                      smallint NOT NULL,
    floor_y                      smallint NOT NULL,
    kiosk_status                 varchar(2) NOT NULL DEFAULT '01',
    CONSTRAINT pk_kiosk PRIMARY KEY (kiosk_id),
    CONSTRAINT uq_kiosk_1 UNIQUE (property_code, kiosk_no)
);
COMMENT ON TABLE tito.kiosk IS '무인교환기 - 티켓을 현금으로 바꿔 주는 기기';
COMMENT ON COLUMN tito.kiosk.kiosk_id IS '교환기ID';
COMMENT ON COLUMN tito.kiosk.property_code IS '사업장코드';
COMMENT ON COLUMN tito.kiosk.kiosk_no IS '교환기번호';
COMMENT ON COLUMN tito.kiosk.max_payout IS '1회지급한도';
COMMENT ON COLUMN tito.kiosk.floor_x IS '배치X';
COMMENT ON COLUMN tito.kiosk.floor_y IS '배치Y';
COMMENT ON COLUMN tito.kiosk.kiosk_status IS '기기상태 (01 운영, 02 점검중)';

-- 티켓 : 머신이 현금 대신 내주는 바코드 티켓. 한 번만 쓸 수 있다
CREATE TABLE tito.ticket (
    ticket_id                    bigint NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    validation_no                char(18) NOT NULL,
    property_code                char(3) NOT NULL,
    machine_id                   integer NOT NULL,
    business_date                date NOT NULL,
    issued_at                    timestamptz NOT NULL,
    session_id                   bigint,
    customer_id                  bigint,
    amount                       numeric(15,0) NOT NULL CHECK (amount > 0),
    valid_until                  date NOT NULL,
    ticket_status                varchar(2) NOT NULL DEFAULT '01',
    redeem_type                  varchar(2),
    redeem_device_id             bigint,
    redeemed_at                  timestamptz,
    redeemed_date                date,
    CONSTRAINT pk_ticket PRIMARY KEY (ticket_id),
    CONSTRAINT ck_ticket_1 CHECK ((ticket_status = '02') = (redeemed_date IS NOT NULL))
);
COMMENT ON TABLE tito.ticket IS '티켓 - 머신이 현금 대신 내주는 바코드 티켓. 한 번만 쓸 수 있다';
COMMENT ON COLUMN tito.ticket.ticket_id IS '티켓ID';
COMMENT ON COLUMN tito.ticket.validation_no IS '검증번호 (사업장 2 + 연중일 3 + 난수 12 + 검사숫자 1)';
COMMENT ON COLUMN tito.ticket.property_code IS '사업장코드';
COMMENT ON COLUMN tito.ticket.machine_id IS '발권머신ID';
COMMENT ON COLUMN tito.ticket.business_date IS '발권영업일';
COMMENT ON COLUMN tito.ticket.issued_at IS '발권일시';
COMMENT ON COLUMN tito.ticket.session_id IS '게임기록ID';
COMMENT ON COLUMN tito.ticket.customer_id IS '고객ID';
COMMENT ON COLUMN tito.ticket.amount IS '금액';
COMMENT ON COLUMN tito.ticket.valid_until IS '유효일';
COMMENT ON COLUMN tito.ticket.ticket_status IS '티켓상태 (01 미사용, 02 회수, 03 만료, 04 무효)';
COMMENT ON COLUMN tito.ticket.redeem_type IS '회수구분 (01 케이지, 02 무인교환기, 03 머신 투입)';
COMMENT ON COLUMN tito.ticket.redeem_device_id IS '회수기기ID (교환기ID 또는 머신ID)';
COMMENT ON COLUMN tito.ticket.redeemed_at IS '회수일시';
COMMENT ON COLUMN tito.ticket.redeemed_date IS '회수영업일';

-- 티켓이력 : 티켓의 발권·조회·지급·거절 기록. 고치거나 지울 수 없다
CREATE SEQUENCE tito.ticket_event_event_id_seq;
CREATE TABLE tito.ticket_event (
    event_id                     bigint NOT NULL DEFAULT nextval('tito.ticket_event_event_id_seq'),
    event_at                     timestamptz NOT NULL,
    ticket_id                    bigint,
    validation_no                char(18) NOT NULL,
    event_type                   varchar(2) NOT NULL,
    device_type                  varchar(2) NOT NULL,
    device_id                    bigint,
    user_id                      varchar(30),
    message                      varchar(200),
    CONSTRAINT pk_ticket_event PRIMARY KEY (event_id, event_at)
) PARTITION BY RANGE (event_at);
ALTER SEQUENCE tito.ticket_event_event_id_seq OWNED BY tito.ticket_event.event_id;
COMMENT ON TABLE tito.ticket_event IS '티켓이력 - 티켓의 발권·조회·지급·거절 기록. 고치거나 지울 수 없다';
COMMENT ON COLUMN tito.ticket_event.event_id IS '이력ID';
COMMENT ON COLUMN tito.ticket_event.event_at IS '발생일시';
COMMENT ON COLUMN tito.ticket_event.ticket_id IS '티켓ID';
COMMENT ON COLUMN tito.ticket_event.validation_no IS '검증번호';
COMMENT ON COLUMN tito.ticket_event.event_type IS '이력구분 (01 발권, 02 지급, 03 머신 투입, 04 만료, 05 무효, 06 지급 거절)';
COMMENT ON COLUMN tito.ticket_event.device_type IS '기기구분 (01 머신, 02 케이지, 03 무인교환기, 04 시스템)';
COMMENT ON COLUMN tito.ticket_event.device_id IS '기기ID';
COMMENT ON COLUMN tito.ticket_event.user_id IS '처리자';
COMMENT ON COLUMN tito.ticket_event.message IS '내용';

-- ============================== hotel (호텔) ==============================
-- 객실유형 : 객실 유형과 기준 요금
CREATE TABLE hotel.room_type (
    room_type_id                 integer NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    property_code                char(3) NOT NULL,
    type_code                    varchar(4) NOT NULL,
    type_name                    varchar(50) NOT NULL,
    room_area                    numeric(6,1) NOT NULL,
    max_guests                   smallint NOT NULL,
    bed_type                     varchar(50) NOT NULL,
    view_name                    varchar(50) NOT NULL,
    base_rate                    numeric(15,0) NOT NULL,
    description                  varchar(500) NOT NULL,
    sort_order                   smallint NOT NULL,
    CONSTRAINT pk_room_type PRIMARY KEY (room_type_id),
    CONSTRAINT uq_room_type_1 UNIQUE (property_code, type_code)
);
COMMENT ON TABLE hotel.room_type IS '객실유형 - 객실 유형과 기준 요금';
COMMENT ON COLUMN hotel.room_type.room_type_id IS '객실유형ID';
COMMENT ON COLUMN hotel.room_type.property_code IS '사업장코드';
COMMENT ON COLUMN hotel.room_type.type_code IS '유형코드';
COMMENT ON COLUMN hotel.room_type.type_name IS '유형명';
COMMENT ON COLUMN hotel.room_type.room_area IS '면적 (㎡)';
COMMENT ON COLUMN hotel.room_type.max_guests IS '최대인원';
COMMENT ON COLUMN hotel.room_type.bed_type IS '침대';
COMMENT ON COLUMN hotel.room_type.view_name IS '전망';
COMMENT ON COLUMN hotel.room_type.base_rate IS '기준요금 (수요지수 1.000 인 날의 1박 요금(부가세 별도))';
COMMENT ON COLUMN hotel.room_type.description IS '소개';
COMMENT ON COLUMN hotel.room_type.sort_order IS '정렬순서';

-- 객실 : 객실별 현재 상태
CREATE TABLE hotel.room (
    room_id                      integer NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    property_code                char(3) NOT NULL,
    room_type_id                 integer NOT NULL,
    room_no                      varchar(6) NOT NULL,
    floor_no                     smallint NOT NULL,
    room_status                  varchar(2) NOT NULL DEFAULT '01',
    status_changed_at            timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT pk_room PRIMARY KEY (room_id),
    CONSTRAINT uq_room_1 UNIQUE (property_code, room_no)
);
COMMENT ON TABLE hotel.room IS '객실 - 객실별 현재 상태';
COMMENT ON COLUMN hotel.room.room_id IS '객실ID';
COMMENT ON COLUMN hotel.room.property_code IS '사업장코드';
COMMENT ON COLUMN hotel.room.room_type_id IS '객실유형ID';
COMMENT ON COLUMN hotel.room.room_no IS '객실번호';
COMMENT ON COLUMN hotel.room.floor_no IS '층';
COMMENT ON COLUMN hotel.room.room_status IS '객실상태 (01 공실(정비 완료), 02 공실(정비 필요), 03 투숙, 04 판매 중지)';
COMMENT ON COLUMN hotel.room.status_changed_at IS '상태변경일시';

-- 일자별요금 : 객실유형·날짜별 판매 요금
CREATE TABLE hotel.rate_calendar (
    room_type_id                 integer NOT NULL,
    stay_date                    date NOT NULL,
    rate_amount                  numeric(15,0) NOT NULL,
    closed_yn                    char(1) NOT NULL DEFAULT 'N',
    CONSTRAINT pk_rate_calendar PRIMARY KEY (room_type_id, stay_date)
);
COMMENT ON TABLE hotel.rate_calendar IS '일자별요금 - 객실유형·날짜별 판매 요금';
COMMENT ON COLUMN hotel.rate_calendar.room_type_id IS '객실유형ID';
COMMENT ON COLUMN hotel.rate_calendar.stay_date IS '숙박일';
COMMENT ON COLUMN hotel.rate_calendar.rate_amount IS '1박요금 (부가세 별도)';
COMMENT ON COLUMN hotel.rate_calendar.closed_yn IS '판매중지여부';

-- 예약 : 객실 예약
CREATE TABLE hotel.reservation (
    reservation_id               bigint NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    reservation_no               varchar(16) NOT NULL,
    property_code                char(3) NOT NULL,
    room_type_id                 integer NOT NULL,
    customer_id                  bigint NOT NULL,
    arrival_date                 date NOT NULL,
    departure_date               date NOT NULL,
    guest_count                  smallint NOT NULL DEFAULT 2,
    channel_code                 varchar(2) NOT NULL,
    room_amount                  numeric(15,0) NOT NULL,
    discount_rate                numeric(5,3) NOT NULL DEFAULT 0,
    comp_id                      bigint,
    booked_at                    timestamptz NOT NULL,
    reservation_status           varchar(2) NOT NULL,
    cancelled_at                 timestamptz,
    request_note                 varchar(500),
    external_no                  varchar(30),
    CONSTRAINT pk_reservation PRIMARY KEY (reservation_id),
    CONSTRAINT ck_reservation_1 CHECK (departure_date > arrival_date)
);
COMMENT ON TABLE hotel.reservation IS '예약 - 객실 예약';
COMMENT ON COLUMN hotel.reservation.reservation_id IS '예약ID';
COMMENT ON COLUMN hotel.reservation.reservation_no IS '예약번호';
COMMENT ON COLUMN hotel.reservation.property_code IS '사업장코드';
COMMENT ON COLUMN hotel.reservation.room_type_id IS '객실유형ID';
COMMENT ON COLUMN hotel.reservation.customer_id IS '고객ID';
COMMENT ON COLUMN hotel.reservation.arrival_date IS '도착일';
COMMENT ON COLUMN hotel.reservation.departure_date IS '출발일';
COMMENT ON COLUMN hotel.reservation.guest_count IS '인원';
COMMENT ON COLUMN hotel.reservation.channel_code IS '예약채널 (01 홈페이지, 02 전화, 03 온라인여행사, 04 여행사, 05 카지노 콤프, 06 현장)';
COMMENT ON COLUMN hotel.reservation.room_amount IS '객실료합계 (부가세 별도)';
COMMENT ON COLUMN hotel.reservation.discount_rate IS '할인율';
COMMENT ON COLUMN hotel.reservation.comp_id IS '콤프ID';
COMMENT ON COLUMN hotel.reservation.booked_at IS '예약일시';
COMMENT ON COLUMN hotel.reservation.reservation_status IS '예약상태 (01 예약, 02 투숙, 03 퇴실, 04 취소, 05 노쇼)';
COMMENT ON COLUMN hotel.reservation.cancelled_at IS '취소일시';
COMMENT ON COLUMN hotel.reservation.request_note IS '요청사항';
COMMENT ON COLUMN hotel.reservation.external_no IS '외부예약번호 (온라인여행사 예약번호)';

-- 투숙 : 체크인부터 체크아웃까지
CREATE TABLE hotel.stay (
    stay_id                      bigint NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    reservation_id               bigint NOT NULL,
    property_code                char(3) NOT NULL,
    room_id                      integer NOT NULL,
    customer_id                  bigint NOT NULL,
    check_in_date                date NOT NULL,
    planned_departure_date       date NOT NULL,
    check_in_at                  timestamptz NOT NULL,
    check_out_date               date,
    check_out_at                 timestamptz,
    stay_status                  varchar(2) NOT NULL,
    checked_in_by                varchar(30) NOT NULL,
    checked_out_by               varchar(30),
    CONSTRAINT pk_stay PRIMARY KEY (stay_id)
);
COMMENT ON TABLE hotel.stay IS '투숙 - 체크인부터 체크아웃까지';
COMMENT ON COLUMN hotel.stay.stay_id IS '투숙ID';
COMMENT ON COLUMN hotel.stay.reservation_id IS '예약ID';
COMMENT ON COLUMN hotel.stay.property_code IS '사업장코드';
COMMENT ON COLUMN hotel.stay.room_id IS '객실ID';
COMMENT ON COLUMN hotel.stay.customer_id IS '고객ID';
COMMENT ON COLUMN hotel.stay.check_in_date IS '입실영업일';
COMMENT ON COLUMN hotel.stay.planned_departure_date IS '퇴실예정일';
COMMENT ON COLUMN hotel.stay.check_in_at IS '입실일시';
COMMENT ON COLUMN hotel.stay.check_out_date IS '퇴실영업일';
COMMENT ON COLUMN hotel.stay.check_out_at IS '퇴실일시';
COMMENT ON COLUMN hotel.stay.stay_status IS '투숙상태 (01 투숙중, 02 퇴실)';
COMMENT ON COLUMN hotel.stay.checked_in_by IS '입실처리자';
COMMENT ON COLUMN hotel.stay.checked_out_by IS '퇴실처리자';

-- 고객계정 : 투숙객 앞으로 청구할 금액을 모으는 계정
CREATE TABLE hotel.folio (
    folio_id                     bigint NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    folio_no                     varchar(16) NOT NULL,
    reservation_id               bigint NOT NULL,
    stay_id                      bigint,
    property_code                char(3) NOT NULL,
    customer_id                  bigint NOT NULL,
    opened_date                  date NOT NULL,
    closed_date                  date,
    folio_status                 varchar(2) NOT NULL,
    CONSTRAINT pk_folio PRIMARY KEY (folio_id)
);
COMMENT ON TABLE hotel.folio IS '고객계정 - 투숙객 앞으로 청구할 금액을 모으는 계정';
COMMENT ON COLUMN hotel.folio.folio_id IS '고객계정ID';
COMMENT ON COLUMN hotel.folio.folio_no IS '고객계정번호';
COMMENT ON COLUMN hotel.folio.reservation_id IS '예약ID';
COMMENT ON COLUMN hotel.folio.stay_id IS '투숙ID (노쇼 위약금 계정은 비어 있다)';
COMMENT ON COLUMN hotel.folio.property_code IS '사업장코드';
COMMENT ON COLUMN hotel.folio.customer_id IS '고객ID';
COMMENT ON COLUMN hotel.folio.opened_date IS '개설일';
COMMENT ON COLUMN hotel.folio.closed_date IS '정산일';
COMMENT ON COLUMN hotel.folio.folio_status IS '계정상태 (01 열림, 02 정산 완료)';

-- 고객계정내역 : 객실료·이용료(+)와 결제(-). 객실료는 야간감사가 날마다 올린다
CREATE SEQUENCE hotel.folio_line_line_id_seq;
CREATE TABLE hotel.folio_line (
    line_id                      bigint NOT NULL DEFAULT nextval('hotel.folio_line_line_id_seq'),
    business_date                date NOT NULL,
    folio_id                     bigint NOT NULL,
    property_code                char(3) NOT NULL,
    line_type                    varchar(2) NOT NULL,
    description                  varchar(200) NOT NULL,
    net_amount                   numeric(15,0) NOT NULL,
    vat_amount                   numeric(15,0) NOT NULL DEFAULT 0,
    amount                       numeric(15,0) GENERATED ALWAYS AS (net_amount + vat_amount) STORED,
    posted_at                    timestamptz NOT NULL,
    posted_by                    varchar(30) NOT NULL,
    source_id                    bigint,
    CONSTRAINT pk_folio_line PRIMARY KEY (line_id, business_date)
) PARTITION BY RANGE (business_date);
ALTER SEQUENCE hotel.folio_line_line_id_seq OWNED BY hotel.folio_line.line_id;
COMMENT ON TABLE hotel.folio_line IS '고객계정내역 - 객실료·이용료(+)와 결제(-). 객실료는 야간감사가 날마다 올린다';
COMMENT ON COLUMN hotel.folio_line.line_id IS '내역ID';
COMMENT ON COLUMN hotel.folio_line.business_date IS '영업일자';
COMMENT ON COLUMN hotel.folio_line.folio_id IS '고객계정ID';
COMMENT ON COLUMN hotel.folio_line.property_code IS '사업장코드';
COMMENT ON COLUMN hotel.folio_line.line_type IS '내역구분 (01 객실료, 02 식음, 03 부대시설, 04 미니바·기타, 05 노쇼 위약금, 11 카드 결제, 12 현금 결제, 13 콤프 정산, 14 포인트 결제)';
COMMENT ON COLUMN hotel.folio_line.description IS '내용';
COMMENT ON COLUMN hotel.folio_line.net_amount IS '공급가액';
COMMENT ON COLUMN hotel.folio_line.vat_amount IS '부가세';
COMMENT ON COLUMN hotel.folio_line.amount IS '금액 (청구는 양수, 결제는 음수)';
COMMENT ON COLUMN hotel.folio_line.posted_at IS '기록일시';
COMMENT ON COLUMN hotel.folio_line.posted_by IS '기록자 (야간감사가 올린 줄은 NIGHT_AUDIT)';
COMMENT ON COLUMN hotel.folio_line.source_id IS '발생원천ID (부대업장 전표ID)';

-- 객실정비 : 객실 정비 배정과 완료
CREATE TABLE hotel.housekeeping_task (
    task_id                      bigint NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    room_id                      integer NOT NULL,
    business_date                date NOT NULL,
    task_type                    varchar(2) NOT NULL,
    assignee_name                varchar(50),
    task_status                  varchar(2) NOT NULL,
    completed_at                 timestamptz,
    CONSTRAINT pk_housekeeping_task PRIMARY KEY (task_id)
);
COMMENT ON TABLE hotel.housekeeping_task IS '객실정비 - 객실 정비 배정과 완료';
COMMENT ON COLUMN hotel.housekeeping_task.task_id IS '정비ID';
COMMENT ON COLUMN hotel.housekeeping_task.room_id IS '객실ID';
COMMENT ON COLUMN hotel.housekeeping_task.business_date IS '영업일자';
COMMENT ON COLUMN hotel.housekeeping_task.task_type IS '정비구분 (01 퇴실 정비, 02 점검·보수)';
COMMENT ON COLUMN hotel.housekeeping_task.assignee_name IS '담당자';
COMMENT ON COLUMN hotel.housekeeping_task.task_status IS '정비상태 (01 대기, 02 완료)';
COMMENT ON COLUMN hotel.housekeeping_task.completed_at IS '완료일시';

-- 야간감사 : 호텔 영업일 마감. 객실료를 올리고 미결 계정을 맞춘 뒤 다음 영업일로 넘긴다
CREATE TABLE hotel.night_audit (
    audit_id                     bigint NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    property_code                char(3) NOT NULL,
    business_date                date NOT NULL,
    audit_status                 varchar(2) NOT NULL,
    auditor_user_id              varchar(30),
    started_at                   timestamptz,
    completed_at                 timestamptz,
    opening_ledger               numeric(15,0) NOT NULL DEFAULT 0,
    charge_amount                numeric(15,0) NOT NULL DEFAULT 0,
    payment_amount               numeric(15,0) NOT NULL DEFAULT 0,
    closing_ledger               numeric(15,0) GENERATED ALWAYS AS (opening_ledger + charge_amount - payment_amount) STORED,
    CONSTRAINT pk_night_audit PRIMARY KEY (audit_id),
    CONSTRAINT uq_night_audit_1 UNIQUE (property_code, business_date)
);
COMMENT ON TABLE hotel.night_audit IS '야간감사 - 호텔 영업일 마감. 객실료를 올리고 미결 계정을 맞춘 뒤 다음 영업일로 넘긴다';
COMMENT ON COLUMN hotel.night_audit.audit_id IS '야간감사ID';
COMMENT ON COLUMN hotel.night_audit.property_code IS '사업장코드';
COMMENT ON COLUMN hotel.night_audit.business_date IS '영업일자';
COMMENT ON COLUMN hotel.night_audit.audit_status IS '감사상태 (01 대기, 02 완료)';
COMMENT ON COLUMN hotel.night_audit.auditor_user_id IS '감사자';
COMMENT ON COLUMN hotel.night_audit.started_at IS '시작일시';
COMMENT ON COLUMN hotel.night_audit.completed_at IS '완료일시';
COMMENT ON COLUMN hotel.night_audit.opening_ledger IS '전일미결잔액 (투숙객 계정의 전날 잔액 합계)';
COMMENT ON COLUMN hotel.night_audit.charge_amount IS '당일청구액';
COMMENT ON COLUMN hotel.night_audit.payment_amount IS '당일결제액';
COMMENT ON COLUMN hotel.night_audit.closing_ledger IS '당일미결잔액';

-- 야간감사단계 : 야간감사 단계별 결과
CREATE TABLE hotel.night_audit_step (
    audit_id                     bigint NOT NULL,
    step_no                      smallint NOT NULL,
    step_name                    varchar(50) NOT NULL,
    step_result                  varchar(2) NOT NULL,
    item_count                   integer NOT NULL,
    amount                       numeric(15,0),
    message                      varchar(300) NOT NULL,
    CONSTRAINT pk_night_audit_step PRIMARY KEY (audit_id, step_no)
);
COMMENT ON TABLE hotel.night_audit_step IS '야간감사단계 - 야간감사 단계별 결과';
COMMENT ON COLUMN hotel.night_audit_step.audit_id IS '야간감사ID';
COMMENT ON COLUMN hotel.night_audit_step.step_no IS '단계번호';
COMMENT ON COLUMN hotel.night_audit_step.step_name IS '단계명';
COMMENT ON COLUMN hotel.night_audit_step.step_result IS '결과 (01 정상, 02 확인 필요)';
COMMENT ON COLUMN hotel.night_audit_step.item_count IS '건수';
COMMENT ON COLUMN hotel.night_audit_step.amount IS '금액';
COMMENT ON COLUMN hotel.night_audit_step.message IS '내용';

-- 호텔일일실적 : 야간감사가 만드는 일일 영업보고
CREATE TABLE hotel.hotel_day (
    property_code                char(3) NOT NULL,
    business_date                date NOT NULL,
    rooms_total                  integer NOT NULL,
    rooms_out                    integer NOT NULL DEFAULT 0,
    rooms_sold                   integer NOT NULL,
    rooms_comp                   integer NOT NULL,
    arrival_count                integer NOT NULL,
    departure_count              integer NOT NULL,
    no_show_count                integer NOT NULL,
    guest_count                  integer NOT NULL,
    room_revenue                 numeric(15,0) NOT NULL,
    facility_revenue             numeric(15,0) NOT NULL,
    occupancy_rate               numeric(5,2) GENERATED ALWAYS AS (round(100.0 * rooms_sold / nullif(rooms_total - rooms_out, 0), 2)) STORED,
    adr                          numeric(15,0) GENERATED ALWAYS AS (round(room_revenue / nullif(rooms_sold, 0))) STORED,
    revpar                       numeric(15,0) GENERATED ALWAYS AS (round(room_revenue / nullif(rooms_total - rooms_out, 0))) STORED,
    CONSTRAINT pk_hotel_day PRIMARY KEY (property_code, business_date)
);
COMMENT ON TABLE hotel.hotel_day IS '호텔일일실적 - 야간감사가 만드는 일일 영업보고';
COMMENT ON COLUMN hotel.hotel_day.property_code IS '사업장코드';
COMMENT ON COLUMN hotel.hotel_day.business_date IS '영업일자';
COMMENT ON COLUMN hotel.hotel_day.rooms_total IS '전체객실';
COMMENT ON COLUMN hotel.hotel_day.rooms_out IS '판매중지객실';
COMMENT ON COLUMN hotel.hotel_day.rooms_sold IS '판매객실 (콤프 객실 포함)';
COMMENT ON COLUMN hotel.hotel_day.rooms_comp IS '콤프객실';
COMMENT ON COLUMN hotel.hotel_day.arrival_count IS '입실';
COMMENT ON COLUMN hotel.hotel_day.departure_count IS '퇴실';
COMMENT ON COLUMN hotel.hotel_day.no_show_count IS '노쇼';
COMMENT ON COLUMN hotel.hotel_day.guest_count IS '투숙인원';
COMMENT ON COLUMN hotel.hotel_day.room_revenue IS '객실매출 (부가세 제외, 콤프 포함)';
COMMENT ON COLUMN hotel.hotel_day.facility_revenue IS '부대매출 (부가세 제외)';
COMMENT ON COLUMN hotel.hotel_day.occupancy_rate IS '객실점유율';
COMMENT ON COLUMN hotel.hotel_day.adr IS '평균객실단가';
COMMENT ON COLUMN hotel.hotel_day.revpar IS '객실당매출';

-- ============================== pricing (단가관리) ==============================
-- 품목 : 구매 품목
CREATE TABLE pricing.item (
    item_id                      integer NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    item_code                    varchar(10) NOT NULL,
    item_name                    varchar(100) NOT NULL,
    category_code                varchar(2) NOT NULL,
    unit_name                    varchar(10) NOT NULL,
    item_status                  varchar(2) NOT NULL DEFAULT '01',
    CONSTRAINT pk_item PRIMARY KEY (item_id)
);
COMMENT ON TABLE pricing.item IS '품목 - 구매 품목';
COMMENT ON COLUMN pricing.item.item_id IS '품목ID';
COMMENT ON COLUMN pricing.item.item_code IS '품목코드';
COMMENT ON COLUMN pricing.item.item_name IS '품목명';
COMMENT ON COLUMN pricing.item.category_code IS '품목분류 (01 식재료, 02 음료, 03 객실 비품, 04 린넨, 05 게임용품, 06 유니폼, 07 시설)';
COMMENT ON COLUMN pricing.item.unit_name IS '단위';
COMMENT ON COLUMN pricing.item.item_status IS '품목상태 (01 사용, 02 중지)';

-- 공급사 : 거래하는 공급사
CREATE TABLE pricing.supplier (
    supplier_id                  integer NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    supplier_name                varchar(100) NOT NULL,
    business_no                  varchar(20) NOT NULL,
    payment_days                 smallint NOT NULL,
    supplier_status              varchar(2) NOT NULL DEFAULT '01',
    CONSTRAINT pk_supplier PRIMARY KEY (supplier_id)
);
COMMENT ON TABLE pricing.supplier IS '공급사 - 거래하는 공급사';
COMMENT ON COLUMN pricing.supplier.supplier_id IS '공급사ID';
COMMENT ON COLUMN pricing.supplier.supplier_name IS '공급사명';
COMMENT ON COLUMN pricing.supplier.business_no IS '사업자등록번호 (가상 번호)';
COMMENT ON COLUMN pricing.supplier.payment_days IS '대금지급일수';
COMMENT ON COLUMN pricing.supplier.supplier_status IS '거래상태 (01 거래, 02 중지)';

-- 단가계약 : 품목·공급사별 계약단가와 적용 기간
CREATE TABLE pricing.price_agreement (
    agreement_id                 integer NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    item_id                      integer NOT NULL,
    supplier_id                  integer NOT NULL,
    unit_price                   numeric(15,0) NOT NULL CHECK (unit_price > 0),
    valid_from                   date NOT NULL,
    valid_to                     date,
    approved_by                  varchar(30) NOT NULL,
    CONSTRAINT pk_price_agreement PRIMARY KEY (agreement_id),
    CONSTRAINT uq_price_agreement_1 UNIQUE (item_id, supplier_id, valid_from)
);
COMMENT ON TABLE pricing.price_agreement IS '단가계약 - 품목·공급사별 계약단가와 적용 기간';
COMMENT ON COLUMN pricing.price_agreement.agreement_id IS '단가계약ID';
COMMENT ON COLUMN pricing.price_agreement.item_id IS '품목ID';
COMMENT ON COLUMN pricing.price_agreement.supplier_id IS '공급사ID';
COMMENT ON COLUMN pricing.price_agreement.unit_price IS '계약단가';
COMMENT ON COLUMN pricing.price_agreement.valid_from IS '적용시작일';
COMMENT ON COLUMN pricing.price_agreement.valid_to IS '적용종료일';
COMMENT ON COLUMN pricing.price_agreement.approved_by IS '승인자';

-- 단가변경신청 : 계약단가를 바꾸려는 신청과 결재
CREATE TABLE pricing.price_change (
    change_id                    integer NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    item_id                      integer NOT NULL,
    supplier_id                  integer NOT NULL,
    current_price                numeric(15,0) NOT NULL,
    proposed_price               numeric(15,0) NOT NULL CHECK (proposed_price > 0),
    change_rate                  numeric(7,2) GENERATED ALWAYS AS (round(100.0 * (proposed_price - current_price) / nullif(current_price, 0), 2)) STORED,
    apply_from                   date NOT NULL,
    reason                       varchar(500) NOT NULL,
    change_status                varchar(2) NOT NULL DEFAULT '01',
    requested_by                 varchar(30) NOT NULL,
    requested_at                 timestamptz NOT NULL,
    decided_by                   varchar(30),
    decided_at                   timestamptz,
    decision_note                varchar(500),
    CONSTRAINT pk_price_change PRIMARY KEY (change_id),
    CONSTRAINT ck_price_change_1 CHECK (requested_by <> decided_by)
);
COMMENT ON TABLE pricing.price_change IS '단가변경신청 - 계약단가를 바꾸려는 신청과 결재';
COMMENT ON COLUMN pricing.price_change.change_id IS '신청ID';
COMMENT ON COLUMN pricing.price_change.item_id IS '품목ID';
COMMENT ON COLUMN pricing.price_change.supplier_id IS '공급사ID';
COMMENT ON COLUMN pricing.price_change.current_price IS '현재단가';
COMMENT ON COLUMN pricing.price_change.proposed_price IS '신청단가';
COMMENT ON COLUMN pricing.price_change.change_rate IS '변동률';
COMMENT ON COLUMN pricing.price_change.apply_from IS '적용희망일';
COMMENT ON COLUMN pricing.price_change.reason IS '사유';
COMMENT ON COLUMN pricing.price_change.change_status IS '신청상태 (01 신청, 02 승인, 03 반려)';
COMMENT ON COLUMN pricing.price_change.requested_by IS '신청자';
COMMENT ON COLUMN pricing.price_change.requested_at IS '신청일시';
COMMENT ON COLUMN pricing.price_change.decided_by IS '결재자';
COMMENT ON COLUMN pricing.price_change.decided_at IS '결재일시';
COMMENT ON COLUMN pricing.price_change.decision_note IS '결재의견';

-- 발주 : 사업장별 발주서
CREATE TABLE pricing.purchase_order (
    po_id                        bigint NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    po_no                        varchar(20) NOT NULL,
    property_code                char(3) NOT NULL,
    supplier_id                  integer NOT NULL,
    order_date                   date NOT NULL,
    receive_date                 date,
    po_status                    varchar(2) NOT NULL,
    CONSTRAINT pk_purchase_order PRIMARY KEY (po_id)
);
COMMENT ON TABLE pricing.purchase_order IS '발주 - 사업장별 발주서';
COMMENT ON COLUMN pricing.purchase_order.po_id IS '발주ID';
COMMENT ON COLUMN pricing.purchase_order.po_no IS '발주번호';
COMMENT ON COLUMN pricing.purchase_order.property_code IS '사업장코드';
COMMENT ON COLUMN pricing.purchase_order.supplier_id IS '공급사ID';
COMMENT ON COLUMN pricing.purchase_order.order_date IS '발주일';
COMMENT ON COLUMN pricing.purchase_order.receive_date IS '입고일';
COMMENT ON COLUMN pricing.purchase_order.po_status IS '발주상태 (01 발주, 02 입고, 03 취소)';

-- 발주내역 : 발주 품목과 단가. 계약단가와 다른 발주를 찾을 수 있다
CREATE TABLE pricing.purchase_order_line (
    po_id                        bigint NOT NULL,
    line_no                      smallint NOT NULL,
    item_id                      integer NOT NULL,
    quantity                     numeric(12,2) NOT NULL CHECK (quantity > 0),
    order_price                  numeric(15,0) NOT NULL,
    contract_price               numeric(15,0) NOT NULL,
    line_amount                  numeric(15,0) GENERATED ALWAYS AS (round(quantity * order_price)) STORED,
    CONSTRAINT pk_purchase_order_line PRIMARY KEY (po_id, line_no)
);
COMMENT ON TABLE pricing.purchase_order_line IS '발주내역 - 발주 품목과 단가. 계약단가와 다른 발주를 찾을 수 있다';
COMMENT ON COLUMN pricing.purchase_order_line.po_id IS '발주ID';
COMMENT ON COLUMN pricing.purchase_order_line.line_no IS '줄번호';
COMMENT ON COLUMN pricing.purchase_order_line.item_id IS '품목ID';
COMMENT ON COLUMN pricing.purchase_order_line.quantity IS '수량';
COMMENT ON COLUMN pricing.purchase_order_line.order_price IS '발주단가';
COMMENT ON COLUMN pricing.purchase_order_line.contract_price IS '계약단가 (발주일에 유효한 단가)';
COMMENT ON COLUMN pricing.purchase_order_line.line_amount IS '금액';

-- 메뉴 : 식음업장 메뉴와 판매가
CREATE TABLE pricing.menu (
    menu_id                      integer NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    facility_id                  integer NOT NULL,
    menu_name                    varchar(100) NOT NULL,
    sale_price                   numeric(15,0) NOT NULL,
    sales_weight                 smallint NOT NULL,
    CONSTRAINT pk_menu PRIMARY KEY (menu_id)
);
COMMENT ON TABLE pricing.menu IS '메뉴 - 식음업장 메뉴와 판매가';
COMMENT ON COLUMN pricing.menu.menu_id IS '메뉴ID';
COMMENT ON COLUMN pricing.menu.facility_id IS '업장ID';
COMMENT ON COLUMN pricing.menu.menu_name IS '메뉴명';
COMMENT ON COLUMN pricing.menu.sale_price IS '판매가 (부가세 별도)';
COMMENT ON COLUMN pricing.menu.sales_weight IS '판매비중 (업장 매출을 메뉴에 나눌 때 쓰는 가중치)';

-- 레시피 : 메뉴 1인분에 들어가는 품목과 양
CREATE TABLE pricing.recipe_line (
    menu_id                      integer NOT NULL,
    item_id                      integer NOT NULL,
    quantity                     numeric(10,3) NOT NULL CHECK (quantity > 0),
    CONSTRAINT pk_recipe_line PRIMARY KEY (menu_id, item_id)
);
COMMENT ON TABLE pricing.recipe_line IS '레시피 - 메뉴 1인분에 들어가는 품목과 양';
COMMENT ON COLUMN pricing.recipe_line.menu_id IS '메뉴ID';
COMMENT ON COLUMN pricing.recipe_line.item_id IS '품목ID';
COMMENT ON COLUMN pricing.recipe_line.quantity IS '소요량';

-- 메뉴일판매 : 메뉴별 하루 판매량과 표준원가
CREATE TABLE pricing.menu_sales_day (
    menu_id                      integer NOT NULL,
    business_date                date NOT NULL,
    quantity                     integer NOT NULL,
    sales_amount                 numeric(15,0) NOT NULL,
    cost_amount                  numeric(15,0) NOT NULL,
    CONSTRAINT pk_menu_sales_day PRIMARY KEY (menu_id, business_date)
);
COMMENT ON TABLE pricing.menu_sales_day IS '메뉴일판매 - 메뉴별 하루 판매량과 표준원가';
COMMENT ON COLUMN pricing.menu_sales_day.menu_id IS '메뉴ID';
COMMENT ON COLUMN pricing.menu_sales_day.business_date IS '영업일자';
COMMENT ON COLUMN pricing.menu_sales_day.quantity IS '판매수량';
COMMENT ON COLUMN pricing.menu_sales_day.sales_amount IS '판매금액';
COMMENT ON COLUMN pricing.menu_sales_day.cost_amount IS '표준원가 (레시피 소요량 × 그날의 계약단가)';

-- ============================== hr (인사) ==============================
-- 부서 : 사업장별 부서
CREATE TABLE hr.department (
    department_id                integer NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    property_code                char(3) NOT NULL,
    department_name              varchar(100) NOT NULL,
    segment_code                 varchar(2) NOT NULL,
    CONSTRAINT pk_department PRIMARY KEY (department_id)
);
COMMENT ON TABLE hr.department IS '부서 - 사업장별 부서';
COMMENT ON COLUMN hr.department.department_id IS '부서ID';
COMMENT ON COLUMN hr.department.property_code IS '사업장코드';
COMMENT ON COLUMN hr.department.department_name IS '부서명';
COMMENT ON COLUMN hr.department.segment_code IS '원가부문 (01 카지노, 02 호텔, 03 부대시설, 04 관리)';

-- 직원 : 임직원
CREATE TABLE hr.employee (
    employee_id                  bigint NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    employee_no                  varchar(10) NOT NULL,
    employee_name                varchar(50) NOT NULL,
    department_id                integer NOT NULL,
    property_code                char(3) NOT NULL,
    job_title                    varchar(50) NOT NULL,
    grade_name                   varchar(20) NOT NULL,
    employment_type              varchar(2) NOT NULL,
    hired_date                   date NOT NULL,
    left_date                    date,
    base_salary                  numeric(15,0) NOT NULL,
    casino_staff_yn              char(1) NOT NULL,
    employee_status              varchar(2) NOT NULL DEFAULT '01',
    CONSTRAINT pk_employee PRIMARY KEY (employee_id)
);
COMMENT ON TABLE hr.employee IS '직원 - 임직원';
COMMENT ON COLUMN hr.employee.employee_id IS '직원ID';
COMMENT ON COLUMN hr.employee.employee_no IS '사번';
COMMENT ON COLUMN hr.employee.employee_name IS '성명';
COMMENT ON COLUMN hr.employee.department_id IS '부서ID';
COMMENT ON COLUMN hr.employee.property_code IS '사업장코드';
COMMENT ON COLUMN hr.employee.job_title IS '직무';
COMMENT ON COLUMN hr.employee.grade_name IS '직급';
COMMENT ON COLUMN hr.employee.employment_type IS '고용형태 (01 정규직, 02 계약직)';
COMMENT ON COLUMN hr.employee.hired_date IS '입사일';
COMMENT ON COLUMN hr.employee.left_date IS '퇴사일';
COMMENT ON COLUMN hr.employee.base_salary IS '월기본급';
COMMENT ON COLUMN hr.employee.casino_staff_yn IS '카지노종사원여부 (카지노종사원은 게임에 참여할 수 없다)';
COMMENT ON COLUMN hr.employee.employee_status IS '재직상태 (01 재직, 02 휴직, 03 퇴직)';

-- 근무기록 : 근무 편성과 실제 출퇴근
CREATE TABLE hr.work_schedule (
    employee_id                  bigint NOT NULL,
    work_date                    date NOT NULL,
    property_code                char(3) NOT NULL,
    shift_code                   varchar(2) NOT NULL,
    clock_in_at                  timestamptz,
    clock_out_at                 timestamptz,
    regular_minutes              smallint NOT NULL,
    overtime_minutes             smallint NOT NULL DEFAULT 0,
    night_minutes                smallint NOT NULL DEFAULT 0,
    attendance_status            varchar(2) NOT NULL,
    CONSTRAINT pk_work_schedule PRIMARY KEY (employee_id, work_date)
) PARTITION BY RANGE (work_date);
COMMENT ON TABLE hr.work_schedule IS '근무기록 - 근무 편성과 실제 출퇴근';
COMMENT ON COLUMN hr.work_schedule.employee_id IS '직원ID';
COMMENT ON COLUMN hr.work_schedule.work_date IS '근무일';
COMMENT ON COLUMN hr.work_schedule.property_code IS '사업장코드';
COMMENT ON COLUMN hr.work_schedule.shift_code IS '근무조 (01 주간(06시), 02 오후(14시), 03 야간(22시), 04 일반(09시))';
COMMENT ON COLUMN hr.work_schedule.clock_in_at IS '출근일시';
COMMENT ON COLUMN hr.work_schedule.clock_out_at IS '퇴근일시';
COMMENT ON COLUMN hr.work_schedule.regular_minutes IS '소정근로 (분)';
COMMENT ON COLUMN hr.work_schedule.overtime_minutes IS '연장근로';
COMMENT ON COLUMN hr.work_schedule.night_minutes IS '야간근로 (22시부터 06시)';
COMMENT ON COLUMN hr.work_schedule.attendance_status IS '근태상태 (01 정상, 02 지각, 03 결근, 04 휴가)';

-- 휴가신청 : 휴가 신청과 결재
CREATE TABLE hr.leave_request (
    leave_id                     bigint NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    employee_id                  bigint NOT NULL,
    leave_type                   varchar(2) NOT NULL,
    start_date                   date NOT NULL,
    end_date                     date NOT NULL,
    leave_status                 varchar(2) NOT NULL,
    requested_at                 timestamptz NOT NULL,
    decided_by                   varchar(30),
    CONSTRAINT pk_leave_request PRIMARY KEY (leave_id),
    CONSTRAINT ck_leave_request_1 CHECK (end_date >= start_date)
);
COMMENT ON TABLE hr.leave_request IS '휴가신청 - 휴가 신청과 결재';
COMMENT ON COLUMN hr.leave_request.leave_id IS '휴가ID';
COMMENT ON COLUMN hr.leave_request.employee_id IS '직원ID';
COMMENT ON COLUMN hr.leave_request.leave_type IS '휴가구분 (01 연차, 02 병가, 03 경조)';
COMMENT ON COLUMN hr.leave_request.start_date IS '시작일';
COMMENT ON COLUMN hr.leave_request.end_date IS '종료일';
COMMENT ON COLUMN hr.leave_request.leave_status IS '신청상태 (01 신청, 02 승인, 03 반려)';
COMMENT ON COLUMN hr.leave_request.requested_at IS '신청일시';
COMMENT ON COLUMN hr.leave_request.decided_by IS '결재자';

-- 급여 : 월별 급여. 연장·야간 수당은 근무기록으로 계산한다
CREATE TABLE hr.payroll (
    employee_id                  bigint NOT NULL,
    pay_month                    date NOT NULL,
    base_pay                     numeric(15,0) NOT NULL,
    overtime_pay                 numeric(15,0) NOT NULL,
    night_pay                    numeric(15,0) NOT NULL,
    deduction_amount             numeric(15,0) NOT NULL,
    net_pay                      numeric(15,0) GENERATED ALWAYS AS (base_pay + overtime_pay + night_pay - deduction_amount) STORED,
    paid_date                    date,
    CONSTRAINT pk_payroll PRIMARY KEY (employee_id, pay_month)
);
COMMENT ON TABLE hr.payroll IS '급여 - 월별 급여. 연장·야간 수당은 근무기록으로 계산한다';
COMMENT ON COLUMN hr.payroll.employee_id IS '직원ID';
COMMENT ON COLUMN hr.payroll.pay_month IS '급여월 (그 달의 1일)';
COMMENT ON COLUMN hr.payroll.base_pay IS '기본급';
COMMENT ON COLUMN hr.payroll.overtime_pay IS '연장수당';
COMMENT ON COLUMN hr.payroll.night_pay IS '야간수당';
COMMENT ON COLUMN hr.payroll.deduction_amount IS '공제액';
COMMENT ON COLUMN hr.payroll.net_pay IS '실지급액';
COMMENT ON COLUMN hr.payroll.paid_date IS '지급일';

-- 법정교육이수 : 직원별 교육 이수와 유효일
CREATE TABLE hr.training (
    training_id                  bigint NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    employee_id                  bigint NOT NULL,
    course_code                  varchar(2) NOT NULL,
    completed_date               date NOT NULL,
    valid_until                  date NOT NULL,
    CONSTRAINT pk_training PRIMARY KEY (training_id),
    CONSTRAINT uq_training_1 UNIQUE (employee_id, course_code, completed_date)
);
COMMENT ON TABLE hr.training IS '법정교육이수 - 직원별 교육 이수와 유효일';
COMMENT ON COLUMN hr.training.training_id IS '이수ID';
COMMENT ON COLUMN hr.training.employee_id IS '직원ID';
COMMENT ON COLUMN hr.training.course_code IS '교육과정 (01 자금세탁방지, 02 책임도박, 03 산업안전보건, 04 직장 내 성희롱 예방, 05 개인정보 보호)';
COMMENT ON COLUMN hr.training.completed_date IS '이수일';
COMMENT ON COLUMN hr.training.valid_until IS '유효일';

-- ============================== compliance (준법) ==============================
-- 고객확인 : 고객확인(CDD)과 강화된 고객확인(EDD) 결과
CREATE TABLE compliance.kyc_review (
    review_id                    bigint NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    customer_id                  bigint NOT NULL,
    review_type                  varchar(2) NOT NULL,
    reviewed_date                date NOT NULL,
    next_review_date             date NOT NULL,
    risk_grade                   varchar(2) NOT NULL,
    fund_source                  varchar(100),
    reviewed_by                  varchar(30) NOT NULL,
    CONSTRAINT pk_kyc_review PRIMARY KEY (review_id),
    CONSTRAINT ck_kyc_review_1 CHECK (review_type <> '02' OR fund_source IS NOT NULL)
);
COMMENT ON TABLE compliance.kyc_review IS '고객확인 - 고객확인(CDD)과 강화된 고객확인(EDD) 결과';
COMMENT ON COLUMN compliance.kyc_review.review_id IS '고객확인ID';
COMMENT ON COLUMN compliance.kyc_review.customer_id IS '고객ID';
COMMENT ON COLUMN compliance.kyc_review.review_type IS '확인구분 (01 일반(CDD), 02 강화(EDD))';
COMMENT ON COLUMN compliance.kyc_review.reviewed_date IS '확인일';
COMMENT ON COLUMN compliance.kyc_review.next_review_date IS '다음확인일';
COMMENT ON COLUMN compliance.kyc_review.risk_grade IS '위험등급 (01 낮음, 02 보통, 03 높음)';
COMMENT ON COLUMN compliance.kyc_review.fund_source IS '자금원천 (강화된 고객확인에서는 반드시 적는다)';
COMMENT ON COLUMN compliance.kyc_review.reviewed_by IS '확인자';

-- 의심거래탐지 : 규칙으로 찾은 의심 거래. 보고책임자가 보고 여부를 정한다
CREATE TABLE compliance.aml_alert (
    alert_id                     bigint NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    rule_code                    varchar(2) NOT NULL,
    customer_id                  bigint NOT NULL,
    property_code                char(3) NOT NULL,
    business_date                date NOT NULL,
    amount                       numeric(15,0) NOT NULL,
    detail                       varchar(500) NOT NULL,
    alert_status                 varchar(2) NOT NULL DEFAULT '01',
    decided_by                   varchar(30),
    decided_at                   timestamptz,
    decision_note                varchar(500),
    CONSTRAINT pk_aml_alert PRIMARY KEY (alert_id),
    CONSTRAINT uq_aml_alert_1 UNIQUE (rule_code, customer_id, business_date)
);
COMMENT ON TABLE compliance.aml_alert IS '의심거래탐지 - 규칙으로 찾은 의심 거래. 보고책임자가 보고 여부를 정한다';
COMMENT ON COLUMN compliance.aml_alert.alert_id IS '탐지ID';
COMMENT ON COLUMN compliance.aml_alert.rule_code IS '탐지규칙 (01 기준금액 바로 아래 나눠 거래, 02 게임 없이 칩스 교환, 03 짧은 기간 고액 반복)';
COMMENT ON COLUMN compliance.aml_alert.customer_id IS '고객ID';
COMMENT ON COLUMN compliance.aml_alert.property_code IS '사업장코드';
COMMENT ON COLUMN compliance.aml_alert.business_date IS '영업일자';
COMMENT ON COLUMN compliance.aml_alert.amount IS '금액';
COMMENT ON COLUMN compliance.aml_alert.detail IS '내용';
COMMENT ON COLUMN compliance.aml_alert.alert_status IS '검토상태 (01 검토 대기, 02 보고 결정, 03 보고하지 않음)';
COMMENT ON COLUMN compliance.aml_alert.decided_by IS '보고책임자';
COMMENT ON COLUMN compliance.aml_alert.decided_at IS '결정일시';
COMMENT ON COLUMN compliance.aml_alert.decision_note IS '판단근거';

-- 고액현금거래보고 : 같은 고객이 하루에 주거나 받은 현금이 1천만원 이상이면 30일 안에 금융정보분석원에 보고한다
CREATE TABLE compliance.ctr_report (
    ctr_id                       bigint NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    report_no                    varchar(24) NOT NULL,
    company_code                 char(3) NOT NULL,
    customer_id                  bigint NOT NULL,
    business_date                date NOT NULL,
    flow_type                    varchar(2) NOT NULL,
    amount                       numeric(15,0) NOT NULL,
    txn_count                    integer NOT NULL,
    due_date                     date NOT NULL,
    report_status                varchar(2) NOT NULL DEFAULT '01',
    submitted_at                 timestamptz,
    accepted_at                  timestamptz,
    receipt_no                   varchar(30),
    CONSTRAINT pk_ctr_report PRIMARY KEY (ctr_id),
    CONSTRAINT uq_ctr_report_1 UNIQUE (company_code, customer_id, business_date, flow_type)
);
COMMENT ON TABLE compliance.ctr_report IS '고액현금거래보고 - 같은 고객이 하루에 주거나 받은 현금이 1천만원 이상이면 30일 안에 금융정보분석원에 보고한다';
COMMENT ON COLUMN compliance.ctr_report.ctr_id IS 'CTR ID';
COMMENT ON COLUMN compliance.ctr_report.report_no IS '보고번호';
COMMENT ON COLUMN compliance.ctr_report.company_code IS '보고법인';
COMMENT ON COLUMN compliance.ctr_report.customer_id IS '고객ID';
COMMENT ON COLUMN compliance.ctr_report.business_date IS '거래일';
COMMENT ON COLUMN compliance.ctr_report.flow_type IS '거래방향 (01 영수(고객에게 받은 현금), 02 지급(고객에게 준 현금))';
COMMENT ON COLUMN compliance.ctr_report.amount IS '금액';
COMMENT ON COLUMN compliance.ctr_report.txn_count IS '거래건수';
COMMENT ON COLUMN compliance.ctr_report.due_date IS '보고기한';
COMMENT ON COLUMN compliance.ctr_report.report_status IS '보고상태 (01 보고 대기, 02 전송중, 03 접수, 04 반려)';
COMMENT ON COLUMN compliance.ctr_report.submitted_at IS '전송일시';
COMMENT ON COLUMN compliance.ctr_report.accepted_at IS '접수일시';
COMMENT ON COLUMN compliance.ctr_report.receipt_no IS '접수번호';

-- 의심거래보고 : 보고하기로 정한 의심거래. 결정한 날부터 3영업일 안에 보고한다. 보고 사실은 준법 담당자만 볼 수 있다
CREATE TABLE compliance.str_report (
    str_id                       bigint NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    report_no                    varchar(24) NOT NULL,
    alert_id                     bigint NOT NULL,
    company_code                 char(3) NOT NULL,
    customer_id                  bigint NOT NULL,
    decided_date                 date NOT NULL,
    due_date                     date NOT NULL,
    summary                      varchar(1000) NOT NULL,
    report_status                varchar(2) NOT NULL DEFAULT '01',
    submitted_at                 timestamptz,
    accepted_at                  timestamptz,
    receipt_no                   varchar(30),
    CONSTRAINT pk_str_report PRIMARY KEY (str_id)
);
COMMENT ON TABLE compliance.str_report IS '의심거래보고 - 보고하기로 정한 의심거래. 결정한 날부터 3영업일 안에 보고한다. 보고 사실은 준법 담당자만 볼 수 있다';
COMMENT ON COLUMN compliance.str_report.str_id IS 'STR ID';
COMMENT ON COLUMN compliance.str_report.report_no IS '보고번호';
COMMENT ON COLUMN compliance.str_report.alert_id IS '탐지ID';
COMMENT ON COLUMN compliance.str_report.company_code IS '보고법인';
COMMENT ON COLUMN compliance.str_report.customer_id IS '고객ID';
COMMENT ON COLUMN compliance.str_report.decided_date IS '보고결정일';
COMMENT ON COLUMN compliance.str_report.due_date IS '보고기한';
COMMENT ON COLUMN compliance.str_report.summary IS '의심사유';
COMMENT ON COLUMN compliance.str_report.report_status IS '보고상태 (01 보고 대기, 02 전송중, 03 접수, 04 반려)';
COMMENT ON COLUMN compliance.str_report.submitted_at IS '전송일시';
COMMENT ON COLUMN compliance.str_report.accepted_at IS '접수일시';
COMMENT ON COLUMN compliance.str_report.receipt_no IS '접수번호';

-- 검사·점검 : 카지노기구와 전산시설 검사, 자체 점검 이력
CREATE TABLE compliance.inspection (
    inspection_id                bigint NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    property_code                char(3) NOT NULL,
    target_type                  varchar(2) NOT NULL,
    machine_id                   integer,
    inspected_date               date NOT NULL,
    valid_until                  date,
    inspector_name               varchar(100) NOT NULL,
    inspection_result            varchar(2) NOT NULL,
    remark                       varchar(500),
    CONSTRAINT pk_inspection PRIMARY KEY (inspection_id)
);
COMMENT ON TABLE compliance.inspection IS '검사·점검 - 카지노기구와 전산시설 검사, 자체 점검 이력';
COMMENT ON COLUMN compliance.inspection.inspection_id IS '검사ID';
COMMENT ON COLUMN compliance.inspection.property_code IS '사업장코드';
COMMENT ON COLUMN compliance.inspection.target_type IS '검사대상 (01 머신, 02 카지노 전산시설, 03 폐쇄회로, 04 카운트룸)';
COMMENT ON COLUMN compliance.inspection.machine_id IS '머신ID';
COMMENT ON COLUMN compliance.inspection.inspected_date IS '검사일';
COMMENT ON COLUMN compliance.inspection.valid_until IS '유효일';
COMMENT ON COLUMN compliance.inspection.inspector_name IS '검사기관';
COMMENT ON COLUMN compliance.inspection.inspection_result IS '검사결과 (01 적합, 02 부적합, 03 조건부 적합)';
COMMENT ON COLUMN compliance.inspection.remark IS '비고';

-- 기금·세금적립 : 영업장별 연간 누계 매출로 계산한 관광진흥개발기금과 개별소비세(누진)
CREATE TABLE compliance.levy (
    property_code                char(3) NOT NULL,
    levy_type                    varchar(2) NOT NULL,
    base_month                   date NOT NULL,
    month_revenue                numeric(15,0) NOT NULL,
    year_revenue                 numeric(15,0) NOT NULL,
    year_amount                  numeric(15,0) NOT NULL,
    month_amount                 numeric(15,0) NOT NULL,
    updated_at                   timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT pk_levy PRIMARY KEY (property_code, levy_type, base_month)
);
COMMENT ON TABLE compliance.levy IS '기금·세금적립 - 영업장별 연간 누계 매출로 계산한 관광진흥개발기금과 개별소비세(누진)';
COMMENT ON COLUMN compliance.levy.property_code IS '사업장코드';
COMMENT ON COLUMN compliance.levy.levy_type IS '적립구분 (01 관광진흥개발기금, 02 개별소비세)';
COMMENT ON COLUMN compliance.levy.base_month IS '기준월 (그 달의 1일)';
COMMENT ON COLUMN compliance.levy.month_revenue IS '월매출';
COMMENT ON COLUMN compliance.levy.year_revenue IS '연누계매출';
COMMENT ON COLUMN compliance.levy.year_amount IS '연누계적립액';
COMMENT ON COLUMN compliance.levy.month_amount IS '월적립액';
COMMENT ON COLUMN compliance.levy.updated_at IS '계산일시';

-- 기금·세금구간 : 누진 구간과 요율
CREATE TABLE compliance.levy_bracket (
    levy_type                    varchar(2) NOT NULL,
    lower_amount                 numeric(15,0) NOT NULL,
    upper_amount                 numeric(15,0),
    levy_rate                    numeric(5,4) NOT NULL,
    legal_basis                  varchar(100) NOT NULL,
    CONSTRAINT pk_levy_bracket PRIMARY KEY (levy_type, lower_amount)
);
COMMENT ON TABLE compliance.levy_bracket IS '기금·세금구간 - 누진 구간과 요율';
COMMENT ON COLUMN compliance.levy_bracket.levy_type IS '적립구분 (01 관광진흥개발기금, 02 개별소비세)';
COMMENT ON COLUMN compliance.levy_bracket.lower_amount IS '구간하한';
COMMENT ON COLUMN compliance.levy_bracket.upper_amount IS '구간상한';
COMMENT ON COLUMN compliance.levy_bracket.levy_rate IS '요율';
COMMENT ON COLUMN compliance.levy_bracket.legal_basis IS '근거';

-- 감독기관보고 : 다음 달 10일까지 감독기관에 내는 월별 보고(영업준칙 제37조)
CREATE TABLE compliance.regulatory_report (
    report_id                    bigint NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    property_code                char(3) NOT NULL,
    report_type                  varchar(2) NOT NULL,
    report_month                 date NOT NULL,
    due_date                     date NOT NULL,
    content                      jsonb NOT NULL,
    report_status                varchar(2) NOT NULL DEFAULT '01',
    submitted_at                 timestamptz,
    accepted_at                  timestamptz,
    receipt_no                   varchar(30),
    CONSTRAINT pk_regulatory_report PRIMARY KEY (report_id),
    CONSTRAINT uq_regulatory_report_1 UNIQUE (property_code, report_type, report_month)
);
COMMENT ON TABLE compliance.regulatory_report IS '감독기관보고 - 다음 달 10일까지 감독기관에 내는 월별 보고(영업준칙 제37조)';
COMMENT ON COLUMN compliance.regulatory_report.report_id IS '보고ID';
COMMENT ON COLUMN compliance.regulatory_report.property_code IS '사업장코드';
COMMENT ON COLUMN compliance.regulatory_report.report_type IS '보고구분 (01 입장객 현황, 02 매출액 현황, 03 크레딧 내역)';
COMMENT ON COLUMN compliance.regulatory_report.report_month IS '대상월 (그 달의 1일)';
COMMENT ON COLUMN compliance.regulatory_report.due_date IS '제출기한';
COMMENT ON COLUMN compliance.regulatory_report.content IS '보고내용';
COMMENT ON COLUMN compliance.regulatory_report.report_status IS '보고상태 (01 보고 대기, 02 전송중, 03 접수, 04 반려)';
COMMENT ON COLUMN compliance.regulatory_report.submitted_at IS '제출일시';
COMMENT ON COLUMN compliance.regulatory_report.accepted_at IS '접수일시';
COMMENT ON COLUMN compliance.regulatory_report.receipt_no IS '접수번호';

-- ============================== surveillance (서베일런스) ==============================
-- 카메라 : 고정형 영상정보처리기기 관리대장
CREATE TABLE surveillance.camera (
    camera_id                    integer NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    property_code                char(3) NOT NULL,
    camera_no                    varchar(12) NOT NULL,
    scene_code                   varchar(2) NOT NULL,
    camera_type                  varchar(2) NOT NULL,
    location_name                varchar(100) NOT NULL,
    floor_x                      smallint,
    floor_y                      smallint,
    retention_days               smallint NOT NULL,
    installed_date               date NOT NULL,
    camera_status                varchar(2) NOT NULL DEFAULT '01',
    CONSTRAINT pk_camera PRIMARY KEY (camera_id),
    CONSTRAINT uq_camera_1 UNIQUE (property_code, camera_no),
    CONSTRAINT ck_camera_1 CHECK (retention_days >= CASE scene_code WHEN '04' THEN 20 ELSE 6 END)
);
COMMENT ON TABLE surveillance.camera IS '카메라 - 고정형 영상정보처리기기 관리대장';
COMMENT ON COLUMN surveillance.camera.camera_id IS '카메라ID';
COMMENT ON COLUMN surveillance.camera.property_code IS '사업장코드';
COMMENT ON COLUMN surveillance.camera.camera_no IS '카메라번호';
COMMENT ON COLUMN surveillance.camera.scene_code IS '촬영장면 (01 영업장 출입, 02 환전·출납, 03 게임 진행, 04 카운트룸 계산, 05 호텔 공용부, 06 직원 통제구역)';
COMMENT ON COLUMN surveillance.camera.camera_type IS '카메라종류 (01 고정, 02 회전(PTZ), 03 전방위)';
COMMENT ON COLUMN surveillance.camera.location_name IS '설치장소';
COMMENT ON COLUMN surveillance.camera.floor_x IS '배치X (카지노 영업장 안의 카메라만)';
COMMENT ON COLUMN surveillance.camera.floor_y IS '배치Y';
COMMENT ON COLUMN surveillance.camera.retention_days IS '보관일수 (영업준칙 하한(계산 장면 20일, 그 밖 6일) 이상, 회사 방침 30일)';
COMMENT ON COLUMN surveillance.camera.installed_date IS '설치일';
COMMENT ON COLUMN surveillance.camera.camera_status IS '카메라상태 (01 정상, 02 장애, 03 점검중)';

-- 카메라감시대상 : 카메라가 비추는 테이블·머신. 사각지대를 찾는 데 쓴다
CREATE TABLE surveillance.camera_target (
    target_id                    integer NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    camera_id                    integer NOT NULL,
    table_id                     integer,
    machine_id                   integer,
    primary_yn                   char(1) NOT NULL DEFAULT 'Y',
    CONSTRAINT pk_camera_target PRIMARY KEY (target_id),
    CONSTRAINT ck_camera_target_1 CHECK ((table_id IS NULL) <> (machine_id IS NULL))
);
COMMENT ON TABLE surveillance.camera_target IS '카메라감시대상 - 카메라가 비추는 테이블·머신. 사각지대를 찾는 데 쓴다';
COMMENT ON COLUMN surveillance.camera_target.target_id IS '감시대상ID';
COMMENT ON COLUMN surveillance.camera_target.camera_id IS '카메라ID';
COMMENT ON COLUMN surveillance.camera_target.table_id IS '테이블ID';
COMMENT ON COLUMN surveillance.camera_target.machine_id IS '머신ID';
COMMENT ON COLUMN surveillance.camera_target.primary_yn IS '주카메라여부';

-- 카메라장애 : 녹화가 끊긴 구간
CREATE TABLE surveillance.camera_outage (
    outage_id                    bigint NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    camera_id                    integer NOT NULL,
    business_date                date NOT NULL,
    started_at                   timestamptz NOT NULL,
    ended_at                     timestamptz,
    cause_code                   varchar(2) NOT NULL,
    handled_by                   varchar(30),
    remark                       varchar(300),
    CONSTRAINT pk_camera_outage PRIMARY KEY (outage_id)
);
COMMENT ON TABLE surveillance.camera_outage IS '카메라장애 - 녹화가 끊긴 구간';
COMMENT ON COLUMN surveillance.camera_outage.outage_id IS '장애ID';
COMMENT ON COLUMN surveillance.camera_outage.camera_id IS '카메라ID';
COMMENT ON COLUMN surveillance.camera_outage.business_date IS '영업일자';
COMMENT ON COLUMN surveillance.camera_outage.started_at IS '시작일시';
COMMENT ON COLUMN surveillance.camera_outage.ended_at IS '복구일시';
COMMENT ON COLUMN surveillance.camera_outage.cause_code IS '원인 (01 통신, 02 전원, 03 저장장치, 04 정기점검)';
COMMENT ON COLUMN surveillance.camera_outage.handled_by IS '처리자';
COMMENT ON COLUMN surveillance.camera_outage.remark IS '비고';

-- 녹화보관 : 카메라·영업일별 녹화물. 보관기간이 지나면 파기하고 사건에 묶인 영상만 남긴다
CREATE TABLE surveillance.recording (
    camera_id                    integer NOT NULL,
    business_date                date NOT NULL,
    control_no                   varchar(40) NOT NULL,
    size_gb                      numeric(8,1) NOT NULL,
    gap_minutes                  smallint NOT NULL DEFAULT 0,
    expires_on                   date NOT NULL,
    recording_status             varchar(2) NOT NULL DEFAULT '01',
    CONSTRAINT pk_recording PRIMARY KEY (camera_id, business_date)
);
COMMENT ON TABLE surveillance.recording IS '녹화보관 - 카메라·영업일별 녹화물. 보관기간이 지나면 파기하고 사건에 묶인 영상만 남긴다';
COMMENT ON COLUMN surveillance.recording.camera_id IS '카메라ID';
COMMENT ON COLUMN surveillance.recording.business_date IS '영업일자';
COMMENT ON COLUMN surveillance.recording.control_no IS '관리번호 (촬영장소와 날짜로 만든 번호(영업준칙))';
COMMENT ON COLUMN surveillance.recording.size_gb IS '용량';
COMMENT ON COLUMN surveillance.recording.gap_minutes IS '녹화공백 (분)';
COMMENT ON COLUMN surveillance.recording.expires_on IS '파기예정일';
COMMENT ON COLUMN surveillance.recording.recording_status IS '보관상태 (01 보관, 02 사건 보존)';

-- 녹화파기대장 : 날마다 파기한 녹화물 건수와 용량
CREATE TABLE surveillance.recording_disposal (
    property_code                char(3) NOT NULL,
    disposed_date                date NOT NULL,
    recorded_date                date NOT NULL,
    recording_count              integer NOT NULL,
    size_gb                      numeric(12,1) NOT NULL,
    disposed_by                  varchar(30) NOT NULL,
    CONSTRAINT pk_recording_disposal PRIMARY KEY (property_code, disposed_date, recorded_date)
);
COMMENT ON TABLE surveillance.recording_disposal IS '녹화파기대장 - 날마다 파기한 녹화물 건수와 용량';
COMMENT ON COLUMN surveillance.recording_disposal.property_code IS '사업장코드';
COMMENT ON COLUMN surveillance.recording_disposal.disposed_date IS '파기일';
COMMENT ON COLUMN surveillance.recording_disposal.recorded_date IS '녹화일';
COMMENT ON COLUMN surveillance.recording_disposal.recording_count IS '파기건수';
COMMENT ON COLUMN surveillance.recording_disposal.size_gb IS '파기용량';
COMMENT ON COLUMN surveillance.recording_disposal.disposed_by IS '처리자 (자동 파기는 SYSTEM)';

-- 모니터링일지 : 관제실 근무조별 감시 기록
CREATE TABLE surveillance.watch_log (
    watch_id                     bigint NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    property_code                char(3) NOT NULL,
    business_date                date NOT NULL,
    shift_code                   varchar(2) NOT NULL,
    observer_user_id             varchar(30) NOT NULL,
    patrol_count                 smallint NOT NULL,
    finding_count                smallint NOT NULL,
    summary                      varchar(500) NOT NULL,
    CONSTRAINT pk_watch_log PRIMARY KEY (watch_id),
    CONSTRAINT uq_watch_log_1 UNIQUE (property_code, business_date, shift_code)
);
COMMENT ON TABLE surveillance.watch_log IS '모니터링일지 - 관제실 근무조별 감시 기록';
COMMENT ON COLUMN surveillance.watch_log.watch_id IS '일지ID';
COMMENT ON COLUMN surveillance.watch_log.property_code IS '사업장코드';
COMMENT ON COLUMN surveillance.watch_log.business_date IS '영업일자';
COMMENT ON COLUMN surveillance.watch_log.shift_code IS '근무조 (01 주간(06시), 02 오후(14시), 03 야간(22시))';
COMMENT ON COLUMN surveillance.watch_log.observer_user_id IS '감시자';
COMMENT ON COLUMN surveillance.watch_log.patrol_count IS '순회점검횟수 (카메라 전체를 한 바퀴 돌려 본 횟수)';
COMMENT ON COLUMN surveillance.watch_log.finding_count IS '특이사항건수';
COMMENT ON COLUMN surveillance.watch_log.summary IS '내용';

-- 감시알림 : 입장, 마감, 머신, 케이지, 카메라에서 올라온 확인 요청
CREATE TABLE surveillance.alert (
    alert_id                     bigint NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    property_code                char(3) NOT NULL,
    business_date                date NOT NULL,
    alert_at                     timestamptz NOT NULL,
    alert_type                   varchar(2) NOT NULL,
    severity                     varchar(2) NOT NULL,
    title                        varchar(200) NOT NULL,
    table_id                     integer,
    machine_id                   integer,
    camera_id                    integer,
    customer_id                  bigint,
    source_id                    bigint,
    alert_status                 varchar(2) NOT NULL DEFAULT '01',
    handled_by                   varchar(30),
    handled_at                   timestamptz,
    handle_note                  varchar(500),
    CONSTRAINT pk_alert PRIMARY KEY (alert_id)
);
COMMENT ON TABLE surveillance.alert IS '감시알림 - 입장, 마감, 머신, 케이지, 카메라에서 올라온 확인 요청';
COMMENT ON COLUMN surveillance.alert.alert_id IS '알림ID';
COMMENT ON COLUMN surveillance.alert.property_code IS '사업장코드';
COMMENT ON COLUMN surveillance.alert.business_date IS '영업일자';
COMMENT ON COLUMN surveillance.alert.alert_at IS '발생일시';
COMMENT ON COLUMN surveillance.alert.alert_type IS '알림구분 (01 출입제한자 입장 시도, 02 테이블 홀드 이상, 03 계수 차이, 04 머신 문열림, 05 고액 현금, 06 카메라 장애, 07 모니터링 발견, 08 티켓 이상)';
COMMENT ON COLUMN surveillance.alert.severity IS '중요도 (01 낮음, 02 보통, 03 높음)';
COMMENT ON COLUMN surveillance.alert.title IS '제목';
COMMENT ON COLUMN surveillance.alert.table_id IS '테이블ID';
COMMENT ON COLUMN surveillance.alert.machine_id IS '머신ID';
COMMENT ON COLUMN surveillance.alert.camera_id IS '카메라ID';
COMMENT ON COLUMN surveillance.alert.customer_id IS '고객ID';
COMMENT ON COLUMN surveillance.alert.source_id IS '발생원천ID';
COMMENT ON COLUMN surveillance.alert.alert_status IS '처리상태 (01 미확인, 02 확인중, 03 사건 전환, 04 이상 없음)';
COMMENT ON COLUMN surveillance.alert.handled_by IS '처리자';
COMMENT ON COLUMN surveillance.alert.handled_at IS '처리일시';
COMMENT ON COLUMN surveillance.alert.handle_note IS '처리내용';

-- 사건 : 영업장에서 일어난 사건과 조사 결과
CREATE TABLE surveillance.incident (
    incident_id                  bigint NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    incident_no                  varchar(20) NOT NULL,
    property_code                char(3) NOT NULL,
    business_date                date NOT NULL,
    occurred_at                  timestamptz NOT NULL,
    incident_type                varchar(2) NOT NULL,
    severity                     varchar(2) NOT NULL,
    alert_id                     bigint,
    table_id                     integer,
    machine_id                   integer,
    customer_id                  bigint,
    employee_id                  bigint,
    loss_amount                  numeric(15,0) NOT NULL DEFAULT 0,
    recovered_amount             numeric(15,0) NOT NULL DEFAULT 0,
    summary                      varchar(1000) NOT NULL,
    incident_status              varchar(2) NOT NULL DEFAULT '01',
    assigned_to                  varchar(30),
    police_reported_yn           char(1) NOT NULL DEFAULT 'N',
    closed_at                    timestamptz,
    conclusion                   varchar(1000),
    CONSTRAINT pk_incident PRIMARY KEY (incident_id),
    CONSTRAINT ck_incident_1 CHECK (recovered_amount <= loss_amount),
    CONSTRAINT ck_incident_2 CHECK ((incident_status = '03') = (closed_at IS NOT NULL))
);
COMMENT ON TABLE surveillance.incident IS '사건 - 영업장에서 일어난 사건과 조사 결과';
COMMENT ON COLUMN surveillance.incident.incident_id IS '사건ID';
COMMENT ON COLUMN surveillance.incident.incident_no IS '사건번호';
COMMENT ON COLUMN surveillance.incident.property_code IS '사업장코드';
COMMENT ON COLUMN surveillance.incident.business_date IS '영업일자';
COMMENT ON COLUMN surveillance.incident.occurred_at IS '발생일시';
COMMENT ON COLUMN surveillance.incident.incident_type IS '사건구분 (01 부정행위 의심, 02 칩스 분실·절도, 03 딜러 착오 지급, 04 고객 분쟁, 05 응급환자, 06 소란, 07 출입제한자, 08 직원 비위 의심, 09 시설·안전)';
COMMENT ON COLUMN surveillance.incident.severity IS '중요도 (01 낮음, 02 보통, 03 높음)';
COMMENT ON COLUMN surveillance.incident.alert_id IS '알림ID';
COMMENT ON COLUMN surveillance.incident.table_id IS '테이블ID';
COMMENT ON COLUMN surveillance.incident.machine_id IS '머신ID';
COMMENT ON COLUMN surveillance.incident.customer_id IS '고객ID';
COMMENT ON COLUMN surveillance.incident.employee_id IS '직원ID';
COMMENT ON COLUMN surveillance.incident.loss_amount IS '손실금액';
COMMENT ON COLUMN surveillance.incident.recovered_amount IS '회수금액';
COMMENT ON COLUMN surveillance.incident.summary IS '내용';
COMMENT ON COLUMN surveillance.incident.incident_status IS '사건상태 (01 접수, 02 조사중, 03 종결)';
COMMENT ON COLUMN surveillance.incident.assigned_to IS '조사담당';
COMMENT ON COLUMN surveillance.incident.police_reported_yn IS '수사기관신고여부';
COMMENT ON COLUMN surveillance.incident.closed_at IS '종결일시';
COMMENT ON COLUMN surveillance.incident.conclusion IS '조사결과';

-- 사건조치 : 사건별 조치 이력
CREATE TABLE surveillance.incident_action (
    action_id                    bigint NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    incident_id                  bigint NOT NULL,
    action_at                    timestamptz NOT NULL,
    action_type                  varchar(2) NOT NULL,
    note                         varchar(500) NOT NULL,
    acted_by                     varchar(30) NOT NULL,
    CONSTRAINT pk_incident_action PRIMARY KEY (action_id)
);
COMMENT ON TABLE surveillance.incident_action IS '사건조치 - 사건별 조치 이력';
COMMENT ON COLUMN surveillance.incident_action.action_id IS '조치ID';
COMMENT ON COLUMN surveillance.incident_action.incident_id IS '사건ID';
COMMENT ON COLUMN surveillance.incident_action.action_at IS '조치일시';
COMMENT ON COLUMN surveillance.incident_action.action_type IS '조치구분 (01 접수, 02 영상 확인, 03 현장 확인, 04 영상 보존, 05 신고, 06 종결)';
COMMENT ON COLUMN surveillance.incident_action.note IS '내용';
COMMENT ON COLUMN surveillance.incident_action.acted_by IS '조치자';

-- 보존영상 : 사건 때문에 보관기간이 지나도 남겨 두는 영상 구간
CREATE TABLE surveillance.evidence (
    evidence_id                  bigint NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    incident_id                  bigint NOT NULL,
    camera_id                    integer NOT NULL,
    business_date                date NOT NULL,
    clip_from                    timestamptz NOT NULL,
    clip_to                      timestamptz NOT NULL,
    file_name                    varchar(200) NOT NULL,
    file_hash                    char(64) NOT NULL,
    hold_until                   date NOT NULL,
    evidence_status              varchar(2) NOT NULL DEFAULT '01',
    stored_by                    varchar(30) NOT NULL,
    stored_at                    timestamptz NOT NULL,
    CONSTRAINT pk_evidence PRIMARY KEY (evidence_id),
    CONSTRAINT ck_evidence_1 CHECK (clip_to > clip_from)
);
COMMENT ON TABLE surveillance.evidence IS '보존영상 - 사건 때문에 보관기간이 지나도 남겨 두는 영상 구간';
COMMENT ON COLUMN surveillance.evidence.evidence_id IS '보존영상ID';
COMMENT ON COLUMN surveillance.evidence.incident_id IS '사건ID';
COMMENT ON COLUMN surveillance.evidence.camera_id IS '카메라ID';
COMMENT ON COLUMN surveillance.evidence.business_date IS '녹화영업일';
COMMENT ON COLUMN surveillance.evidence.clip_from IS '구간시작';
COMMENT ON COLUMN surveillance.evidence.clip_to IS '구간종료';
COMMENT ON COLUMN surveillance.evidence.file_name IS '파일명';
COMMENT ON COLUMN surveillance.evidence.file_hash IS '파일해시 (SHA-256. 보존한 뒤 바뀌지 않았는지 확인한다)';
COMMENT ON COLUMN surveillance.evidence.hold_until IS '보존기한';
COMMENT ON COLUMN surveillance.evidence.evidence_status IS '보존상태 (01 보존, 02 파기)';
COMMENT ON COLUMN surveillance.evidence.stored_by IS '보존처리자';
COMMENT ON COLUMN surveillance.evidence.stored_at IS '보존일시';

-- 영상열람신청 : 영상 열람·반출 신청과 처리. 정보주체의 열람 요구에는 10일 안에 답한다(개인정보 보호법 제35조)
CREATE TABLE surveillance.footage_request (
    request_id                   bigint NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    request_no                   varchar(20) NOT NULL,
    property_code                char(3) NOT NULL,
    requester_type               varchar(2) NOT NULL,
    requester_name               varchar(100) NOT NULL,
    purpose                      varchar(500) NOT NULL,
    document_no                  varchar(50),
    received_date                date NOT NULL,
    due_date                     date NOT NULL,
    camera_id                    integer NOT NULL,
    footage_from                 timestamptz NOT NULL,
    footage_to                   timestamptz NOT NULL,
    masking_yn                   char(1) NOT NULL DEFAULT 'Y',
    request_status               varchar(2) NOT NULL DEFAULT '01',
    provided_type                varchar(2),
    decided_by                   varchar(30),
    decided_at                   timestamptz,
    decision_reason              varchar(500),
    CONSTRAINT pk_footage_request PRIMARY KEY (request_id),
    CONSTRAINT ck_footage_request_1 CHECK (request_status <> '03' OR decision_reason IS NOT NULL)
);
COMMENT ON TABLE surveillance.footage_request IS '영상열람신청 - 영상 열람·반출 신청과 처리. 정보주체의 열람 요구에는 10일 안에 답한다(개인정보 보호법 제35조)';
COMMENT ON COLUMN surveillance.footage_request.request_id IS '신청ID';
COMMENT ON COLUMN surveillance.footage_request.request_no IS '신청번호';
COMMENT ON COLUMN surveillance.footage_request.property_code IS '사업장코드';
COMMENT ON COLUMN surveillance.footage_request.requester_type IS '신청자구분 (01 정보주체 본인, 02 수사기관, 03 감독기관, 04 내부 감사)';
COMMENT ON COLUMN surveillance.footage_request.requester_name IS '신청자';
COMMENT ON COLUMN surveillance.footage_request.purpose IS '목적';
COMMENT ON COLUMN surveillance.footage_request.document_no IS '근거문서번호 (수사기관과 감독기관은 공문 번호)';
COMMENT ON COLUMN surveillance.footage_request.received_date IS '접수일';
COMMENT ON COLUMN surveillance.footage_request.due_date IS '처리기한';
COMMENT ON COLUMN surveillance.footage_request.camera_id IS '카메라ID';
COMMENT ON COLUMN surveillance.footage_request.footage_from IS '영상시작';
COMMENT ON COLUMN surveillance.footage_request.footage_to IS '영상종료';
COMMENT ON COLUMN surveillance.footage_request.masking_yn IS '비식별처리여부 (다른 사람의 얼굴을 가렸는지)';
COMMENT ON COLUMN surveillance.footage_request.request_status IS '신청상태 (01 접수, 02 제공, 03 거절)';
COMMENT ON COLUMN surveillance.footage_request.provided_type IS '제공방법 (01 열람, 02 사본)';
COMMENT ON COLUMN surveillance.footage_request.decided_by IS '처리자';
COMMENT ON COLUMN surveillance.footage_request.decided_at IS '처리일시';
COMMENT ON COLUMN surveillance.footage_request.decision_reason IS '처리사유';

-- ============================== integration (외부연동) ==============================
-- 연동기관 : 연동하는 외부 기관과 설비
CREATE TABLE integration.partner (
    partner_code                 varchar(10) NOT NULL,
    partner_name                 varchar(100) NOT NULL,
    partner_type                 varchar(2) NOT NULL,
    owner_dept                   varchar(50) NOT NULL,
    description                  varchar(500),
    CONSTRAINT pk_partner PRIMARY KEY (partner_code)
);
COMMENT ON TABLE integration.partner IS '연동기관 - 연동하는 외부 기관과 설비';
COMMENT ON COLUMN integration.partner.partner_code IS '기관코드';
COMMENT ON COLUMN integration.partner.partner_name IS '기관명';
COMMENT ON COLUMN integration.partner.partner_type IS '기관구분 (01 공공기관, 02 카지노 설비, 03 금융, 04 판매채널)';
COMMENT ON COLUMN integration.partner.owner_dept IS '담당부서';
COMMENT ON COLUMN integration.partner.description IS '설명';

-- 연동정의 : 연동 종류별 방향, 주기, 재시도 정책
CREATE TABLE integration.interface (
    interface_code               varchar(20) NOT NULL,
    partner_code                 varchar(10) NOT NULL,
    interface_name               varchar(100) NOT NULL,
    direction                    varchar(2) NOT NULL,
    trigger_type                 varchar(2) NOT NULL,
    legal_basis                  varchar(200),
    endpoint_path                varchar(100) NOT NULL,
    timeout_ms                   integer NOT NULL,
    max_attempts                 smallint NOT NULL,
    retry_minutes                smallint NOT NULL,
    interface_status             varchar(2) NOT NULL DEFAULT '01',
    CONSTRAINT pk_interface PRIMARY KEY (interface_code)
);
COMMENT ON TABLE integration.interface IS '연동정의 - 연동 종류별 방향, 주기, 재시도 정책';
COMMENT ON COLUMN integration.interface.interface_code IS '연동코드';
COMMENT ON COLUMN integration.interface.partner_code IS '기관코드';
COMMENT ON COLUMN integration.interface.interface_name IS '연동명';
COMMENT ON COLUMN integration.interface.direction IS '방향 (01 송신, 02 수신)';
COMMENT ON COLUMN integration.interface.trigger_type IS '주기 (01 실시간, 02 하루 한 번, 03 한 달에 한 번)';
COMMENT ON COLUMN integration.interface.legal_basis IS '근거';
COMMENT ON COLUMN integration.interface.endpoint_path IS '주소경로';
COMMENT ON COLUMN integration.interface.timeout_ms IS '응답제한시간';
COMMENT ON COLUMN integration.interface.max_attempts IS '최대시도횟수';
COMMENT ON COLUMN integration.interface.retry_minutes IS '재시도간격';
COMMENT ON COLUMN integration.interface.interface_status IS '사용상태 (01 사용, 02 중지)';

-- 연동전문 : 주고받은 전문. 같은 열쇠의 전문은 한 번만 만든다
CREATE SEQUENCE integration.message_message_id_seq;
CREATE TABLE integration.message (
    message_id                   bigint NOT NULL DEFAULT nextval('integration.message_message_id_seq'),
    created_at                   timestamptz NOT NULL DEFAULT now(),
    business_date                date NOT NULL,
    interface_code               varchar(20) NOT NULL,
    property_code                char(3),
    message_key                  varchar(80) NOT NULL,
    payload                      jsonb NOT NULL,
    message_status               varchar(2) NOT NULL DEFAULT '01',
    attempt_count                smallint NOT NULL DEFAULT 0,
    next_attempt_at              timestamptz,
    completed_at                 timestamptz,
    response_code                varchar(10),
    response_message             varchar(300),
    receipt_no                   varchar(30),
    source_type                  varchar(20),
    source_id                    bigint,
    CONSTRAINT pk_message PRIMARY KEY (message_id, created_at)
) PARTITION BY RANGE (created_at);
ALTER SEQUENCE integration.message_message_id_seq OWNED BY integration.message.message_id;
COMMENT ON TABLE integration.message IS '연동전문 - 주고받은 전문. 같은 열쇠의 전문은 한 번만 만든다';
COMMENT ON COLUMN integration.message.message_id IS '전문ID';
COMMENT ON COLUMN integration.message.created_at IS '생성일시';
COMMENT ON COLUMN integration.message.business_date IS '영업일자';
COMMENT ON COLUMN integration.message.interface_code IS '연동코드';
COMMENT ON COLUMN integration.message.property_code IS '사업장코드';
COMMENT ON COLUMN integration.message.message_key IS '전문열쇠 (보고번호처럼 업무에서 정한 고유 번호)';
COMMENT ON COLUMN integration.message.payload IS '내용';
COMMENT ON COLUMN integration.message.message_status IS '전문상태 (01 대기, 02 성공, 03 재시도 대기, 04 중단)';
COMMENT ON COLUMN integration.message.attempt_count IS '시도횟수';
COMMENT ON COLUMN integration.message.next_attempt_at IS '다음시도일시';
COMMENT ON COLUMN integration.message.completed_at IS '완료일시';
COMMENT ON COLUMN integration.message.response_code IS '응답코드';
COMMENT ON COLUMN integration.message.response_message IS '응답내용';
COMMENT ON COLUMN integration.message.receipt_no IS '접수번호';
COMMENT ON COLUMN integration.message.source_type IS '발생원천 (CTR, STR, REPORT, CARD, METER, FX, OTA)';
COMMENT ON COLUMN integration.message.source_id IS '발생원천ID';

-- 연동시도이력 : 전문을 보낼 때마다 남기는 결과
CREATE SEQUENCE integration.message_attempt_attempt_id_seq;
CREATE TABLE integration.message_attempt (
    attempt_id                   bigint NOT NULL DEFAULT nextval('integration.message_attempt_attempt_id_seq'),
    attempted_at                 timestamptz NOT NULL,
    message_id                   bigint NOT NULL,
    attempt_no                   smallint NOT NULL,
    elapsed_ms                   integer NOT NULL,
    result_code                  varchar(10) NOT NULL,
    result_message               varchar(300),
    CONSTRAINT pk_message_attempt PRIMARY KEY (attempt_id, attempted_at)
) PARTITION BY RANGE (attempted_at);
ALTER SEQUENCE integration.message_attempt_attempt_id_seq OWNED BY integration.message_attempt.attempt_id;
COMMENT ON TABLE integration.message_attempt IS '연동시도이력 - 전문을 보낼 때마다 남기는 결과';
COMMENT ON COLUMN integration.message_attempt.attempt_id IS '시도ID';
COMMENT ON COLUMN integration.message_attempt.attempted_at IS '시도일시';
COMMENT ON COLUMN integration.message_attempt.message_id IS '전문ID';
COMMENT ON COLUMN integration.message_attempt.attempt_no IS '시도순번';
COMMENT ON COLUMN integration.message_attempt.elapsed_ms IS '응답시간';
COMMENT ON COLUMN integration.message_attempt.result_code IS '결과코드';
COMMENT ON COLUMN integration.message_attempt.result_message IS '결과내용';

-- 머신이벤트 : 머신 관제 게이트웨이가 보낸 상태 변화. 코드는 SAS 예외 코드를 따른다
CREATE SEQUENCE integration.machine_event_event_id_seq;
CREATE TABLE integration.machine_event (
    event_id                     bigint NOT NULL DEFAULT nextval('integration.machine_event_event_id_seq'),
    event_at                     timestamptz NOT NULL,
    business_date                date NOT NULL,
    property_code                char(3) NOT NULL,
    machine_id                   integer NOT NULL,
    event_code                   char(2) NOT NULL,
    work_order_no                varchar(20),
    CONSTRAINT pk_machine_event PRIMARY KEY (event_id, event_at)
) PARTITION BY RANGE (event_at);
ALTER SEQUENCE integration.machine_event_event_id_seq OWNED BY integration.machine_event.event_id;
COMMENT ON TABLE integration.machine_event IS '머신이벤트 - 머신 관제 게이트웨이가 보낸 상태 변화. 코드는 SAS 예외 코드를 따른다';
COMMENT ON COLUMN integration.machine_event.event_id IS '이벤트ID';
COMMENT ON COLUMN integration.machine_event.event_at IS '발생일시';
COMMENT ON COLUMN integration.machine_event.business_date IS '영업일자';
COMMENT ON COLUMN integration.machine_event.property_code IS '사업장코드';
COMMENT ON COLUMN integration.machine_event.machine_id IS '머신ID';
COMMENT ON COLUMN integration.machine_event.event_code IS '이벤트코드 (11 문 열림, 12 문 닫힘, 17 전원 켜짐, 18 전원 꺼짐, 1B 현금함 분리, 1C 현금함 장착, 27 현금함 가득 참, 28 지폐 걸림, 60 프린터 통신 오류, 61 용지 없음)';
COMMENT ON COLUMN integration.machine_event.work_order_no IS '작업번호 (예정된 작업이면 적힌다. 문 열림에 작업번호가 없으면 서베일런스에 알린다)';

-- 카드매입정산 : 호텔 카드 결제의 매입 요청과 입금 확인
CREATE TABLE integration.card_settlement (
    settlement_id                bigint NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    property_code                char(3) NOT NULL,
    business_date                date NOT NULL,
    approval_count               integer NOT NULL,
    approval_amount              numeric(15,0) NOT NULL,
    fee_amount                   numeric(15,0) NOT NULL,
    deposit_due_date             date NOT NULL,
    deposit_amount               numeric(15,0),
    deposit_date                 date,
    settlement_status            varchar(2) NOT NULL DEFAULT '01',
    CONSTRAINT pk_card_settlement PRIMARY KEY (settlement_id),
    CONSTRAINT uq_card_settlement_1 UNIQUE (property_code, business_date)
);
COMMENT ON TABLE integration.card_settlement IS '카드매입정산 - 호텔 카드 결제의 매입 요청과 입금 확인';
COMMENT ON COLUMN integration.card_settlement.settlement_id IS '정산ID';
COMMENT ON COLUMN integration.card_settlement.property_code IS '사업장코드';
COMMENT ON COLUMN integration.card_settlement.business_date IS '영업일자';
COMMENT ON COLUMN integration.card_settlement.approval_count IS '승인건수';
COMMENT ON COLUMN integration.card_settlement.approval_amount IS '승인금액';
COMMENT ON COLUMN integration.card_settlement.fee_amount IS '수수료';
COMMENT ON COLUMN integration.card_settlement.deposit_due_date IS '입금예정일';
COMMENT ON COLUMN integration.card_settlement.deposit_amount IS '입금액';
COMMENT ON COLUMN integration.card_settlement.deposit_date IS '입금일';
COMMENT ON COLUMN integration.card_settlement.settlement_status IS '정산상태 (01 매입 요청, 02 입금 완료, 03 금액 차이)';

-- ============================== accounting (회계) ==============================
-- 계정과목 : 총계정원장 계정과목
CREATE TABLE accounting.gl_account (
    account_code                 varchar(10) NOT NULL,
    account_name                 varchar(100) NOT NULL,
    account_type                 varchar(2) NOT NULL,
    use_yn                       char(1) NOT NULL DEFAULT 'Y',
    CONSTRAINT pk_gl_account PRIMARY KEY (account_code)
);
COMMENT ON TABLE accounting.gl_account IS '계정과목 - 총계정원장 계정과목';
COMMENT ON COLUMN accounting.gl_account.account_code IS '계정코드';
COMMENT ON COLUMN accounting.gl_account.account_name IS '계정과목명';
COMMENT ON COLUMN accounting.gl_account.account_type IS '계정구분 (01 자산, 02 부채, 03 자본, 04 수익, 05 비용)';
COMMENT ON COLUMN accounting.gl_account.use_yn IS '사용여부';

-- 회계분개 : 영업일 마감이 만드는 전표. 전표번호마다 차변과 대변의 합이 같다
CREATE SEQUENCE accounting.journal_entry_entry_id_seq;
CREATE TABLE accounting.journal_entry (
    entry_id                     bigint NOT NULL DEFAULT nextval('accounting.journal_entry_entry_id_seq'),
    entry_date                   date NOT NULL,
    journal_no                   varchar(30) NOT NULL,
    line_no                      smallint NOT NULL,
    property_code                char(3) NOT NULL,
    account_code                 varchar(10) NOT NULL,
    debit_amount                 numeric(18,0) NOT NULL DEFAULT 0,
    credit_amount                numeric(18,0) NOT NULL DEFAULT 0,
    source_type                  varchar(20) NOT NULL,
    description                  varchar(200) NOT NULL,
    posted_at                    timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT pk_journal_entry PRIMARY KEY (entry_id, entry_date),
    CONSTRAINT ck_journal_entry_1 CHECK (debit_amount >= 0 AND credit_amount >= 0 AND (debit_amount = 0 OR credit_amount = 0))
) PARTITION BY RANGE (entry_date);
ALTER SEQUENCE accounting.journal_entry_entry_id_seq OWNED BY accounting.journal_entry.entry_id;
COMMENT ON TABLE accounting.journal_entry IS '회계분개 - 영업일 마감이 만드는 전표. 전표번호마다 차변과 대변의 합이 같다';
COMMENT ON COLUMN accounting.journal_entry.entry_id IS '분개ID';
COMMENT ON COLUMN accounting.journal_entry.entry_date IS '전표일자';
COMMENT ON COLUMN accounting.journal_entry.journal_no IS '전표번호';
COMMENT ON COLUMN accounting.journal_entry.line_no IS '줄번호';
COMMENT ON COLUMN accounting.journal_entry.property_code IS '사업장코드';
COMMENT ON COLUMN accounting.journal_entry.account_code IS '계정코드';
COMMENT ON COLUMN accounting.journal_entry.debit_amount IS '차변금액';
COMMENT ON COLUMN accounting.journal_entry.credit_amount IS '대변금액';
COMMENT ON COLUMN accounting.journal_entry.source_type IS '발생업무 (CASINO, MACHINE, CAGE, HOTEL, FACILITY, LEVY, PAYROLL)';
COMMENT ON COLUMN accounting.journal_entry.description IS '적요';
COMMENT ON COLUMN accounting.journal_entry.posted_at IS '전기일시';

-- ============================== dw (데이터웨어하우스) ==============================
-- 날짜차원 : 날짜 속성
CREATE TABLE dw.dim_date (
    date_key                     date NOT NULL,
    year_no                      smallint NOT NULL,
    quarter_no                   smallint NOT NULL,
    month_start                  date NOT NULL,
    weekday_name                 varchar(3) NOT NULL,
    holiday_yn                   char(1) NOT NULL,
    season_name                  varchar(20) NOT NULL,
    CONSTRAINT pk_dim_date PRIMARY KEY (date_key)
);
COMMENT ON TABLE dw.dim_date IS '날짜차원 - 날짜 속성';
COMMENT ON COLUMN dw.dim_date.date_key IS '날짜';
COMMENT ON COLUMN dw.dim_date.year_no IS '연도';
COMMENT ON COLUMN dw.dim_date.quarter_no IS '분기';
COMMENT ON COLUMN dw.dim_date.month_start IS '월 (그 달의 1일)';
COMMENT ON COLUMN dw.dim_date.weekday_name IS '요일';
COMMENT ON COLUMN dw.dim_date.holiday_yn IS '공휴일여부';
COMMENT ON COLUMN dw.dim_date.season_name IS '시즌';

-- 사업장차원 : 사업장과 법인 속성
CREATE TABLE dw.dim_property (
    property_code                char(3) NOT NULL,
    property_name                varchar(100) NOT NULL,
    short_name                   varchar(20) NOT NULL,
    company_name                 varchar(100) NOT NULL,
    type_name                    varchar(20) NOT NULL,
    sort_order                   smallint NOT NULL,
    CONSTRAINT pk_dim_property PRIMARY KEY (property_code)
);
COMMENT ON TABLE dw.dim_property IS '사업장차원 - 사업장과 법인 속성';
COMMENT ON COLUMN dw.dim_property.property_code IS '사업장코드';
COMMENT ON COLUMN dw.dim_property.property_name IS '사업장명';
COMMENT ON COLUMN dw.dim_property.short_name IS '약칭';
COMMENT ON COLUMN dw.dim_property.company_name IS '법인명';
COMMENT ON COLUMN dw.dim_property.type_name IS '사업장구분명';
COMMENT ON COLUMN dw.dim_property.sort_order IS '정렬순서';

-- 게임차원 : 게임 속성
CREATE TABLE dw.dim_game (
    game_code                    varchar(4) NOT NULL,
    game_name                    varchar(30) NOT NULL,
    class_name                   varchar(20) NOT NULL,
    expected_hold                numeric(5,3) NOT NULL,
    CONSTRAINT pk_dim_game PRIMARY KEY (game_code)
);
COMMENT ON TABLE dw.dim_game IS '게임차원 - 게임 속성';
COMMENT ON COLUMN dw.dim_game.game_code IS '게임코드';
COMMENT ON COLUMN dw.dim_game.game_name IS '게임명';
COMMENT ON COLUMN dw.dim_game.class_name IS '게임구분명';
COMMENT ON COLUMN dw.dim_game.expected_hold IS '기준홀드율';

-- 카지노일별사실 : 날짜·사업장·게임별 드롭, 매출, 이론매출
CREATE TABLE dw.fact_casino_day (
    date_key                     date NOT NULL,
    property_code                char(3) NOT NULL,
    game_code                    varchar(4) NOT NULL,
    unit_count                   integer NOT NULL,
    drop_amount                  numeric(15,0) NOT NULL,
    win_amount                   numeric(15,0) NOT NULL,
    theo_win                     numeric(15,0) NOT NULL,
    turnover                     numeric(15,0) NOT NULL,
    session_count                integer NOT NULL,
    CONSTRAINT pk_fact_casino_day PRIMARY KEY (date_key, property_code, game_code)
);
COMMENT ON TABLE dw.fact_casino_day IS '카지노일별사실 - 날짜·사업장·게임별 드롭, 매출, 이론매출';
COMMENT ON COLUMN dw.fact_casino_day.date_key IS '날짜';
COMMENT ON COLUMN dw.fact_casino_day.property_code IS '사업장코드';
COMMENT ON COLUMN dw.fact_casino_day.game_code IS '게임코드';
COMMENT ON COLUMN dw.fact_casino_day.unit_count IS '가동기구수';
COMMENT ON COLUMN dw.fact_casino_day.drop_amount IS '드롭';
COMMENT ON COLUMN dw.fact_casino_day.win_amount IS '매출';
COMMENT ON COLUMN dw.fact_casino_day.theo_win IS '이론매출';
COMMENT ON COLUMN dw.fact_casino_day.turnover IS '총베팅액';
COMMENT ON COLUMN dw.fact_casino_day.session_count IS '게임기록수';

-- 입장일별사실 : 날짜·사업장·국적·등급별 입장과 소비
CREATE TABLE dw.fact_visit_day (
    date_key                     date NOT NULL,
    property_code                char(3) NOT NULL,
    nationality_code             char(3) NOT NULL,
    tier_code                    varchar(2) NOT NULL,
    visit_count                  integer NOT NULL,
    drop_amount                  numeric(15,0) NOT NULL,
    win_amount                   numeric(15,0) NOT NULL,
    CONSTRAINT pk_fact_visit_day PRIMARY KEY (date_key, property_code, nationality_code, tier_code)
);
COMMENT ON TABLE dw.fact_visit_day IS '입장일별사실 - 날짜·사업장·국적·등급별 입장과 소비';
COMMENT ON COLUMN dw.fact_visit_day.date_key IS '날짜';
COMMENT ON COLUMN dw.fact_visit_day.property_code IS '사업장코드';
COMMENT ON COLUMN dw.fact_visit_day.nationality_code IS '국적코드';
COMMENT ON COLUMN dw.fact_visit_day.tier_code IS '등급코드';
COMMENT ON COLUMN dw.fact_visit_day.visit_count IS '입장수';
COMMENT ON COLUMN dw.fact_visit_day.drop_amount IS '드롭';
COMMENT ON COLUMN dw.fact_visit_day.win_amount IS '매출';

-- 매출일별사실 : 날짜·사업장·부문별 매출
CREATE TABLE dw.fact_revenue_day (
    date_key                     date NOT NULL,
    property_code                char(3) NOT NULL,
    revenue_type                 varchar(2) NOT NULL,
    gross_amount                 numeric(15,0) NOT NULL,
    comp_amount                  numeric(15,0) NOT NULL DEFAULT 0,
    CONSTRAINT pk_fact_revenue_day PRIMARY KEY (date_key, property_code, revenue_type)
);
COMMENT ON TABLE dw.fact_revenue_day IS '매출일별사실 - 날짜·사업장·부문별 매출';
COMMENT ON COLUMN dw.fact_revenue_day.date_key IS '날짜';
COMMENT ON COLUMN dw.fact_revenue_day.property_code IS '사업장코드';
COMMENT ON COLUMN dw.fact_revenue_day.revenue_type IS '매출부문 (01 테이블, 02 머신, 03 객실, 04 식음, 05 기타 부대시설)';
COMMENT ON COLUMN dw.fact_revenue_day.gross_amount IS '총매출';
COMMENT ON COLUMN dw.fact_revenue_day.comp_amount IS '콤프금액';

-- 인건비월별사실 : 월·사업장·부문별 인원, 근로시간, 인건비
CREATE TABLE dw.fact_labor_month (
    month_key                    date NOT NULL,
    property_code                char(3) NOT NULL,
    segment_code                 varchar(2) NOT NULL,
    head_count                   integer NOT NULL,
    worked_hours                 numeric(12,1) NOT NULL,
    overtime_hours               numeric(12,1) NOT NULL,
    labor_cost                   numeric(15,0) NOT NULL,
    CONSTRAINT pk_fact_labor_month PRIMARY KEY (month_key, property_code, segment_code)
);
COMMENT ON TABLE dw.fact_labor_month IS '인건비월별사실 - 월·사업장·부문별 인원, 근로시간, 인건비';
COMMENT ON COLUMN dw.fact_labor_month.month_key IS '월';
COMMENT ON COLUMN dw.fact_labor_month.property_code IS '사업장코드';
COMMENT ON COLUMN dw.fact_labor_month.segment_code IS '원가부문';
COMMENT ON COLUMN dw.fact_labor_month.head_count IS '인원';
COMMENT ON COLUMN dw.fact_labor_month.worked_hours IS '근로시간';
COMMENT ON COLUMN dw.fact_labor_month.overtime_hours IS '연장시간';
COMMENT ON COLUMN dw.fact_labor_month.labor_cost IS '인건비';

-- 고객가치 : 달마다 만드는 고객별 최근성·빈도·금액 점수
CREATE TABLE dw.customer_value (
    snapshot_month               date NOT NULL,
    customer_id                  bigint NOT NULL,
    visit_count                  integer NOT NULL,
    last_visit_date              date NOT NULL,
    theo_win                     numeric(15,0) NOT NULL,
    actual_win                   numeric(15,0) NOT NULL,
    comp_amount                  numeric(15,0) NOT NULL,
    segment_code                 varchar(2) NOT NULL,
    CONSTRAINT pk_customer_value PRIMARY KEY (snapshot_month, customer_id)
);
COMMENT ON TABLE dw.customer_value IS '고객가치 - 달마다 만드는 고객별 최근성·빈도·금액 점수';
COMMENT ON COLUMN dw.customer_value.snapshot_month IS '기준월';
COMMENT ON COLUMN dw.customer_value.customer_id IS '고객ID';
COMMENT ON COLUMN dw.customer_value.visit_count IS '12개월방문수';
COMMENT ON COLUMN dw.customer_value.last_visit_date IS '최근방문일';
COMMENT ON COLUMN dw.customer_value.theo_win IS '12개월이론매출';
COMMENT ON COLUMN dw.customer_value.actual_win IS '12개월매출';
COMMENT ON COLUMN dw.customer_value.comp_amount IS '12개월콤프';
COMMENT ON COLUMN dw.customer_value.segment_code IS '고객군 (01 핵심, 02 성장, 03 일반, 04 이탈 위험, 05 휴면)';

-- 데이터품질결과 : 영업일마다 돌리는 데이터 품질 점검 결과
CREATE TABLE dw.dq_result (
    check_date                   date NOT NULL,
    check_code                   varchar(10) NOT NULL,
    check_name                   varchar(200) NOT NULL,
    error_count                  integer NOT NULL,
    checked_at                   timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT pk_dq_result PRIMARY KEY (check_date, check_code)
);
COMMENT ON TABLE dw.dq_result IS '데이터품질결과 - 영업일마다 돌리는 데이터 품질 점검 결과';
COMMENT ON COLUMN dw.dq_result.check_date IS '점검일';
COMMENT ON COLUMN dw.dq_result.check_code IS '점검코드';
COMMENT ON COLUMN dw.dq_result.check_name IS '점검항목';
COMMENT ON COLUMN dw.dq_result.error_count IS '오류건수';
COMMENT ON COLUMN dw.dq_result.checked_at IS '점검일시';

-- ============================== audit (감사/보안) ==============================
-- 감사로그 : 누가 언제 무엇을 바꿨는지. 고치거나 지울 수 없다
CREATE SEQUENCE audit.audit_log_audit_id_seq;
CREATE TABLE audit.audit_log (
    audit_id                     bigint NOT NULL DEFAULT nextval('audit.audit_log_audit_id_seq'),
    logged_at                    timestamptz NOT NULL,
    user_id                      varchar(30) NOT NULL,
    action_type                  varchar(10) NOT NULL,
    target_schema                varchar(30),
    target_table                 varchar(63),
    target_key                   varchar(100),
    customer_id                  bigint,
    client_ip                    inet,
    app_name                     varchar(50),
    before_data                  jsonb,
    after_data                   jsonb,
    result_code                  varchar(2) NOT NULL DEFAULT '01',
    CONSTRAINT pk_audit_log PRIMARY KEY (audit_id, logged_at)
) PARTITION BY RANGE (logged_at);
ALTER SEQUENCE audit.audit_log_audit_id_seq OWNED BY audit.audit_log.audit_id;
COMMENT ON TABLE audit.audit_log IS '감사로그 - 누가 언제 무엇을 바꿨는지. 고치거나 지울 수 없다';
COMMENT ON COLUMN audit.audit_log.audit_id IS '감사로그ID';
COMMENT ON COLUMN audit.audit_log.logged_at IS '기록일시';
COMMENT ON COLUMN audit.audit_log.user_id IS '사용자ID';
COMMENT ON COLUMN audit.audit_log.action_type IS '행위구분 (LOGIN, LOGOUT, INSERT, UPDATE, DELETE, APPROVE, EXPORT)';
COMMENT ON COLUMN audit.audit_log.target_schema IS '대상스키마';
COMMENT ON COLUMN audit.audit_log.target_table IS '대상테이블';
COMMENT ON COLUMN audit.audit_log.target_key IS '대상키';
COMMENT ON COLUMN audit.audit_log.customer_id IS '고객ID';
COMMENT ON COLUMN audit.audit_log.client_ip IS '접속IP';
COMMENT ON COLUMN audit.audit_log.app_name IS '프로그램명';
COMMENT ON COLUMN audit.audit_log.before_data IS '변경전';
COMMENT ON COLUMN audit.audit_log.after_data IS '변경후';
COMMENT ON COLUMN audit.audit_log.result_code IS '결과 (01 성공, 02 실패)';

-- 개인정보접근기록 : 직원이 고객 정보를 볼 때마다 남기는 기록
CREATE SEQUENCE audit.personal_data_access_log_access_id_seq;
CREATE TABLE audit.personal_data_access_log (
    access_id                    bigint NOT NULL DEFAULT nextval('audit.personal_data_access_log_access_id_seq'),
    accessed_at                  timestamptz NOT NULL,
    user_id                      varchar(30) NOT NULL,
    customer_id                  bigint,
    access_type                  varchar(2) NOT NULL,
    purpose_code                 varchar(2) NOT NULL,
    menu_code                    varchar(30),
    client_ip                    inet,
    record_count                 integer NOT NULL DEFAULT 1,
    CONSTRAINT pk_personal_data_access_log PRIMARY KEY (access_id, accessed_at)
) PARTITION BY RANGE (accessed_at);
ALTER SEQUENCE audit.personal_data_access_log_access_id_seq OWNED BY audit.personal_data_access_log.access_id;
COMMENT ON TABLE audit.personal_data_access_log IS '개인정보접근기록 - 직원이 고객 정보를 볼 때마다 남기는 기록';
COMMENT ON COLUMN audit.personal_data_access_log.access_id IS '접근기록ID';
COMMENT ON COLUMN audit.personal_data_access_log.accessed_at IS '접근일시';
COMMENT ON COLUMN audit.personal_data_access_log.user_id IS '사용자ID';
COMMENT ON COLUMN audit.personal_data_access_log.customer_id IS '고객ID (영상 열람처럼 고객을 특정할 수 없으면 비운다)';
COMMENT ON COLUMN audit.personal_data_access_log.access_type IS '접근유형 (01 조회, 02 신분증 번호 열람, 03 다운로드, 04 영상 열람)';
COMMENT ON COLUMN audit.personal_data_access_log.purpose_code IS '접근목적 (01 입장 확인, 02 거래 처리, 03 투숙 업무, 04 준법 업무, 05 감시·사건, 06 고객 응대)';
COMMENT ON COLUMN audit.personal_data_access_log.menu_code IS '화면';
COMMENT ON COLUMN audit.personal_data_access_log.client_ip IS '접속IP';
COMMENT ON COLUMN audit.personal_data_access_log.record_count IS '조회건수';

-- ============================== digital (디지털채널) ==============================
-- 온라인회원 : 고객 사이트 로그인 계정
CREATE TABLE digital.online_account (
    account_id                   bigint NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    customer_id                  bigint NOT NULL,
    login_id                     varchar(50) NOT NULL,
    password_hash                varchar(200),
    account_status               varchar(2) NOT NULL DEFAULT '01',
    login_fail_count             smallint NOT NULL DEFAULT 0,
    locked_until                 timestamptz,
    last_login_at                timestamptz,
    joined_at                    timestamptz NOT NULL,
    CONSTRAINT pk_online_account PRIMARY KEY (account_id)
);
COMMENT ON TABLE digital.online_account IS '온라인회원 - 고객 사이트 로그인 계정';
COMMENT ON COLUMN digital.online_account.account_id IS '계정ID';
COMMENT ON COLUMN digital.online_account.customer_id IS '고객ID';
COMMENT ON COLUMN digital.online_account.login_id IS '로그인ID';
COMMENT ON COLUMN digital.online_account.password_hash IS '비밀번호해시 (Argon2id PHC 문자열. 생성된 계정은 비어 있어 체험 로그인만 된다)';
COMMENT ON COLUMN digital.online_account.account_status IS '계정상태 (01 정상, 02 잠김, 03 탈퇴)';
COMMENT ON COLUMN digital.online_account.login_fail_count IS '연속로그인실패횟수';
COMMENT ON COLUMN digital.online_account.locked_until IS '잠금해제일시';
COMMENT ON COLUMN digital.online_account.last_login_at IS '최종로그인일시';
COMMENT ON COLUMN digital.online_account.joined_at IS '가입일시';

-- 웹세션 : 로그인 세션. 토큰은 해시만 저장한다
CREATE TABLE digital.web_session (
    token_hash                   char(64) NOT NULL,
    user_type                    varchar(2) NOT NULL,
    account_id                   bigint,
    user_id                      varchar(30),
    created_at                   timestamptz NOT NULL DEFAULT now(),
    last_seen_at                 timestamptz NOT NULL DEFAULT now(),
    expires_at                   timestamptz NOT NULL,
    client_ip                    inet,
    CONSTRAINT pk_web_session PRIMARY KEY (token_hash),
    CONSTRAINT ck_web_session_1 CHECK ((user_type = '01') = (account_id IS NOT NULL))
);
COMMENT ON TABLE digital.web_session IS '웹세션 - 로그인 세션. 토큰은 해시만 저장한다';
COMMENT ON COLUMN digital.web_session.token_hash IS '토큰해시';
COMMENT ON COLUMN digital.web_session.user_type IS '사용자구분 (01 고객, 02 직원)';
COMMENT ON COLUMN digital.web_session.account_id IS '계정ID';
COMMENT ON COLUMN digital.web_session.user_id IS '직원사용자ID';
COMMENT ON COLUMN digital.web_session.created_at IS '생성일시';
COMMENT ON COLUMN digital.web_session.last_seen_at IS '최근접속일시';
COMMENT ON COLUMN digital.web_session.expires_at IS '만료일시';
COMMENT ON COLUMN digital.web_session.client_ip IS '접속IP';

-- 로그인이력 : 고객 사이트 로그인 시도
CREATE SEQUENCE digital.login_history_login_history_id_seq;
CREATE TABLE digital.login_history (
    login_history_id             bigint NOT NULL DEFAULT nextval('digital.login_history_login_history_id_seq'),
    attempted_at                 timestamptz NOT NULL,
    account_id                   bigint NOT NULL,
    access_channel               varchar(2) NOT NULL,
    client_ip                    inet,
    success_yn                   char(1) NOT NULL,
    CONSTRAINT pk_login_history PRIMARY KEY (login_history_id, attempted_at)
) PARTITION BY RANGE (attempted_at);
ALTER SEQUENCE digital.login_history_login_history_id_seq OWNED BY digital.login_history.login_history_id;
COMMENT ON TABLE digital.login_history IS '로그인이력 - 고객 사이트 로그인 시도';
COMMENT ON COLUMN digital.login_history.login_history_id IS '로그인이력ID';
COMMENT ON COLUMN digital.login_history.attempted_at IS '시도일시';
COMMENT ON COLUMN digital.login_history.account_id IS '계정ID';
COMMENT ON COLUMN digital.login_history.access_channel IS '접속채널 (01 PC웹, 02 모바일웹)';
COMMENT ON COLUMN digital.login_history.client_ip IS '접속IP';
COMMENT ON COLUMN digital.login_history.success_yn IS '성공여부';

-- 공지사항 : 고객 사이트 공지
CREATE TABLE digital.notice (
    notice_id                    integer NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    title                        varchar(200) NOT NULL,
    body                         varchar(4000) NOT NULL,
    published_date               date NOT NULL,
    pinned_yn                    char(1) NOT NULL DEFAULT 'N',
    CONSTRAINT pk_notice PRIMARY KEY (notice_id)
);
COMMENT ON TABLE digital.notice IS '공지사항 - 고객 사이트 공지';
COMMENT ON COLUMN digital.notice.notice_id IS '공지ID';
COMMENT ON COLUMN digital.notice.title IS '제목';
COMMENT ON COLUMN digital.notice.body IS '내용';
COMMENT ON COLUMN digital.notice.published_date IS '게시일';
COMMENT ON COLUMN digital.notice.pinned_yn IS '상단고정여부';

-- 자주묻는질문 : 고객 사이트 FAQ
CREATE TABLE digital.faq (
    faq_id                       integer NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    faq_category                 varchar(2) NOT NULL,
    question                     varchar(300) NOT NULL,
    answer                       varchar(2000) NOT NULL,
    sort_order                   integer NOT NULL,
    CONSTRAINT pk_faq PRIMARY KEY (faq_id)
);
COMMENT ON TABLE digital.faq IS '자주묻는질문 - 고객 사이트 FAQ';
COMMENT ON COLUMN digital.faq.faq_id IS 'FAQ ID';
COMMENT ON COLUMN digital.faq.faq_category IS '분류 (01 객실 예약, 02 멤버십, 03 카지노 이용, 04 개인정보)';
COMMENT ON COLUMN digital.faq.question IS '질문';
COMMENT ON COLUMN digital.faq.answer IS '답변';
COMMENT ON COLUMN digital.faq.sort_order IS '정렬순서';

-- 1:1문의 : 고객 문의와 답변
CREATE TABLE digital.inquiry (
    inquiry_id                   bigint NOT NULL GENERATED BY DEFAULT AS IDENTITY,
    customer_id                  bigint NOT NULL,
    inquiry_category             varchar(2) NOT NULL,
    title                        varchar(200) NOT NULL,
    body                         varchar(2000) NOT NULL,
    asked_at                     timestamptz NOT NULL,
    inquiry_status               varchar(2) NOT NULL DEFAULT '01',
    answer                       varchar(2000),
    answered_at                  timestamptz,
    answered_by                  varchar(30),
    CONSTRAINT pk_inquiry PRIMARY KEY (inquiry_id)
);
COMMENT ON TABLE digital.inquiry IS '1:1문의 - 고객 문의와 답변';
COMMENT ON COLUMN digital.inquiry.inquiry_id IS '문의ID';
COMMENT ON COLUMN digital.inquiry.customer_id IS '고객ID';
COMMENT ON COLUMN digital.inquiry.inquiry_category IS '분류 (01 객실 예약, 02 멤버십, 03 카지노 이용, 04 개인정보)';
COMMENT ON COLUMN digital.inquiry.title IS '제목';
COMMENT ON COLUMN digital.inquiry.body IS '내용';
COMMENT ON COLUMN digital.inquiry.asked_at IS '문의일시';
COMMENT ON COLUMN digital.inquiry.inquiry_status IS '문의상태 (01 답변 대기, 02 답변 완료)';
COMMENT ON COLUMN digital.inquiry.answer IS '답변';
COMMENT ON COLUMN digital.inquiry.answered_at IS '답변일시';
COMMENT ON COLUMN digital.inquiry.answered_by IS '답변자';

-- 완료: 스키마/테이블 생성
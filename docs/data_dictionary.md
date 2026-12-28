# casino 데이터 사전 (테이블/컬럼 정의서)

자동 생성: `casino gen ddl` (원본: `crates/casino-model`)

- 스키마 16개, 테이블 118개, 컬럼 1073개, 관계 212개
- 파티션 테이블: `resort.facility_sale`, `customer.point_ledger`, `casino.admission`, `casino.play_session`, `cage.cage_transaction`, `tito.ticket_event`, `hotel.folio_line`, `hr.work_schedule`, `integration.message`, `integration.message_attempt`, `integration.machine_event`, `accounting.journal_entry`, `audit.audit_log`, `audit.personal_data_access_log`, `digital.login_history`

## 스키마 개요

| 스키마 | 한글명 | 설명 | 테이블 수 |
|---|---|---|---|
| `common` | 공통 | 공통코드, 국가·통화, 영업달력, 시스템 사용자, 영업일, 업무 기준값, 배치이력 | 9 |
| `resort` | 복합리조트 | IR(복합리조트) 법인·사업장·부대업장, 인허가, 부대업장 매출, 경영목표 | 6 |
| `customer` | 고객 | 카지노와 호텔이 함께 쓰는 고객, 신분증, 동의, 멤버십·포인트·콤프, 출입제한 | 9 |
| `casino` | 카지노운영 | CMS. 입장, 테이블·머신, 게임기록, 칩스전표, 계수, 테이블·머신·카지노 일마감, 마감 차이 | 15 |
| `cage` | 케이지 | 환전, 칩스 교환, 크레딧, 현금·칩스 시재 마감 | 6 |
| `tito` | 티켓 | TITO. 머신 티켓의 발권과 회수, 무인 교환기 | 3 |
| `hotel` | 호텔 | PMS. 객실·요금·예약·투숙·고객계정, 객실정비, 야간감사(영업일 마감) | 11 |
| `pricing` | 단가관리 | 품목·공급사·단가계약, 단가변경 결재, 발주, 메뉴 원가 | 9 |
| `hr` | 인사 | 부서·직원, 근무기록, 휴가, 급여, 법정교육 | 6 |
| `compliance` | 준법 | 고객확인, 의심거래 탐지, CTR·STR, 검사, 기금·세금, 감독기관 보고 | 8 |
| `surveillance` | 서베일런스 | 카메라, 녹화 보관·파기, 모니터링, 감시 알림, 사건, 보존 영상, 영상 열람·반출 | 11 |
| `integration` | 외부연동 | 머신 관제, 금융정보분석원, 감독기관, 카드사, 환율, 온라인여행사 연동과 재시도 | 6 |
| `accounting` | 회계 | 계정과목, 영업일 마감이 만드는 회계분개 | 2 |
| `dw` | 데이터웨어하우스 | DW. 차원과 일별 사실, 고객가치, 데이터 품질 점검 | 9 |
| `audit` | 감사/보안 | 시스템 감사로그, 개인정보 접근기록 | 2 |
| `digital` | 디지털채널 | 고객 사이트 회원·세션, 로그인 이력, 문의, 공지, FAQ | 6 |

## common (공통)

### `common.code_group` — 코드그룹

공통코드의 분류 그룹(예: TICKET_STATUS)  
구분: reference  
SF=1 예상 행수: 103

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `code_group_id` | 코드그룹ID | varchar(30) |  | PK |  |  |
| `code_group_name` | 코드그룹명 | varchar(100) |  |  |  |  |
| `description` | 설명 | varchar(500) | Y |  |  |  |
| `use_yn` | 사용여부 | char(1) |  |  |  | 기본값 'Y' |
| `created_at` | 생성일시 | timestamptz |  |  |  | 기본값 now() |

참조하는 테이블: `common.code.code_group_id`

### `common.code` — 공통코드

코드그룹별 코드값과 코드명  
구분: reference  
SF=1 예상 행수: 391

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `code_group_id` | 코드그룹ID | varchar(30) |  | PK,FK | `common.code_group.code_group_id` |  |
| `code` | 코드 | varchar(20) |  | PK |  |  |
| `code_name` | 코드명 | varchar(100) |  |  |  |  |
| `sort_order` | 정렬순서 | integer |  |  |  | 기본값 0 |
| `attr1` | 추가속성1 | varchar(100) | Y |  |  |  |
| `use_yn` | 사용여부 | char(1) |  |  |  | 기본값 'Y' |

### `common.country` — 국가

국적과 통화. 고객 국적과 환전 통화에 쓴다  
구분: reference  
SF=1 예상 행수: 16

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `country_code` | 국가코드 | char(3) |  | PK |  | ISO 3166-1 alpha-3 |
| `country_name` | 국가명 | varchar(50) |  |  |  |  |
| `currency_code` | 통화코드 | char(3) |  |  |  | ISO 4217 |
| `exchange_yn` | 환전취급여부 | char(1) |  |  |  | 케이지에서 사고파는 통화인지. 같은 통화를 쓰는 나라 가운데 하나만 Y 기본값 'N' |
| `sort_order` | 정렬순서 | integer |  |  |  | 기본값 0 |

참조하는 테이블: `customer.customer.nationality_code`, `customer.identity_document.issuing_country_code`, `casino.admission.nationality_code`(논리)

### `common.calendar` — 영업달력

날짜별 요일, 공휴일, 수요지수. 객실 요금과 체험용 영업 시뮬레이터가 쓴다  
구분: reference  
SF=1 예상 행수: 1,100

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `calendar_date` | 날짜 | date |  | PK |  |  |
| `weekday_no` | 요일번호 | smallint |  |  |  | 1 월요일 … 7 일요일 |
| `holiday_name` | 공휴일명 | varchar(50) | Y |  |  |  |
| `season_code` | 시즌구분 | varchar(2) |  |  |  | 01 비수기, 02 평수기, 03 성수기 |
| `demand_index` | 수요지수 | numeric(5,3) |  |  |  | 1.000 이 평균인 날 |

### `common.app_user` — 시스템사용자

업무시스템 사용자. 역할로 업무를, 사업장으로 데이터 범위를 제한한다  
구분: master  
SF=1 예상 행수: 1,120

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `user_id` | 사용자ID | varchar(30) |  | PK |  |  |
| `employee_id` | 직원ID | bigint | Y | FK | `hr.employee.employee_id` |  |
| `user_name` | 사용자명 | varchar(50) |  |  |  |  |
| `dept_name` | 부서명 | varchar(100) | Y |  |  |  |
| `role_code` | 역할코드 | varchar(20) |  |  |  | EXECUTIVE, CASINO_MANAGER, PIT, COUNT, CAGE, ENTRY, HOST, FRONT, NIGHT_AUDIT, HR, PURCHASE, COMPLIANCE, SURVEILLANCE, IT_OPS, SYSTEM |
| `property_code` | 담당사업장 | char(3) | Y | FK | `resort.property.property_code` | 비어 있으면 모든 사업장 |
| `email` | 이메일 | varchar(100) | Y |  |  |  |
| `user_status` | 사용자상태 | varchar(2) |  |  |  | 01 재직, 02 휴직, 03 퇴직 기본값 '01' |
| `last_login_at` | 최종로그인일시 | timestamptz | Y |  |  |  |
| `created_at` | 생성일시 | timestamptz |  |  |  | 기본값 now() |

참조하는 테이블: `common.user_credential.user_id`, `customer.membership.host_user_id`, `customer.comp.issued_by`, `customer.comp.approved_by`, `customer.exclusion.registered_by`, `customer.exclusion.released_by`, `customer.service_note.handler_user_id`, `casino.admission.checked_by`(논리), `casino.chip_slip.supervisor_user_id`, `casino.chip_slip.cage_user_id`, `casino.chip_slip.voided_by`, `casino.table_day.closed_by`, `casino.count_session.counter_user_id`, `casino.count_session.recorder_user_id`, `casino.count_session.supervisor_user_id`, `casino.count_session.removal_key_user_id`, `casino.jackpot.paid_by`, `casino.jackpot.verified_by`, `casino.casino_day.confirmed_by`, `casino.variance.explained_by`, `cage.cage_transaction.cashier_user_id`(논리), `cage.credit_line.approved_by`, `cage.marker.issued_by`, `cage.marker.approved_by`, `cage.cage_day.counted_by`, `cage.cage_day.verified_by`, `tito.ticket_event.user_id`(논리), `hotel.stay.checked_in_by`, `hotel.stay.checked_out_by`, `hotel.night_audit.auditor_user_id`, `pricing.price_agreement.approved_by`, `pricing.price_change.requested_by`, `pricing.price_change.decided_by`, `hr.leave_request.decided_by`, `compliance.kyc_review.reviewed_by`, `compliance.aml_alert.decided_by`, `surveillance.camera_outage.handled_by`, `surveillance.watch_log.observer_user_id`, `surveillance.alert.handled_by`, `surveillance.incident.assigned_to`, `surveillance.incident_action.acted_by`, `surveillance.evidence.stored_by`, `surveillance.footage_request.decided_by`, `audit.audit_log.user_id`(논리), `audit.personal_data_access_log.user_id`(논리), `digital.web_session.user_id`, `digital.inquiry.answered_by`

### `common.user_credential` — 사용자인증정보

업무시스템 로그인용 비밀번호(Argon2id 해시)와 잠금 상태  
구분: master  
SF=1 예상 행수: 0

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `user_id` | 사용자ID | varchar(30) |  | PK,FK | `common.app_user.user_id` |  |
| `password_hash` | 비밀번호해시 | varchar(200) |  |  |  | Argon2id PHC 문자열 |
| `login_fail_count` | 연속로그인실패횟수 | smallint |  |  |  | 기본값 0 |
| `locked_until` | 잠금해제일시 | timestamptz | Y |  |  |  |
| `password_changed_at` | 비밀번호변경일시 | timestamptz |  |  |  | 기본값 now() |

### `common.business_day` — 영업일

업무 기준일과 마감 상태. 영업중인 날은 항상 하루뿐이다. 모든 사업장의 카지노 마감과 야간감사가 끝나야 닫힌다  
구분: transaction  
SF=1 예상 행수: 726

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `business_date` | 영업일자 | date |  | PK |  |  |
| `day_status` | 영업상태 | varchar(2) |  |  |  | 01 영업중, 02 마감 |
| `opened_at` | 개시일시 | timestamptz |  |  |  | 기본값 now() |
| `closed_at` | 마감일시 | timestamptz | Y |  |  |  |
| `closed_by` | 마감처리자 | varchar(30) | Y |  |  |  |

### `common.business_parameter` — 업무파라미터

고객확인 기준금액, 배당률 하한, 영상 보관일수처럼 법령이나 정책에 따라 바뀌는 기준값  
구분: reference  
SF=1 예상 행수: 41

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `param_code` | 파라미터코드 | varchar(40) |  | PK |  |  |
| `effective_from` | 적용시작일 | date |  | PK |  |  |
| `effective_to` | 적용종료일 | date | Y |  |  |  |
| `param_name` | 파라미터명 | varchar(100) |  |  |  |  |
| `param_value` | 값 | numeric(18,4) |  |  |  |  |
| `unit` | 단위 | varchar(10) | Y |  |  |  |
| `source_type` | 근거구분 | varchar(2) |  |  |  | 01 법령, 02 회사 정책 |
| `description` | 설명 | varchar(500) | Y |  |  |  |

### `common.batch_job_log` — 배치작업이력

영업일 마감 단계(카지노 마감, 야간감사, 기금 적립, DW 적재 등) 실행 이력  
구분: history  
SF=1 예상 행수: 6,520

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `job_log_id` | 배치이력ID | bigint |  | PK |  |  |
| `job_name` | 배치작업명 | varchar(100) |  |  |  |  |
| `business_date` | 기준일자 | date |  |  |  |  |
| `started_at` | 시작일시 | timestamptz |  |  |  |  |
| `ended_at` | 종료일시 | timestamptz | Y |  |  |  |
| `job_status` | 실행상태 | varchar(2) |  |  |  | 01 성공, 02 실패, 03 실행중 |
| `processed_count` | 처리건수 | bigint | Y |  |  |  |
| `error_message` | 오류메시지 | varchar(1000) | Y |  |  |  |

## resort (복합리조트)

### `resort.company` — 법인

지주회사와 운영 법인  
구분: master  
SF=1 예상 행수: 3

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `company_code` | 법인코드 | char(3) |  | PK |  |  |
| `company_name` | 법인명 | varchar(100) |  |  |  |  |
| `company_type` | 법인구분 | varchar(2) |  |  |  | 01 지주회사, 02 복합리조트, 03 카지노·호텔 |
| `parent_company_code` | 상위법인코드 | char(3) | Y | FK | `resort.company.company_code` |  |
| `established_date` | 설립일 | date |  |  |  |  |

참조하는 테이블: `resort.company.parent_company_code`, `resort.property.company_code`, `compliance.ctr_report.company_code`, `compliance.str_report.company_code`

### `resort.property` — 사업장

카지노와 호텔이 있는 영업장 단위. 기금과 허가는 이 단위로 정해진다  
구분: master  
SF=1 예상 행수: 4

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `property_code` | 사업장코드 | char(3) |  | PK |  |  |
| `company_code` | 법인코드 | char(3) |  | FK | `resort.company.company_code` |  |
| `property_name` | 사업장명 | varchar(100) |  |  |  |  |
| `short_name` | 약칭 | varchar(20) |  |  |  |  |
| `property_type` | 사업장구분 | varchar(2) |  |  |  | 01 복합리조트, 02 카지노, 03 호텔·카지노 |
| `region_name` | 소재지 | varchar(50) |  |  |  |  |
| `supervisor_code` | 감독기관 | varchar(2) |  |  |  | 01 문화체육관광부, 02 제주특별자치도 |
| `casino_area` | 전용영업장면적 | numeric(10,2) |  |  |  | ㎡. 관광진흥법 시행규칙 제29조 |
| `hotel_yn` | 호텔운영여부 | char(1) |  |  |  |  |
| `standard_cash` | 케이지기준시재 | numeric(15,0) |  |  |  | 영업을 시작할 때 케이지에 두는 원화 현금 |
| `chip_stock` | 칩스보유총액 | numeric(15,0) |  |  |  | 케이지·테이블·고객이 가진 칩스를 모두 더한 값과 같아야 한다 |
| `opened_date` | 개장일 | date |  |  |  |  |
| `sort_order` | 정렬순서 | smallint |  |  |  |  |

참조하는 테이블: `common.app_user.property_code`, `resort.facility.property_code`, `resort.license.property_code`, `resort.facility_sale.property_code`(논리), `resort.kpi_target.property_code`, `customer.point_ledger.property_code`(논리), `customer.comp.property_code`, `customer.exclusion.property_code`, `casino.gaming_table.property_code`, `casino.gaming_machine.property_code`, `casino.admission.property_code`(논리), `casino.play_session.property_code`(논리), `casino.chip_slip.property_code`, `casino.table_day.property_code`, `casino.count_session.property_code`, `casino.machine_day.property_code`, `casino.jackpot.property_code`, `casino.casino_day.property_code`, `casino.variance.property_code`, `cage.cage_transaction.property_code`(논리), `cage.marker.property_code`, `cage.cage_day.property_code`, `cage.cage_count.property_code`, `tito.kiosk.property_code`, `tito.ticket.property_code`, `hotel.room_type.property_code`, `hotel.room.property_code`, `hotel.reservation.property_code`, `hotel.stay.property_code`, `hotel.folio.property_code`, `hotel.folio_line.property_code`(논리), `hotel.night_audit.property_code`, `hotel.hotel_day.property_code`, `pricing.purchase_order.property_code`, `hr.department.property_code`, `hr.employee.property_code`, `hr.work_schedule.property_code`(논리), `compliance.aml_alert.property_code`, `compliance.inspection.property_code`, `compliance.levy.property_code`, `compliance.regulatory_report.property_code`, `surveillance.camera.property_code`, `surveillance.recording_disposal.property_code`, `surveillance.watch_log.property_code`, `surveillance.alert.property_code`, `surveillance.incident.property_code`, `surveillance.footage_request.property_code`, `integration.message.property_code`(논리), `integration.machine_event.property_code`(논리), `integration.card_settlement.property_code`, `accounting.journal_entry.property_code`(논리)

### `resort.facility` — 부대업장

식음, 스파, 클럽, 컨벤션, 리테일 등 카지노와 객실이 아닌 업장  
구분: master  
SF=1 예상 행수: 18

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `facility_id` | 업장ID | integer |  | PK |  |  |
| `property_code` | 사업장코드 | char(3) |  | FK | `resort.property.property_code` |  |
| `facility_name` | 업장명 | varchar(100) |  |  |  |  |
| `facility_type` | 업장구분 | varchar(2) |  |  |  | 01 식음, 02 스파, 03 클럽, 04 컨벤션, 05 리테일, 06 테마시설 |
| `capacity` | 수용인원 | integer | Y |  |  |  |
| `open_hours` | 운영시간 | varchar(50) | Y |  |  |  |
| `description` | 소개 | varchar(500) | Y |  |  |  |
| `facility_status` | 운영상태 | varchar(2) |  |  |  | 01 운영, 02 휴업 기본값 '01' |

참조하는 테이블: `resort.facility_sale.facility_id`(논리), `pricing.menu.facility_id`

### `resort.license` — 인허가

영업장별 허가·등록·검사와 만료일  
구분: master  
SF=1 예상 행수: 22

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `license_id` | 인허가ID | integer |  | PK |  |  |
| `property_code` | 사업장코드 | char(3) |  | FK | `resort.property.property_code` |  |
| `license_type` | 인허가구분 | varchar(2) |  |  |  | 01 카지노업 허가, 02 관광호텔업 등록, 03 환전영업 등록, 04 카지노 전산시설 검사, 05 식품접객업 신고, 06 소방안전점검 |
| `license_no` | 인허가번호 | varchar(40) |  |  |  |  |
| `authority_name` | 발급기관 | varchar(100) |  |  |  |  |
| `issued_date` | 발급일 | date |  |  |  |  |
| `valid_until` | 유효일 | date | Y |  |  | 비어 있으면 기한이 없다 |
| `remark` | 비고 | varchar(500) | Y |  |  |  |

### `resort.facility_sale` — 부대업장매출

부대업장 POS 전표. 객실후불은 고객계정(folio)으로 넘어간다  
구분: transaction  
SF=1 예상 행수: 1,530,000  
파티션: RANGE(business_date) 월별 2025-01-01 ~ 2027-04-01 + DEFAULT

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `sale_id` | 전표ID | bigint |  | PK |  |  |
| `business_date` | 영업일자 | date |  | PK |  |  |
| `property_code` | 사업장코드 | char(3) |  |  | `resort.property.property_code (논리)` |  |
| `facility_id` | 업장ID | integer |  |  | `resort.facility.facility_id (논리)` |  |
| `sold_at` | 판매일시 | timestamptz |  |  |  |  |
| `customer_id` | 고객ID | bigint | Y |  | `customer.customer.customer_id (논리)` |  |
| `guest_count` | 인원 | smallint |  |  |  | 기본값 1 |
| `payment_method` | 결제수단 | varchar(2) |  |  |  | 01 카드, 02 현금, 03 객실후불, 04 포인트, 05 콤프 |
| `net_amount` | 공급가액 | numeric(15,0) |  |  |  |  |
| `vat_amount` | 부가세 | numeric(15,0) |  |  |  |  |
| `folio_id` | 고객계정ID | bigint | Y |  | `hotel.folio.folio_id (논리)` |  |
| `sale_status` | 전표상태 | varchar(2) |  |  |  | 01 정상, 02 취소 기본값 '01' |

### `resort.kpi_target` — 경영목표

사업장·월별 목표값  
구분: reference  
SF=1 예상 행수: 420

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `property_code` | 사업장코드 | char(3) |  | PK,FK | `resort.property.property_code` |  |
| `target_month` | 목표월 | date |  | PK |  | 그 달의 1일 |
| `kpi_code` | 지표코드 | varchar(20) |  | PK |  | CASINO_WIN, ROOM_REVENUE, FACILITY_SALES, VISITS |
| `target_value` | 목표값 | numeric(18,0) |  |  |  |  |

## customer (고객)

### `customer.customer` — 고객

카지노와 호텔이 함께 쓰는 고객 원장  
구분: master  
SF=1 예상 행수: 500,000

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `customer_id` | 고객ID | bigint |  | PK |  |  |
| `customer_no` | 고객번호 | varchar(12) |  | UQ |  |  |
| `customer_name` | 성명 | varchar(100) |  |  |  | 외국인은 여권의 영문 성명 |
| `nationality_code` | 국적코드 | char(3) |  | FK | `common.country.country_code` |  |
| `resident_type` | 거주구분 | varchar(2) |  |  |  | 01 외국인, 02 해외이주자, 03 내국인. 내국인은 카지노에 들어갈 수 없다 |
| `birth_date` | 생년월일 | date |  |  |  |  |
| `gender` | 성별 | char(1) |  |  |  |  |
| `mobile_no` | 휴대폰번호 | varchar(30) | Y |  |  |  |
| `email` | 이메일 | varchar(100) | Y |  |  |  |
| `casino_yn` | 카지노이용여부 | char(1) |  |  |  | 기본값 'N' |
| `channel_code` | 유입채널 | varchar(2) |  |  |  | 01 개별 방문, 02 여행사·에이전트, 03 온라인, 04 호텔 투숙 |
| `registered_date` | 등록일 | date |  |  |  |  |
| `occupation` | 직업 | varchar(50) | Y |  |  | 고객확인에서 묻는다. 비어 있으면 고액현금거래보고가 반려된다 |
| `risk_grade` | 자금세탁위험등급 | varchar(2) |  |  |  | 01 낮음, 02 보통, 03 높음 기본값 '01' |
| `next_kyc_date` | 다음고객확인일 | date | Y |  |  | 이 날이 지나면 고객확인을 다시 해야 거래할 수 있다 |
| `marketing_yn` | 마케팅동의여부 | char(1) |  |  |  | 기본값 'N' |
| `customer_status` | 고객상태 | varchar(2) |  |  |  | 01 정상, 02 휴면, 03 탈퇴 기본값 '01' |
| `created_at` | 생성일시 | timestamptz |  |  |  | 기본값 now() |
| `updated_at` | 수정일시 | timestamptz |  |  |  | 기본값 now() |

참조하는 테이블: `resort.facility_sale.customer_id`(논리), `customer.identity_document.customer_id`, `customer.consent.customer_id`, `customer.membership.customer_id`, `customer.point_ledger.customer_id`(논리), `customer.comp.customer_id`, `customer.exclusion.customer_id`, `customer.service_note.customer_id`, `casino.admission.customer_id`(논리), `casino.play_session.customer_id`(논리), `casino.jackpot.customer_id`, `cage.cage_transaction.customer_id`(논리), `cage.credit_line.customer_id`, `cage.marker.customer_id`, `tito.ticket.customer_id`(논리), `hotel.reservation.customer_id`, `hotel.stay.customer_id`, `hotel.folio.customer_id`, `compliance.kyc_review.customer_id`, `compliance.aml_alert.customer_id`, `compliance.ctr_report.customer_id`, `compliance.str_report.customer_id`, `surveillance.alert.customer_id`, `surveillance.incident.customer_id`, `audit.audit_log.customer_id`(논리), `audit.personal_data_access_log.customer_id`(논리), `digital.online_account.customer_id`, `digital.inquiry.customer_id`

### `customer.identity_document` — 신분증

입장과 고객확인에 쓰는 신분증. 번호는 AES-256-GCM 으로 암호화하고 찾을 때는 HMAC 값으로 비교한다  
구분: master  
SF=1 예상 행수: 314,000

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `document_id` | 신분증ID | bigint |  | PK |  |  |
| `customer_id` | 고객ID | bigint |  | FK | `customer.customer.customer_id` |  |
| `document_type` | 신분증구분 | varchar(2) |  |  |  | 01 여권, 02 외국인등록증, 03 영주권 증명 |
| `issuing_country_code` | 발급국가코드 | char(3) |  | FK | `common.country.country_code` |  |
| `document_no_enc` | 신분증번호암호문 | bytea |  |  |  |  |
| `document_no_hash` | 신분증번호검색값 | char(64) |  | UQ |  |  |
| `document_no_masked` | 신분증번호표시 | varchar(20) |  |  |  |  |
| `expiry_date` | 만료일 | date |  |  |  |  |
| `verified_at` | 확인일시 | timestamptz |  |  |  |  |
| `verified_by` | 확인자 | varchar(30) |  |  |  |  |

### `customer.consent` — 고객동의

개인정보 처리와 마케팅 동의 이력  
구분: history  
SF=1 예상 행수: 1,150,000

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `consent_id` | 동의ID | bigint |  | PK |  |  |
| `customer_id` | 고객ID | bigint |  | FK | `customer.customer.customer_id` |  |
| `consent_type` | 동의구분 | varchar(2) |  |  |  | 01 개인정보 수집·이용, 02 마케팅, 03 계열사 제공 |
| `consent_yn` | 동의여부 | char(1) |  |  |  |  |
| `consent_at` | 동의일시 | timestamptz |  |  |  |  |
| `channel_code` | 동의채널 | varchar(2) |  |  |  | 01 데스크, 02 홈페이지, 03 전화 |

### `customer.tier` — 멤버십등급

등급별 적립률과 객실 할인율  
구분: reference  
SF=1 예상 행수: 5

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `tier_code` | 등급코드 | varchar(2) |  | PK |  |  |
| `tier_name` | 등급명 | varchar(30) |  |  |  |  |
| `min_point` | 승급기준포인트 | integer |  |  |  | 지난 12개월 적립 |
| `comp_rate` | 콤프율 | numeric(5,3) |  |  |  | 이론매출 가운데 콤프로 돌려줄 수 있는 비율 |
| `room_discount_rate` | 객실할인율 | numeric(5,3) |  |  |  |  |

참조하는 테이블: `customer.membership.tier_code`

### `customer.membership` — 멤버십

고객별 등급과 포인트 잔액  
구분: master  
SF=1 예상 행수: 391,000

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `customer_id` | 고객ID | bigint |  | PK,FK | `customer.customer.customer_id` |  |
| `tier_code` | 등급코드 | varchar(2) |  | FK | `customer.tier.tier_code` |  |
| `joined_date` | 가입일 | date |  |  |  |  |
| `tier_valid_until` | 등급유효일 | date |  |  |  |  |
| `point_balance` | 포인트잔액 | numeric(12,0) |  |  |  | 포인트원장의 합계와 같다 기본값 0 |
| `host_user_id` | 담당호스트 | varchar(30) | Y | FK | `common.app_user.user_id` | 플래티넘 이상에게 배정한다 |

### `customer.point_ledger` — 포인트원장

포인트 적립·사용·소멸 내역  
구분: transaction  
SF=1 예상 행수: 2,740,000  
파티션: RANGE(business_date) 월별 2025-01-01 ~ 2027-04-01 + DEFAULT

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `ledger_id` | 원장ID | bigint |  | PK |  |  |
| `business_date` | 영업일자 | date |  | PK |  |  |
| `customer_id` | 고객ID | bigint |  |  | `customer.customer.customer_id (논리)` |  |
| `property_code` | 사업장코드 | char(3) |  |  | `resort.property.property_code (논리)` |  |
| `entry_type` | 거래구분 | varchar(2) |  |  |  | 01 카지노 적립, 02 부대시설 적립, 03 사용, 04 소멸, 05 조정 |
| `point_amount` | 포인트 | integer |  |  |  | 사용과 소멸은 음수 |
| `source_type` | 발생원천 | varchar(20) | Y |  |  |  |
| `source_id` | 발생원천ID | bigint | Y |  |  |  |
| `created_at` | 생성일시 | timestamptz |  |  |  | 기본값 now() |

### `customer.comp` — 콤프

고객에게 무상으로 제공한 객실·식음·교통·물품  
구분: transaction  
SF=1 예상 행수: 127,000

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `comp_id` | 콤프ID | bigint |  | PK |  |  |
| `comp_no` | 콤프번호 | varchar(20) |  | UQ |  |  |
| `customer_id` | 고객ID | bigint |  | FK | `customer.customer.customer_id` |  |
| `property_code` | 사업장코드 | char(3) |  | FK | `resort.property.property_code` |  |
| `comp_type` | 콤프구분 | varchar(2) |  |  |  | 01 객실, 02 식음, 03 교통, 04 물품 |
| `issued_date` | 발급일 | date |  |  |  |  |
| `amount` | 금액 | numeric(15,0) |  |  |  |  |
| `theo_basis` | 산정기준이론매출 | numeric(15,0) |  |  |  | 지난 90일 이론매출 |
| `issued_by` | 발급자 | varchar(30) |  | FK | `common.app_user.user_id` |  |
| `approved_by` | 승인자 | varchar(30) | Y | FK | `common.app_user.user_id` | 한도를 넘으면 승인이 필요하다 |
| `comp_status` | 콤프상태 | varchar(2) |  |  |  | 01 발급, 02 사용, 03 취소 기본값 '01' |
| `used_date` | 사용일 | date | Y |  |  |  |

참조하는 테이블: `hotel.reservation.comp_id`

### `customer.exclusion` — 출입제한

본인·가족 신청, 영업방해, 자금세탁 고위험으로 카지노에 들어올 수 없는 고객  
구분: master  
SF=1 예상 행수: 457

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `exclusion_id` | 출입제한ID | bigint |  | PK |  |  |
| `customer_id` | 고객ID | bigint |  | FK | `customer.customer.customer_id` |  |
| `exclusion_type` | 제한사유 | varchar(2) |  |  |  | 01 본인 신청, 02 가족 신청, 03 영업방해, 04 자금세탁 고위험 |
| `property_code` | 제한사업장 | char(3) | Y | FK | `resort.property.property_code` | 비어 있으면 모든 사업장 |
| `start_date` | 시작일 | date |  |  |  |  |
| `end_date` | 종료일 | date | Y |  |  | 비어 있으면 해제할 때까지 |
| `reason` | 사유 | varchar(500) |  |  |  |  |
| `exclusion_status` | 제한상태 | varchar(2) |  |  |  | 01 적용중, 02 해제 기본값 '01' |
| `registered_by` | 등록자 | varchar(30) |  | FK | `common.app_user.user_id` |  |
| `released_by` | 해제자 | varchar(30) | Y | FK | `common.app_user.user_id` |  |
| `released_at` | 해제일시 | timestamptz | Y |  |  |  |

### `customer.service_note` — 고객응대이력

컨시어지·호스트·프런트의 고객 응대 기록  
구분: history  
SF=1 예상 행수: 116,000

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `note_id` | 응대ID | bigint |  | PK |  |  |
| `customer_id` | 고객ID | bigint |  | FK | `customer.customer.customer_id` |  |
| `contact_at` | 응대일시 | timestamptz |  |  |  |  |
| `channel_code` | 응대채널 | varchar(2) |  |  |  | 01 방문, 02 전화, 03 이메일, 04 홈페이지 |
| `category_code` | 응대분류 | varchar(2) |  |  |  | 01 문의, 02 불만, 03 요청, 04 분실물, 05 VIP 관리 |
| `summary` | 내용 | varchar(500) |  |  |  |  |
| `handler_user_id` | 담당자 | varchar(30) | Y | FK | `common.app_user.user_id` |  |

## casino (카지노운영)

### `casino.game` — 게임종류

허가받아 운영하는 카지노 영업 종류와 이론 수치  
구분: reference  
SF=1 예상 행수: 8

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `game_code` | 게임코드 | varchar(4) |  | PK |  |  |
| `game_name` | 게임명 | varchar(30) |  |  |  |  |
| `game_class` | 게임구분 | varchar(2) |  |  |  | 01 테이블, 02 머신, 03 전자테이블 |
| `house_edge` | 하우스에지 | numeric(6,4) |  |  |  | 베팅액 대비 카지노의 이론 승률 |
| `expected_hold` | 기준홀드율 | numeric(5,3) |  |  |  | 드롭 대비 매출. 머신은 투입액 대비 |
| `decisions_per_hour` | 시간당게임수 | integer |  |  |  |  |
| `sort_order` | 정렬순서 | smallint |  |  |  |  |

참조하는 테이블: `casino.gaming_table.game_code`, `casino.gaming_machine.game_code`, `casino.play_session.game_code`(논리)

### `casino.chip_denomination` — 칩스액면

칩스 액면과 색  
구분: reference  
SF=1 예상 행수: 6

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `chip_code` | 칩스코드 | varchar(4) |  | PK |  |  |
| `face_value` | 액면가 | numeric(15,0) |  | UQ |  |  |
| `color_name` | 색 | varchar(20) |  |  |  |  |
| `vip_yn` | VIP전용여부 | char(1) |  |  |  | 기본값 'N' |

참조하는 테이블: `casino.table_day_chip.chip_code`

### `casino.gaming_table` — 게임테이블

테이블 게임 기구와 배치  
구분: master  
SF=1 예상 행수: 276

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `table_id` | 테이블ID | integer |  | PK |  |  |
| `property_code` | 사업장코드 | char(3) |  | FK | `resort.property.property_code` |  |
| `table_no` | 테이블번호 | varchar(10) |  |  |  |  |
| `game_code` | 게임코드 | varchar(4) |  | FK | `casino.game.game_code` |  |
| `zone_code` | 구역 | varchar(2) |  |  |  | 01 일반 플로어, 02 VIP 룸 |
| `min_bet` | 최소베팅액 | numeric(15,0) |  |  |  |  |
| `max_bet` | 최대베팅액 | numeric(15,0) |  |  |  |  |
| `standard_float` | 기준칩스보유액 | numeric(15,0) |  |  |  | 이보다 줄면 케이지에서 칩스를 채운다 |
| `floor_x` | 배치X | smallint |  |  |  |  |
| `floor_y` | 배치Y | smallint |  |  |  |  |
| `installed_date` | 설치일 | date |  |  |  |  |
| `table_status` | 기구상태 | varchar(2) |  |  |  | 01 운영, 02 휴장, 03 폐기 기본값 '01' |

참조하는 테이블: `casino.play_session.table_id`(논리), `casino.chip_slip.table_id`, `casino.table_day.table_id`, `casino.table_day_chip.table_id`, `casino.count_line.table_id`, `casino.variance.table_id`, `surveillance.camera_target.table_id`, `surveillance.alert.table_id`, `surveillance.incident.table_id`

### `casino.gaming_machine` — 게임머신

슬롯머신, 비디오게임, 전자테이블  
구분: master  
SF=1 예상 행수: 340

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `machine_id` | 머신ID | integer |  | PK |  |  |
| `property_code` | 사업장코드 | char(3) |  | FK | `resort.property.property_code` |  |
| `machine_no` | 머신번호 | varchar(10) |  |  |  |  |
| `game_code` | 게임코드 | varchar(4) |  | FK | `casino.game.game_code` |  |
| `manufacturer` | 제조사 | varchar(50) |  |  |  |  |
| `model_name` | 모델명 | varchar(50) |  |  |  |  |
| `serial_no` | 제조번호 | varchar(30) |  | UQ |  |  |
| `denomination` | 1크레딧금액 | numeric(9,0) |  |  |  |  |
| `theo_payout_rate` | 이론배당률 | numeric(5,2) |  |  |  | %. 영업준칙(시행규칙 별표 9)의 하한은 75 |
| `sas_address` | 통신주소 | smallint |  |  |  | 머신 관제 게이트웨이의 폴링 주소 |
| `floor_x` | 배치X | smallint |  |  |  |  |
| `floor_y` | 배치Y | smallint |  |  |  |  |
| `installed_date` | 설치일 | date |  |  |  |  |
| `inspection_valid_until` | 검사유효일 | date |  |  |  | 카지노기구 검사 유효기간은 3년 |
| `machine_status` | 기구상태 | varchar(2) |  |  |  | 01 운영, 02 점검중, 03 폐기 기본값 '01' |

참조하는 테이블: `casino.play_session.machine_id`(논리), `casino.count_line.machine_id`, `casino.machine_day.machine_id`, `casino.jackpot.machine_id`, `casino.variance.machine_id`, `tito.ticket.machine_id`, `compliance.inspection.machine_id`, `surveillance.camera_target.machine_id`, `surveillance.alert.machine_id`, `surveillance.incident.machine_id`, `integration.machine_event.machine_id`(논리)

### `casino.admission` — 카지노입장

출입구에서 신분을 확인하고 내린 판정. 거절도 모두 남긴다(관광진흥법 제28·29조)  
구분: transaction  
SF=1 예상 행수: 2,340,000  
파티션: RANGE(business_date) 월별 2025-01-01 ~ 2027-04-01 + DEFAULT

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `admission_id` | 입장ID | bigint |  | PK |  |  |
| `business_date` | 영업일자 | date |  | PK |  |  |
| `property_code` | 사업장코드 | char(3) |  |  | `resort.property.property_code (논리)` |  |
| `admitted_at` | 확인일시 | timestamptz |  |  |  |  |
| `customer_id` | 고객ID | bigint | Y |  | `customer.customer.customer_id (논리)` | 등록하지 못한 거절자는 비어 있다 |
| `nationality_code` | 국적코드 | char(3) | Y |  | `common.country.country_code (논리)` |  |
| `document_type` | 제시신분증 | varchar(2) | Y |  |  | 01 여권, 02 외국인등록증, 03 영주권 증명 |
| `decision` | 판정 | varchar(2) |  |  |  | 01 입장, 02 거절 |
| `deny_reason` | 거절사유 | varchar(2) | Y |  |  | 01 신분 확인 불가, 02 내국인, 03 19세 미만, 04 출입제한자, 05 카지노종사원 |
| `left_at` | 퇴장일시 | timestamptz | Y |  |  |  |
| `checked_by` | 확인자 | varchar(30) |  |  | `common.app_user.user_id (논리)` |  |

참조하는 테이블: `casino.play_session.admission_id`(논리), `cage.cage_transaction.admission_id`(논리)

### `casino.play_session` — 게임기록

고객이 한 테이블이나 머신에서 한 게임의 요약(레이팅). 테이블 일마감과 머신 미터의 근거다  
구분: transaction  
SF=1 예상 행수: 3,650,000  
파티션: RANGE(business_date) 월별 2025-01-01 ~ 2027-04-01 + DEFAULT

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `session_id` | 게임기록ID | bigint |  | PK |  |  |
| `business_date` | 영업일자 | date |  | PK |  |  |
| `property_code` | 사업장코드 | char(3) |  |  | `resort.property.property_code (논리)` |  |
| `admission_id` | 입장ID | bigint |  |  | `casino.admission.admission_id (논리)` |  |
| `customer_id` | 고객ID | bigint |  |  | `customer.customer.customer_id (논리)` |  |
| `game_code` | 게임코드 | varchar(4) |  |  | `casino.game.game_code (논리)` |  |
| `table_id` | 테이블ID | integer | Y |  | `casino.gaming_table.table_id (논리)` |  |
| `machine_id` | 머신ID | integer | Y |  | `casino.gaming_machine.machine_id (논리)` |  |
| `started_at` | 시작일시 | timestamptz |  |  |  |  |
| `ended_at` | 종료일시 | timestamptz |  |  |  |  |
| `avg_bet` | 평균베팅액 | numeric(15,0) |  |  |  |  |
| `turnover` | 총베팅액 | numeric(15,0) |  |  |  | 머신은 미터의 코인인 |
| `cash_in` | 현금투입액 | numeric(15,0) |  |  |  | 테이블은 드롭박스에 넣은 현금, 머신은 지폐 |
| `chips_in` | 지참액 | numeric(15,0) |  |  |  | 테이블은 들고 온 칩스, 머신은 넣은 티켓 |
| `chips_out` | 회수액 | numeric(15,0) |  |  |  | 테이블은 들고 나간 칩스, 머신은 발권한 티켓 |
| `jackpot_amount` | 잭팟지급액 | numeric(15,0) |  |  |  | 머신에서 직원이 직접 지급한 금액 기본값 0 |
| `casino_win` | 카지노승금 | numeric(15,0) | Y |  |  | 생성 컬럼 |
| `theo_win` | 이론매출 | numeric(15,0) |  |  |  | 총베팅액 × 하우스에지 |
| `point_earned` | 적립포인트 | integer |  |  |  | 기본값 0 |

참조하는 테이블: `casino.jackpot.session_id`(논리), `tito.ticket.session_id`(논리)

### `casino.chip_slip` — 칩스전표

케이지와 테이블 사이의 칩스 이동(필·회수). 딜러, 감독자, 칩스관리직원이 서명한다(영업준칙 제19조)  
구분: transaction  
SF=1 예상 행수: 170,000

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `slip_id` | 전표ID | bigint |  | PK |  |  |
| `slip_no` | 전표번호 | varchar(20) |  | UQ |  |  |
| `business_date` | 영업일자 | date |  |  |  |  |
| `property_code` | 사업장코드 | char(3) |  | FK | `resort.property.property_code` |  |
| `table_id` | 테이블ID | integer |  | FK | `casino.gaming_table.table_id` |  |
| `slip_type` | 전표구분 | varchar(2) |  |  |  | 01 필(케이지→테이블), 02 회수(테이블→케이지) |
| `amount` | 금액 | numeric(15,0) |  |  |  |  |
| `issued_at` | 발행일시 | timestamptz |  |  |  |  |
| `dealer_name` | 딜러서명 | varchar(50) |  |  |  |  |
| `supervisor_user_id` | 감독자서명 | varchar(30) |  | FK | `common.app_user.user_id` |  |
| `cage_user_id` | 칩스관리자서명 | varchar(30) |  | FK | `common.app_user.user_id` |  |
| `slip_status` | 전표상태 | varchar(2) |  |  |  | 01 유효, 02 무효(VOID) 기본값 '01' |
| `void_reason` | 무효사유 | varchar(200) | Y |  |  |  |
| `voided_by` | 무효처리책임자 | varchar(30) | Y | FK | `common.app_user.user_id` |  |

### `casino.table_day` — 테이블일마감

테이블별 하루 영업의 개시·마감 칩스와 드롭. 매출은 DB 가 계산하고 사람이 고칠 수 없다  
구분: transaction  
SF=1 예상 행수: 200,000

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `table_id` | 테이블ID | integer |  | PK,FK | `casino.gaming_table.table_id` |  |
| `business_date` | 영업일자 | date |  | PK |  |  |
| `property_code` | 사업장코드 | char(3) |  | FK | `resort.property.property_code` |  |
| `opening_amount` | 개시칩스 | numeric(15,0) |  |  |  | 전날 마감칩스와 같아야 한다 |
| `fill_amount` | 필합계 | numeric(15,0) |  |  |  | 기본값 0 |
| `credit_amount` | 회수합계 | numeric(15,0) |  |  |  | 기본값 0 |
| `closing_amount` | 마감칩스 | numeric(15,0) | Y |  |  |  |
| `drop_amount` | 드롭액 | numeric(15,0) | Y |  |  | 계수실에서 센 드롭박스 현금 |
| `win_amount` | 테이블매출 | numeric(15,0) | Y |  |  | 드롭 + 마감칩스 + 회수 - 개시칩스 - 필 생성 컬럼 |
| `rated_drop` | 기록드롭 | numeric(15,0) | Y |  |  | 게임기록에 적힌 현금 합계 |
| `day_status` | 마감상태 | varchar(2) |  |  |  | 01 영업중, 02 칩스 마감, 03 계수 완료, 04 확정 기본값 '01' |
| `closed_at` | 마감일시 | timestamptz | Y |  |  |  |
| `closed_by` | 마감입력자 | varchar(30) | Y | FK | `common.app_user.user_id` |  |
| `remark` | 비고 | varchar(500) | Y |  |  |  |

### `casino.table_day_chip` — 마감칩스내역

테이블 마감 때 액면별로 센 칩스  
구분: transaction  
SF=1 예상 행수: 1,200,000

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `table_id` | 테이블ID | integer |  | PK,FK | `casino.gaming_table.table_id` |  |
| `business_date` | 영업일자 | date |  | PK |  |  |
| `chip_code` | 칩스코드 | varchar(4) |  | PK,FK | `casino.chip_denomination.chip_code` |  |
| `quantity` | 수량 | integer |  |  |  |  |
| `amount` | 금액 | numeric(15,0) |  |  |  |  |

### `casino.count_session` — 계수

드롭박스와 머신 현금함 계수. 계산·기록·감독을 서로 다른 세 사람이 맡고, 분리 열쇠와 개봉 열쇠를 나눠 갖는다(영업준칙 제21·22조)  
구분: transaction  
SF=1 예상 행수: 5,800

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `count_id` | 계수ID | bigint |  | PK |  |  |
| `property_code` | 사업장코드 | char(3) |  | FK | `resort.property.property_code` |  |
| `business_date` | 영업일자 | date |  |  |  |  |
| `count_type` | 계수구분 | varchar(2) |  |  |  | 01 테이블 드롭박스, 02 머신 현금함 |
| `started_at` | 시작일시 | timestamptz |  |  |  |  |
| `ended_at` | 종료일시 | timestamptz | Y |  |  |  |
| `counter_user_id` | 계산담당 | varchar(30) |  | FK | `common.app_user.user_id` |  |
| `recorder_user_id` | 집계표작성담당 | varchar(30) |  | FK | `common.app_user.user_id` |  |
| `supervisor_user_id` | 감독담당 | varchar(30) |  | FK | `common.app_user.user_id` |  |
| `removal_key_user_id` | 분리열쇠담당 | varchar(30) |  | FK | `common.app_user.user_id` |  |
| `expected_amount` | 예상금액 | numeric(15,0) |  |  |  |  |
| `counted_amount` | 계수금액 | numeric(15,0) |  |  |  |  |
| `count_status` | 계수상태 | varchar(2) |  |  |  | 01 진행중, 02 완료 |

참조하는 테이블: `casino.count_line.count_id`

### `casino.count_line` — 계수내역

드롭박스·현금함별 계수 결과(영업준칙 별지 제7호 집계표에 해당)  
구분: transaction  
SF=1 예상 행수: 436,000

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `count_id` | 계수ID | bigint |  | PK,FK | `casino.count_session.count_id` |  |
| `line_no` | 줄번호 | integer |  | PK |  |  |
| `table_id` | 테이블ID | integer | Y | FK | `casino.gaming_table.table_id` |  |
| `machine_id` | 머신ID | integer | Y | FK | `casino.gaming_machine.machine_id` |  |
| `expected_amount` | 예상금액 | numeric(15,0) |  |  |  |  |
| `counted_amount` | 계수금액 | numeric(15,0) |  |  |  |  |
| `diff_amount` | 차이 | numeric(15,0) | Y |  |  | 생성 컬럼 |

### `casino.machine_day` — 머신일마감

머신 관제에서 받은 하루 미터와 현금함 계수액  
구분: transaction  
SF=1 예상 행수: 246,000

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `machine_id` | 머신ID | integer |  | PK,FK | `casino.gaming_machine.machine_id` |  |
| `business_date` | 영업일자 | date |  | PK |  |  |
| `property_code` | 사업장코드 | char(3) |  | FK | `resort.property.property_code` |  |
| `coin_in` | 총베팅액 | numeric(15,0) |  |  |  |  |
| `coin_out` | 총당첨액 | numeric(15,0) |  |  |  | 직원 지급 잭팟 포함 |
| `bill_in` | 지폐투입액 | numeric(15,0) |  |  |  |  |
| `ticket_in` | 티켓투입액 | numeric(15,0) |  |  |  |  |
| `ticket_out` | 티켓발권액 | numeric(15,0) |  |  |  |  |
| `handpay` | 직원지급액 | numeric(15,0) |  |  |  |  |
| `win_amount` | 머신매출 | numeric(15,0) | Y |  |  | 지폐 + 투입티켓 - 발권티켓 - 직원지급. 총베팅액 - 총당첨액과 같아야 한다 생성 컬럼 |
| `counted_cash` | 현금함계수액 | numeric(15,0) | Y |  |  |  |
| `coin_in_meter` | 누적코인인 | numeric(18,0) |  |  |  | 머신에 기록된 누적 미터 |
| `coin_out_meter` | 누적코인아웃 | numeric(18,0) |  |  |  |  |
| `day_status` | 마감상태 | varchar(2) |  |  |  | 01 미터 수신, 03 계수 완료, 04 확정 기본값 '01' |

### `casino.jackpot` — 잭팟지급

머신에서 바로 지급하지 못해 직원이 확인하고 지급한 당첨금  
구분: transaction  
SF=1 예상 행수: 3,710

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `jackpot_id` | 잭팟ID | bigint |  | PK |  |  |
| `property_code` | 사업장코드 | char(3) |  | FK | `resort.property.property_code` |  |
| `machine_id` | 머신ID | integer |  | FK | `casino.gaming_machine.machine_id` |  |
| `business_date` | 영업일자 | date |  |  |  |  |
| `occurred_at` | 발생일시 | timestamptz |  |  |  |  |
| `session_id` | 게임기록ID | bigint | Y |  | `casino.play_session.session_id (논리)` |  |
| `customer_id` | 고객ID | bigint |  | FK | `customer.customer.customer_id` |  |
| `amount` | 금액 | numeric(15,0) |  |  |  |  |
| `paid_at` | 지급일시 | timestamptz | Y |  |  |  |
| `paid_by` | 지급자 | varchar(30) | Y | FK | `common.app_user.user_id` |  |
| `verified_by` | 확인자 | varchar(30) | Y | FK | `common.app_user.user_id` |  |
| `jackpot_status` | 지급상태 | varchar(2) |  |  |  | 01 지급 대기, 02 지급 완료 |

### `casino.casino_day` — 카지노일마감

사업장별 하루 카지노 매출. 확정하면 기금·세금·전표의 기준이 된다  
구분: transaction  
SF=1 예상 행수: 2,900

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `property_code` | 사업장코드 | char(3) |  | PK,FK | `resort.property.property_code` |  |
| `business_date` | 영업일자 | date |  | PK |  |  |
| `close_status` | 마감상태 | varchar(2) |  |  |  | 01 영업중, 02 마감 입력중, 03 확정 기본값 '01' |
| `table_count` | 가동테이블수 | integer |  |  |  | 기본값 0 |
| `machine_count` | 가동머신수 | integer |  |  |  | 기본값 0 |
| `visitor_count` | 입장객수 | integer |  |  |  | 기본값 0 |
| `denied_count` | 입장거절수 | integer |  |  |  | 기본값 0 |
| `table_drop` | 테이블드롭 | numeric(15,0) |  |  |  | 기본값 0 |
| `booth_drop` | 칩스교환대드롭 | numeric(15,0) |  |  |  | 기본값 0 |
| `table_win` | 테이블매출 | numeric(15,0) |  |  |  | 기본값 0 |
| `machine_drop` | 머신투입현금 | numeric(15,0) |  |  |  | 기본값 0 |
| `machine_win` | 머신매출 | numeric(15,0) |  |  |  | 기본값 0 |
| `total_win` | 총매출액 | numeric(15,0) | Y |  |  | 고객에게 받은 총금액 - 고객에게 준 총금액 생성 컬럼 |
| `confirmed_at` | 확정일시 | timestamptz | Y |  |  |  |
| `confirmed_by` | 확정자 | varchar(30) | Y | FK | `common.app_user.user_id` |  |

### `casino.variance` — 마감차이

마감에서 예상과 실제가 다른 건. 사유를 적어야 마감을 확정할 수 있다  
구분: transaction  
SF=1 예상 행수: 430

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `variance_id` | 차이ID | bigint |  | PK |  |  |
| `property_code` | 사업장코드 | char(3) |  | FK | `resort.property.property_code` |  |
| `business_date` | 영업일자 | date |  |  |  |  |
| `variance_type` | 차이구분 | varchar(2) |  |  |  | 01 드롭 계수, 02 머신 현금함, 03 케이지 현금, 04 케이지 칩스, 05 개시·마감 칩스 |
| `table_id` | 테이블ID | integer | Y | FK | `casino.gaming_table.table_id` |  |
| `machine_id` | 머신ID | integer | Y | FK | `casino.gaming_machine.machine_id` |  |
| `expected_amount` | 예상금액 | numeric(15,0) |  |  |  |  |
| `actual_amount` | 실제금액 | numeric(15,0) |  |  |  |  |
| `diff_amount` | 차이 | numeric(15,0) | Y |  |  | 생성 컬럼 |
| `reason_code` | 사유 | varchar(2) | Y |  |  | 01 권종 분류 착오, 02 전표 누락, 03 계수 착오, 04 장비 오류, 05 고객 분쟁 지급, 09 원인 조사중 |
| `explanation` | 설명 | varchar(500) | Y |  |  |  |
| `variance_status` | 처리상태 | varchar(2) |  |  |  | 01 사유 미입력, 02 소명, 03 서베일런스 확인중, 04 종결 기본값 '01' |
| `explained_by` | 소명자 | varchar(30) | Y | FK | `common.app_user.user_id` |  |
| `explained_at` | 소명일시 | timestamptz | Y |  |  |  |

## cage (케이지)

### `cage.fx_rate` — 환율

날마다 받는 고시환율과 카지노 적용환율  
구분: reference  
SF=1 예상 행수: 4,360

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `rate_date` | 기준일 | date |  | PK |  |  |
| `currency_code` | 통화코드 | char(3) |  | PK |  |  |
| `base_rate` | 매매기준율 | numeric(12,4) |  |  |  | 외화 1단위의 원화 금액 |
| `buy_rate` | 매입율 | numeric(12,4) |  |  |  | 고객에게서 외화를 살 때 |
| `sell_rate` | 매도율 | numeric(12,4) |  |  |  | 고객에게 외화를 팔 때 |

### `cage.cage_transaction` — 케이지거래

환전, 칩스 교환, 티켓 지급, 크레딧. 현금과 칩스의 증감을 함께 적어 시재와 맞춘다  
구분: transaction  
SF=1 예상 행수: 4,400,000  
파티션: RANGE(business_date) 월별 2025-01-01 ~ 2027-04-01 + DEFAULT

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `txn_id` | 거래ID | bigint |  | PK |  |  |
| `business_date` | 영업일자 | date |  | PK |  |  |
| `property_code` | 사업장코드 | char(3) |  |  | `resort.property.property_code (논리)` |  |
| `txn_at` | 거래일시 | timestamptz |  |  |  |  |
| `txn_type` | 거래구분 | varchar(2) |  |  |  | 01 외화 매입, 02 외화 매도, 03 칩스 교환, 04 티켓 지급, 05 크레딧 발행, 06 크레딧 상환, 07 칩스 판매, 08 잭팟 지급 |
| `customer_id` | 고객ID | bigint |  |  | `customer.customer.customer_id (논리)` |  |
| `admission_id` | 입장ID | bigint | Y |  | `casino.admission.admission_id (논리)` |  |
| `currency_code` | 통화코드 | char(3) |  |  |  | 기본값 'KRW' |
| `foreign_amount` | 외화금액 | numeric(15,2) | Y |  |  |  |
| `fx_rate` | 적용환율 | numeric(12,4) | Y |  |  |  |
| `usd_amount` | 미화환산액 | numeric(15,2) | Y |  |  | 1만달러 고객확인 판단에 쓴다 |
| `cash_in` | 받은현금 | numeric(15,0) |  |  |  | 기본값 0 |
| `cash_out` | 준현금 | numeric(15,0) |  |  |  | 기본값 0 |
| `chip_in` | 받은칩스 | numeric(15,0) |  |  |  | 기본값 0 |
| `chip_out` | 준칩스 | numeric(15,0) |  |  |  | 기본값 0 |
| `reference_id` | 관련번호 | bigint | Y |  |  | 티켓, 크레딧, 잭팟의 ID |
| `kyc_checked_yn` | 고객확인여부 | char(1) |  |  |  |  |
| `cashier_user_id` | 출납원 | varchar(30) |  |  | `common.app_user.user_id (논리)` |  |
| `txn_status` | 거래상태 | varchar(2) |  |  |  | 01 정상, 02 취소 기본값 '01' |

### `cage.credit_line` — 크레딧한도

고객별 크레딧(신용 칩스) 한도  
구분: master  
SF=1 예상 행수: 2,220

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `customer_id` | 고객ID | bigint |  | PK,FK | `customer.customer.customer_id` |  |
| `limit_amount` | 한도 | numeric(15,0) |  |  |  |  |
| `approved_by` | 승인자 | varchar(30) |  | FK | `common.app_user.user_id` |  |
| `approved_date` | 승인일 | date |  |  |  |  |
| `review_date` | 재심사일 | date |  |  |  |  |
| `line_status` | 한도상태 | varchar(2) |  |  |  | 01 유효, 02 정지 기본값 '01' |

### `cage.marker` — 크레딧전표

크레딧으로 내준 칩스와 상환  
구분: transaction  
SF=1 예상 행수: 17,700

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `marker_id` | 크레딧ID | bigint |  | PK |  |  |
| `marker_no` | 크레딧번호 | varchar(20) |  | UQ |  |  |
| `customer_id` | 고객ID | bigint |  | FK | `customer.customer.customer_id` |  |
| `property_code` | 사업장코드 | char(3) |  | FK | `resort.property.property_code` |  |
| `issued_date` | 발행일 | date |  |  |  |  |
| `amount` | 발행금액 | numeric(15,0) |  |  |  |  |
| `due_date` | 상환기한 | date |  |  |  |  |
| `settled_amount` | 상환금액 | numeric(15,0) |  |  |  | 기본값 0 |
| `settled_date` | 상환완료일 | date | Y |  |  |  |
| `marker_status` | 크레딧상태 | varchar(2) |  |  |  | 01 미상환, 02 상환, 03 연체 |
| `issued_by` | 발행자 | varchar(30) |  | FK | `common.app_user.user_id` |  |
| `approved_by` | 승인자 | varchar(30) |  | FK | `common.app_user.user_id` |  |

### `cage.cage_day` — 케이지일마감

케이지의 현금·칩스 시재. 예상 시재와 실사 시재의 차이가 과부족이다  
구분: transaction  
SF=1 예상 행수: 2,900

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `property_code` | 사업장코드 | char(3) |  | PK,FK | `resort.property.property_code` |  |
| `business_date` | 영업일자 | date |  | PK |  |  |
| `opening_cash` | 개시현금 | numeric(15,0) |  |  |  |  |
| `cash_in` | 입금 | numeric(15,0) |  |  |  | 기본값 0 |
| `cash_out` | 출금 | numeric(15,0) |  |  |  | 기본값 0 |
| `count_in` | 계수실인계액 | numeric(15,0) |  |  |  | 드롭박스와 머신 현금함에서 넘겨받은 현금 기본값 0 |
| `bank_in` | 은행인출액 | numeric(15,0) |  |  |  | 기본값 0 |
| `bank_out` | 은행예치액 | numeric(15,0) |  |  |  | 기본값 0 |
| `expected_cash` | 예상현금 | numeric(15,0) | Y |  |  | 생성 컬럼 |
| `counted_cash` | 실사현금 | numeric(15,0) | Y |  |  |  |
| `opening_chip` | 개시칩스 | numeric(15,0) |  |  |  |  |
| `chip_in` | 칩스입고 | numeric(15,0) |  |  |  | 고객 교환과 테이블 회수 기본값 0 |
| `chip_out` | 칩스출고 | numeric(15,0) |  |  |  | 필, 크레딧, 칩스 판매 기본값 0 |
| `expected_chip` | 예상칩스 | numeric(15,0) | Y |  |  | 생성 컬럼 |
| `counted_chip` | 실사칩스 | numeric(15,0) | Y |  |  |  |
| `day_status` | 마감상태 | varchar(2) |  |  |  | 01 영업중, 02 실사 완료, 04 확정 기본값 '01' |
| `counted_by` | 실사자 | varchar(30) | Y | FK | `common.app_user.user_id` |  |
| `verified_by` | 확인자 | varchar(30) | Y | FK | `common.app_user.user_id` |  |
| `counted_at` | 실사일시 | timestamptz | Y |  |  |  |

### `cage.cage_count` — 시재실사내역

권종·칩스 액면별로 센 시재  
구분: transaction  
SF=1 예상 행수: 29,000

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `property_code` | 사업장코드 | char(3) |  | PK,FK | `resort.property.property_code` |  |
| `business_date` | 영업일자 | date |  | PK |  |  |
| `item_type` | 실사구분 | varchar(2) |  | PK |  | 01 원화 지폐, 02 칩스 |
| `face_value` | 액면가 | numeric(15,0) |  | PK |  |  |
| `quantity` | 수량 | integer |  |  |  |  |
| `amount` | 금액 | numeric(15,0) |  |  |  |  |

## tito (티켓)

### `tito.kiosk` — 무인교환기

티켓을 현금으로 바꿔 주는 기기  
구분: master  
SF=1 예상 행수: 19

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `kiosk_id` | 교환기ID | integer |  | PK |  |  |
| `property_code` | 사업장코드 | char(3) |  | FK | `resort.property.property_code` |  |
| `kiosk_no` | 교환기번호 | varchar(10) |  |  |  |  |
| `max_payout` | 1회지급한도 | numeric(15,0) |  |  |  |  |
| `floor_x` | 배치X | smallint |  |  |  |  |
| `floor_y` | 배치Y | smallint |  |  |  |  |
| `kiosk_status` | 기기상태 | varchar(2) |  |  |  | 01 운영, 02 점검중 기본값 '01' |

### `tito.ticket` — 티켓

머신이 현금 대신 내주는 바코드 티켓. 한 번만 쓸 수 있다  
구분: transaction  
SF=1 예상 행수: 684,000

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `ticket_id` | 티켓ID | bigint |  | PK |  |  |
| `validation_no` | 검증번호 | char(18) |  | UQ |  | 사업장 2 + 연중일 3 + 난수 12 + 검사숫자 1 |
| `property_code` | 사업장코드 | char(3) |  | FK | `resort.property.property_code` |  |
| `machine_id` | 발권머신ID | integer |  | FK | `casino.gaming_machine.machine_id` |  |
| `business_date` | 발권영업일 | date |  |  |  |  |
| `issued_at` | 발권일시 | timestamptz |  |  |  |  |
| `session_id` | 게임기록ID | bigint | Y |  | `casino.play_session.session_id (논리)` |  |
| `customer_id` | 고객ID | bigint | Y |  | `customer.customer.customer_id (논리)` |  |
| `amount` | 금액 | numeric(15,0) |  |  |  |  |
| `valid_until` | 유효일 | date |  |  |  |  |
| `ticket_status` | 티켓상태 | varchar(2) |  |  |  | 01 미사용, 02 회수, 03 만료, 04 무효 기본값 '01' |
| `redeem_type` | 회수구분 | varchar(2) | Y |  |  | 01 케이지, 02 무인교환기, 03 머신 투입 |
| `redeem_device_id` | 회수기기ID | bigint | Y |  |  | 교환기ID 또는 머신ID |
| `redeemed_at` | 회수일시 | timestamptz | Y |  |  |  |
| `redeemed_date` | 회수영업일 | date | Y |  |  |  |

참조하는 테이블: `tito.ticket_event.ticket_id`(논리)

### `tito.ticket_event` — 티켓이력

티켓의 발권·조회·지급·거절 기록. 고치거나 지울 수 없다  
구분: history  
SF=1 예상 행수: 1,360,000  
파티션: RANGE(event_at) 월별 2025-01-01 ~ 2027-04-01 + DEFAULT

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `event_id` | 이력ID | bigint |  | PK |  |  |
| `event_at` | 발생일시 | timestamptz |  | PK |  |  |
| `ticket_id` | 티켓ID | bigint | Y |  | `tito.ticket.ticket_id (논리)` |  |
| `validation_no` | 검증번호 | char(18) |  |  |  |  |
| `event_type` | 이력구분 | varchar(2) |  |  |  | 01 발권, 02 지급, 03 머신 투입, 04 만료, 05 무효, 06 지급 거절 |
| `device_type` | 기기구분 | varchar(2) |  |  |  | 01 머신, 02 케이지, 03 무인교환기, 04 시스템 |
| `device_id` | 기기ID | bigint | Y |  |  |  |
| `user_id` | 처리자 | varchar(30) | Y |  | `common.app_user.user_id (논리)` |  |
| `message` | 내용 | varchar(200) | Y |  |  |  |

## hotel (호텔)

### `hotel.room_type` — 객실유형

객실 유형과 기준 요금  
구분: master  
SF=1 예상 행수: 8

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `room_type_id` | 객실유형ID | integer |  | PK |  |  |
| `property_code` | 사업장코드 | char(3) |  | FK | `resort.property.property_code` |  |
| `type_code` | 유형코드 | varchar(4) |  |  |  |  |
| `type_name` | 유형명 | varchar(50) |  |  |  |  |
| `room_area` | 면적 | numeric(6,1) |  |  |  | ㎡ |
| `max_guests` | 최대인원 | smallint |  |  |  |  |
| `bed_type` | 침대 | varchar(50) |  |  |  |  |
| `view_name` | 전망 | varchar(50) |  |  |  |  |
| `base_rate` | 기준요금 | numeric(15,0) |  |  |  | 수요지수 1.000 인 날의 1박 요금(부가세 별도) |
| `description` | 소개 | varchar(500) |  |  |  |  |
| `sort_order` | 정렬순서 | smallint |  |  |  |  |

참조하는 테이블: `hotel.room.room_type_id`, `hotel.rate_calendar.room_type_id`, `hotel.reservation.room_type_id`

### `hotel.room` — 객실

객실별 현재 상태  
구분: master  
SF=1 예상 행수: 1,230

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `room_id` | 객실ID | integer |  | PK |  |  |
| `property_code` | 사업장코드 | char(3) |  | FK | `resort.property.property_code` |  |
| `room_type_id` | 객실유형ID | integer |  | FK | `hotel.room_type.room_type_id` |  |
| `room_no` | 객실번호 | varchar(6) |  |  |  |  |
| `floor_no` | 층 | smallint |  |  |  |  |
| `room_status` | 객실상태 | varchar(2) |  |  |  | 01 공실(정비 완료), 02 공실(정비 필요), 03 투숙, 04 판매 중지 기본값 '01' |
| `status_changed_at` | 상태변경일시 | timestamptz |  |  |  | 기본값 now() |

참조하는 테이블: `hotel.stay.room_id`, `hotel.housekeeping_task.room_id`

### `hotel.rate_calendar` — 일자별요금

객실유형·날짜별 판매 요금  
구분: reference  
SF=1 예상 행수: 8,760

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `room_type_id` | 객실유형ID | integer |  | PK,FK | `hotel.room_type.room_type_id` |  |
| `stay_date` | 숙박일 | date |  | PK |  |  |
| `rate_amount` | 1박요금 | numeric(15,0) |  |  |  | 부가세 별도 |
| `closed_yn` | 판매중지여부 | char(1) |  |  |  | 기본값 'N' |

### `hotel.reservation` — 예약

객실 예약  
구분: transaction  
SF=1 예상 행수: 407,000

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `reservation_id` | 예약ID | bigint |  | PK |  |  |
| `reservation_no` | 예약번호 | varchar(16) |  | UQ |  |  |
| `property_code` | 사업장코드 | char(3) |  | FK | `resort.property.property_code` |  |
| `room_type_id` | 객실유형ID | integer |  | FK | `hotel.room_type.room_type_id` |  |
| `customer_id` | 고객ID | bigint |  | FK | `customer.customer.customer_id` |  |
| `arrival_date` | 도착일 | date |  |  |  |  |
| `departure_date` | 출발일 | date |  |  |  |  |
| `guest_count` | 인원 | smallint |  |  |  | 기본값 2 |
| `channel_code` | 예약채널 | varchar(2) |  |  |  | 01 홈페이지, 02 전화, 03 온라인여행사, 04 여행사, 05 카지노 콤프, 06 현장 |
| `room_amount` | 객실료합계 | numeric(15,0) |  |  |  | 부가세 별도 |
| `discount_rate` | 할인율 | numeric(5,3) |  |  |  | 기본값 0 |
| `comp_id` | 콤프ID | bigint | Y | FK | `customer.comp.comp_id` |  |
| `booked_at` | 예약일시 | timestamptz |  |  |  |  |
| `reservation_status` | 예약상태 | varchar(2) |  |  |  | 01 예약, 02 투숙, 03 퇴실, 04 취소, 05 노쇼 |
| `cancelled_at` | 취소일시 | timestamptz | Y |  |  |  |
| `request_note` | 요청사항 | varchar(500) | Y |  |  |  |
| `external_no` | 외부예약번호 | varchar(30) | Y |  |  | 온라인여행사 예약번호 |

참조하는 테이블: `hotel.stay.reservation_id`, `hotel.folio.reservation_id`

### `hotel.stay` — 투숙

체크인부터 체크아웃까지  
구분: transaction  
SF=1 예상 행수: 352,000

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `stay_id` | 투숙ID | bigint |  | PK |  |  |
| `reservation_id` | 예약ID | bigint |  | UQ,FK | `hotel.reservation.reservation_id` |  |
| `property_code` | 사업장코드 | char(3) |  | FK | `resort.property.property_code` |  |
| `room_id` | 객실ID | integer |  | FK | `hotel.room.room_id` |  |
| `customer_id` | 고객ID | bigint |  | FK | `customer.customer.customer_id` |  |
| `check_in_date` | 입실영업일 | date |  |  |  |  |
| `planned_departure_date` | 퇴실예정일 | date |  |  |  |  |
| `check_in_at` | 입실일시 | timestamptz |  |  |  |  |
| `check_out_date` | 퇴실영업일 | date | Y |  |  |  |
| `check_out_at` | 퇴실일시 | timestamptz | Y |  |  |  |
| `stay_status` | 투숙상태 | varchar(2) |  |  |  | 01 투숙중, 02 퇴실 |
| `checked_in_by` | 입실처리자 | varchar(30) |  | FK | `common.app_user.user_id` |  |
| `checked_out_by` | 퇴실처리자 | varchar(30) | Y | FK | `common.app_user.user_id` |  |

참조하는 테이블: `hotel.folio.stay_id`

### `hotel.folio` — 고객계정

투숙객 앞으로 청구할 금액을 모으는 계정  
구분: transaction  
SF=1 예상 행수: 358,000

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `folio_id` | 고객계정ID | bigint |  | PK |  |  |
| `folio_no` | 고객계정번호 | varchar(16) |  | UQ |  |  |
| `reservation_id` | 예약ID | bigint |  | FK | `hotel.reservation.reservation_id` |  |
| `stay_id` | 투숙ID | bigint | Y | FK | `hotel.stay.stay_id` | 노쇼 위약금 계정은 비어 있다 |
| `property_code` | 사업장코드 | char(3) |  | FK | `resort.property.property_code` |  |
| `customer_id` | 고객ID | bigint |  | FK | `customer.customer.customer_id` |  |
| `opened_date` | 개설일 | date |  |  |  |  |
| `closed_date` | 정산일 | date | Y |  |  |  |
| `folio_status` | 계정상태 | varchar(2) |  |  |  | 01 열림, 02 정산 완료 |

참조하는 테이블: `resort.facility_sale.folio_id`(논리), `hotel.folio_line.folio_id`(논리)

### `hotel.folio_line` — 고객계정내역

객실료·이용료(+)와 결제(-). 객실료는 야간감사가 날마다 올린다  
구분: transaction  
SF=1 예상 행수: 1,170,000  
파티션: RANGE(business_date) 월별 2025-01-01 ~ 2027-04-01 + DEFAULT

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `line_id` | 내역ID | bigint |  | PK |  |  |
| `business_date` | 영업일자 | date |  | PK |  |  |
| `folio_id` | 고객계정ID | bigint |  |  | `hotel.folio.folio_id (논리)` |  |
| `property_code` | 사업장코드 | char(3) |  |  | `resort.property.property_code (논리)` |  |
| `line_type` | 내역구분 | varchar(2) |  |  |  | 01 객실료, 02 식음, 03 부대시설, 04 미니바·기타, 05 노쇼 위약금, 11 카드 결제, 12 현금 결제, 13 콤프 정산, 14 포인트 결제 |
| `description` | 내용 | varchar(200) |  |  |  |  |
| `net_amount` | 공급가액 | numeric(15,0) |  |  |  |  |
| `vat_amount` | 부가세 | numeric(15,0) |  |  |  | 기본값 0 |
| `amount` | 금액 | numeric(15,0) | Y |  |  | 청구는 양수, 결제는 음수 생성 컬럼 |
| `posted_at` | 기록일시 | timestamptz |  |  |  |  |
| `posted_by` | 기록자 | varchar(30) |  |  |  | 야간감사가 올린 줄은 NIGHT_AUDIT |
| `source_id` | 발생원천ID | bigint | Y |  |  | 부대업장 전표ID |

### `hotel.housekeeping_task` — 객실정비

객실 정비 배정과 완료  
구분: transaction  
SF=1 예상 행수: 351,000

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `task_id` | 정비ID | bigint |  | PK |  |  |
| `room_id` | 객실ID | integer |  | FK | `hotel.room.room_id` |  |
| `business_date` | 영업일자 | date |  |  |  |  |
| `task_type` | 정비구분 | varchar(2) |  |  |  | 01 퇴실 정비, 02 점검·보수 |
| `assignee_name` | 담당자 | varchar(50) | Y |  |  |  |
| `task_status` | 정비상태 | varchar(2) |  |  |  | 01 대기, 02 완료 |
| `completed_at` | 완료일시 | timestamptz | Y |  |  |  |

### `hotel.night_audit` — 야간감사

호텔 영업일 마감. 객실료를 올리고 미결 계정을 맞춘 뒤 다음 영업일로 넘긴다  
구분: transaction  
SF=1 예상 행수: 1,450

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `audit_id` | 야간감사ID | bigint |  | PK |  |  |
| `property_code` | 사업장코드 | char(3) |  | FK | `resort.property.property_code` |  |
| `business_date` | 영업일자 | date |  |  |  |  |
| `audit_status` | 감사상태 | varchar(2) |  |  |  | 01 대기, 02 완료 |
| `auditor_user_id` | 감사자 | varchar(30) | Y | FK | `common.app_user.user_id` |  |
| `started_at` | 시작일시 | timestamptz | Y |  |  |  |
| `completed_at` | 완료일시 | timestamptz | Y |  |  |  |
| `opening_ledger` | 전일미결잔액 | numeric(15,0) |  |  |  | 투숙객 계정의 전날 잔액 합계 기본값 0 |
| `charge_amount` | 당일청구액 | numeric(15,0) |  |  |  | 기본값 0 |
| `payment_amount` | 당일결제액 | numeric(15,0) |  |  |  | 기본값 0 |
| `closing_ledger` | 당일미결잔액 | numeric(15,0) | Y |  |  | 생성 컬럼 |

참조하는 테이블: `hotel.night_audit_step.audit_id`

### `hotel.night_audit_step` — 야간감사단계

야간감사 단계별 결과  
구분: transaction  
SF=1 예상 행수: 10,200

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `audit_id` | 야간감사ID | bigint |  | PK,FK | `hotel.night_audit.audit_id` |  |
| `step_no` | 단계번호 | smallint |  | PK |  |  |
| `step_name` | 단계명 | varchar(50) |  |  |  |  |
| `step_result` | 결과 | varchar(2) |  |  |  | 01 정상, 02 확인 필요 |
| `item_count` | 건수 | integer |  |  |  |  |
| `amount` | 금액 | numeric(15,0) | Y |  |  |  |
| `message` | 내용 | varchar(300) |  |  |  |  |

### `hotel.hotel_day` — 호텔일일실적

야간감사가 만드는 일일 영업보고  
구분: transaction  
SF=1 예상 행수: 1,450

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `property_code` | 사업장코드 | char(3) |  | PK,FK | `resort.property.property_code` |  |
| `business_date` | 영업일자 | date |  | PK |  |  |
| `rooms_total` | 전체객실 | integer |  |  |  |  |
| `rooms_out` | 판매중지객실 | integer |  |  |  | 기본값 0 |
| `rooms_sold` | 판매객실 | integer |  |  |  | 콤프 객실 포함 |
| `rooms_comp` | 콤프객실 | integer |  |  |  |  |
| `arrival_count` | 입실 | integer |  |  |  |  |
| `departure_count` | 퇴실 | integer |  |  |  |  |
| `no_show_count` | 노쇼 | integer |  |  |  |  |
| `guest_count` | 투숙인원 | integer |  |  |  |  |
| `room_revenue` | 객실매출 | numeric(15,0) |  |  |  | 부가세 제외, 콤프 포함 |
| `facility_revenue` | 부대매출 | numeric(15,0) |  |  |  | 부가세 제외 |
| `occupancy_rate` | 객실점유율 | numeric(5,2) | Y |  |  | 생성 컬럼 |
| `adr` | 평균객실단가 | numeric(15,0) | Y |  |  | 생성 컬럼 |
| `revpar` | 객실당매출 | numeric(15,0) | Y |  |  | 생성 컬럼 |

## pricing (단가관리)

### `pricing.item` — 품목

구매 품목  
구분: master  
SF=1 예상 행수: 60

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `item_id` | 품목ID | integer |  | PK |  |  |
| `item_code` | 품목코드 | varchar(10) |  | UQ |  |  |
| `item_name` | 품목명 | varchar(100) |  |  |  |  |
| `category_code` | 품목분류 | varchar(2) |  |  |  | 01 식재료, 02 음료, 03 객실 비품, 04 린넨, 05 게임용품, 06 유니폼, 07 시설 |
| `unit_name` | 단위 | varchar(10) |  |  |  |  |
| `item_status` | 품목상태 | varchar(2) |  |  |  | 01 사용, 02 중지 기본값 '01' |

참조하는 테이블: `pricing.price_agreement.item_id`, `pricing.price_change.item_id`, `pricing.purchase_order_line.item_id`, `pricing.recipe_line.item_id`

### `pricing.supplier` — 공급사

거래하는 공급사  
구분: master  
SF=1 예상 행수: 16

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `supplier_id` | 공급사ID | integer |  | PK |  |  |
| `supplier_name` | 공급사명 | varchar(100) |  |  |  |  |
| `business_no` | 사업자등록번호 | varchar(20) |  |  |  | 가상 번호 |
| `payment_days` | 대금지급일수 | smallint |  |  |  |  |
| `supplier_status` | 거래상태 | varchar(2) |  |  |  | 01 거래, 02 중지 기본값 '01' |

참조하는 테이블: `pricing.price_agreement.supplier_id`, `pricing.price_change.supplier_id`, `pricing.purchase_order.supplier_id`

### `pricing.price_agreement` — 단가계약

품목·공급사별 계약단가와 적용 기간  
구분: master  
SF=1 예상 행수: 600

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `agreement_id` | 단가계약ID | integer |  | PK |  |  |
| `item_id` | 품목ID | integer |  | FK | `pricing.item.item_id` |  |
| `supplier_id` | 공급사ID | integer |  | FK | `pricing.supplier.supplier_id` |  |
| `unit_price` | 계약단가 | numeric(15,0) |  |  |  |  |
| `valid_from` | 적용시작일 | date |  |  |  |  |
| `valid_to` | 적용종료일 | date | Y |  |  |  |
| `approved_by` | 승인자 | varchar(30) |  | FK | `common.app_user.user_id` |  |

### `pricing.price_change` — 단가변경신청

계약단가를 바꾸려는 신청과 결재  
구분: transaction  
SF=1 예상 행수: 52

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `change_id` | 신청ID | integer |  | PK |  |  |
| `item_id` | 품목ID | integer |  | FK | `pricing.item.item_id` |  |
| `supplier_id` | 공급사ID | integer |  | FK | `pricing.supplier.supplier_id` |  |
| `current_price` | 현재단가 | numeric(15,0) |  |  |  |  |
| `proposed_price` | 신청단가 | numeric(15,0) |  |  |  |  |
| `change_rate` | 변동률 | numeric(7,2) | Y |  |  | 생성 컬럼 |
| `apply_from` | 적용희망일 | date |  |  |  |  |
| `reason` | 사유 | varchar(500) |  |  |  |  |
| `change_status` | 신청상태 | varchar(2) |  |  |  | 01 신청, 02 승인, 03 반려 기본값 '01' |
| `requested_by` | 신청자 | varchar(30) |  | FK | `common.app_user.user_id` |  |
| `requested_at` | 신청일시 | timestamptz |  |  |  |  |
| `decided_by` | 결재자 | varchar(30) | Y | FK | `common.app_user.user_id` |  |
| `decided_at` | 결재일시 | timestamptz | Y |  |  |  |
| `decision_note` | 결재의견 | varchar(500) | Y |  |  |  |

### `pricing.purchase_order` — 발주

사업장별 발주서  
구분: transaction  
SF=1 예상 행수: 8,070

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `po_id` | 발주ID | bigint |  | PK |  |  |
| `po_no` | 발주번호 | varchar(20) |  | UQ |  |  |
| `property_code` | 사업장코드 | char(3) |  | FK | `resort.property.property_code` |  |
| `supplier_id` | 공급사ID | integer |  | FK | `pricing.supplier.supplier_id` |  |
| `order_date` | 발주일 | date |  |  |  |  |
| `receive_date` | 입고일 | date | Y |  |  |  |
| `po_status` | 발주상태 | varchar(2) |  |  |  | 01 발주, 02 입고, 03 취소 |

참조하는 테이블: `pricing.purchase_order_line.po_id`

### `pricing.purchase_order_line` — 발주내역

발주 품목과 단가. 계약단가와 다른 발주를 찾을 수 있다  
구분: transaction  
SF=1 예상 행수: 19,800

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `po_id` | 발주ID | bigint |  | PK,FK | `pricing.purchase_order.po_id` |  |
| `line_no` | 줄번호 | smallint |  | PK |  |  |
| `item_id` | 품목ID | integer |  | FK | `pricing.item.item_id` |  |
| `quantity` | 수량 | numeric(12,2) |  |  |  |  |
| `order_price` | 발주단가 | numeric(15,0) |  |  |  |  |
| `contract_price` | 계약단가 | numeric(15,0) |  |  |  | 발주일에 유효한 단가 |
| `line_amount` | 금액 | numeric(15,0) | Y |  |  | 생성 컬럼 |

### `pricing.menu` — 메뉴

식음업장 메뉴와 판매가  
구분: master  
SF=1 예상 행수: 20

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `menu_id` | 메뉴ID | integer |  | PK |  |  |
| `facility_id` | 업장ID | integer |  | FK | `resort.facility.facility_id` |  |
| `menu_name` | 메뉴명 | varchar(100) |  |  |  |  |
| `sale_price` | 판매가 | numeric(15,0) |  |  |  | 부가세 별도 |
| `sales_weight` | 판매비중 | smallint |  |  |  | 업장 매출을 메뉴에 나눌 때 쓰는 가중치 |

참조하는 테이블: `pricing.recipe_line.menu_id`, `pricing.menu_sales_day.menu_id`

### `pricing.recipe_line` — 레시피

메뉴 1인분에 들어가는 품목과 양  
구분: reference  
SF=1 예상 행수: 67

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `menu_id` | 메뉴ID | integer |  | PK,FK | `pricing.menu.menu_id` |  |
| `item_id` | 품목ID | integer |  | PK,FK | `pricing.item.item_id` |  |
| `quantity` | 소요량 | numeric(10,3) |  |  |  |  |

### `pricing.menu_sales_day` — 메뉴일판매

메뉴별 하루 판매량과 표준원가  
구분: transaction  
SF=1 예상 행수: 14,500

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `menu_id` | 메뉴ID | integer |  | PK,FK | `pricing.menu.menu_id` |  |
| `business_date` | 영업일자 | date |  | PK |  |  |
| `quantity` | 판매수량 | integer |  |  |  |  |
| `sales_amount` | 판매금액 | numeric(15,0) |  |  |  |  |
| `cost_amount` | 표준원가 | numeric(15,0) |  |  |  | 레시피 소요량 × 그날의 계약단가 |

## hr (인사)

### `hr.department` — 부서

사업장별 부서  
구분: master  
SF=1 예상 행수: 41

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `department_id` | 부서ID | integer |  | PK |  |  |
| `property_code` | 사업장코드 | char(3) |  | FK | `resort.property.property_code` |  |
| `department_name` | 부서명 | varchar(100) |  |  |  |  |
| `segment_code` | 원가부문 | varchar(2) |  |  |  | 01 카지노, 02 호텔, 03 부대시설, 04 관리 |

참조하는 테이블: `hr.employee.department_id`

### `hr.employee` — 직원

임직원  
구분: master  
SF=1 예상 행수: 3,900

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `employee_id` | 직원ID | bigint |  | PK |  |  |
| `employee_no` | 사번 | varchar(10) |  | UQ |  |  |
| `employee_name` | 성명 | varchar(50) |  |  |  |  |
| `department_id` | 부서ID | integer |  | FK | `hr.department.department_id` |  |
| `property_code` | 사업장코드 | char(3) |  | FK | `resort.property.property_code` |  |
| `job_title` | 직무 | varchar(50) |  |  |  |  |
| `grade_name` | 직급 | varchar(20) |  |  |  |  |
| `employment_type` | 고용형태 | varchar(2) |  |  |  | 01 정규직, 02 계약직 |
| `hired_date` | 입사일 | date |  |  |  |  |
| `left_date` | 퇴사일 | date | Y |  |  |  |
| `base_salary` | 월기본급 | numeric(15,0) |  |  |  |  |
| `casino_staff_yn` | 카지노종사원여부 | char(1) |  |  |  | 카지노종사원은 게임에 참여할 수 없다 |
| `employee_status` | 재직상태 | varchar(2) |  |  |  | 01 재직, 02 휴직, 03 퇴직 기본값 '01' |

참조하는 테이블: `common.app_user.employee_id`, `hr.work_schedule.employee_id`(논리), `hr.leave_request.employee_id`, `hr.payroll.employee_id`, `hr.training.employee_id`, `surveillance.incident.employee_id`

### `hr.work_schedule` — 근무기록

근무 편성과 실제 출퇴근  
구분: transaction  
SF=1 예상 행수: 1,970,000  
파티션: RANGE(work_date) 월별 2025-01-01 ~ 2027-04-01 + DEFAULT

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `employee_id` | 직원ID | bigint |  | PK | `hr.employee.employee_id (논리)` |  |
| `work_date` | 근무일 | date |  | PK |  |  |
| `property_code` | 사업장코드 | char(3) |  |  | `resort.property.property_code (논리)` |  |
| `shift_code` | 근무조 | varchar(2) |  |  |  | 01 주간(06시), 02 오후(14시), 03 야간(22시), 04 일반(09시) |
| `clock_in_at` | 출근일시 | timestamptz | Y |  |  |  |
| `clock_out_at` | 퇴근일시 | timestamptz | Y |  |  |  |
| `regular_minutes` | 소정근로 | smallint |  |  |  | 분 |
| `overtime_minutes` | 연장근로 | smallint |  |  |  | 기본값 0 |
| `night_minutes` | 야간근로 | smallint |  |  |  | 22시부터 06시 기본값 0 |
| `attendance_status` | 근태상태 | varchar(2) |  |  |  | 01 정상, 02 지각, 03 결근, 04 휴가 |

### `hr.leave_request` — 휴가신청

휴가 신청과 결재  
구분: transaction  
SF=1 예상 행수: 55,600

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `leave_id` | 휴가ID | bigint |  | PK |  |  |
| `employee_id` | 직원ID | bigint |  | FK | `hr.employee.employee_id` |  |
| `leave_type` | 휴가구분 | varchar(2) |  |  |  | 01 연차, 02 병가, 03 경조 |
| `start_date` | 시작일 | date |  |  |  |  |
| `end_date` | 종료일 | date |  |  |  |  |
| `leave_status` | 신청상태 | varchar(2) |  |  |  | 01 신청, 02 승인, 03 반려 |
| `requested_at` | 신청일시 | timestamptz |  |  |  |  |
| `decided_by` | 결재자 | varchar(30) | Y | FK | `common.app_user.user_id` |  |

### `hr.payroll` — 급여

월별 급여. 연장·야간 수당은 근무기록으로 계산한다  
구분: transaction  
SF=1 예상 행수: 88,200

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `employee_id` | 직원ID | bigint |  | PK,FK | `hr.employee.employee_id` |  |
| `pay_month` | 급여월 | date |  | PK |  | 그 달의 1일 |
| `base_pay` | 기본급 | numeric(15,0) |  |  |  |  |
| `overtime_pay` | 연장수당 | numeric(15,0) |  |  |  |  |
| `night_pay` | 야간수당 | numeric(15,0) |  |  |  |  |
| `deduction_amount` | 공제액 | numeric(15,0) |  |  |  |  |
| `net_pay` | 실지급액 | numeric(15,0) | Y |  |  | 생성 컬럼 |
| `paid_date` | 지급일 | date | Y |  |  |  |

### `hr.training` — 법정교육이수

직원별 교육 이수와 유효일  
구분: transaction  
SF=1 예상 행수: 30,700

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `training_id` | 이수ID | bigint |  | PK |  |  |
| `employee_id` | 직원ID | bigint |  | FK | `hr.employee.employee_id` |  |
| `course_code` | 교육과정 | varchar(2) |  |  |  | 01 자금세탁방지, 02 책임도박, 03 산업안전보건, 04 직장 내 성희롱 예방, 05 개인정보 보호 |
| `completed_date` | 이수일 | date |  |  |  |  |
| `valid_until` | 유효일 | date |  |  |  |  |

## compliance (준법)

### `compliance.kyc_review` — 고객확인

고객확인(CDD)과 강화된 고객확인(EDD) 결과  
구분: history  
SF=1 예상 행수: 538,000

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `review_id` | 고객확인ID | bigint |  | PK |  |  |
| `customer_id` | 고객ID | bigint |  | FK | `customer.customer.customer_id` |  |
| `review_type` | 확인구분 | varchar(2) |  |  |  | 01 일반(CDD), 02 강화(EDD) |
| `reviewed_date` | 확인일 | date |  |  |  |  |
| `next_review_date` | 다음확인일 | date |  |  |  |  |
| `risk_grade` | 위험등급 | varchar(2) |  |  |  | 01 낮음, 02 보통, 03 높음 |
| `fund_source` | 자금원천 | varchar(100) | Y |  |  | 강화된 고객확인에서는 반드시 적는다 |
| `reviewed_by` | 확인자 | varchar(30) |  | FK | `common.app_user.user_id` |  |

### `compliance.aml_alert` — 의심거래탐지

규칙으로 찾은 의심 거래. 보고책임자가 보고 여부를 정한다  
구분: transaction  
SF=1 예상 행수: 210

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `alert_id` | 탐지ID | bigint |  | PK |  |  |
| `rule_code` | 탐지규칙 | varchar(2) |  |  |  | 01 기준금액 바로 아래 나눠 거래, 02 게임 없이 칩스 교환, 03 짧은 기간 고액 반복 |
| `customer_id` | 고객ID | bigint |  | FK | `customer.customer.customer_id` |  |
| `property_code` | 사업장코드 | char(3) |  | FK | `resort.property.property_code` |  |
| `business_date` | 영업일자 | date |  |  |  |  |
| `amount` | 금액 | numeric(15,0) |  |  |  |  |
| `detail` | 내용 | varchar(500) |  |  |  |  |
| `alert_status` | 검토상태 | varchar(2) |  |  |  | 01 검토 대기, 02 보고 결정, 03 보고하지 않음 기본값 '01' |
| `decided_by` | 보고책임자 | varchar(30) | Y | FK | `common.app_user.user_id` |  |
| `decided_at` | 결정일시 | timestamptz | Y |  |  |  |
| `decision_note` | 판단근거 | varchar(500) | Y |  |  |  |

참조하는 테이블: `compliance.str_report.alert_id`

### `compliance.ctr_report` — 고액현금거래보고

같은 고객이 하루에 주거나 받은 현금이 1천만원 이상이면 30일 안에 금융정보분석원에 보고한다  
구분: transaction  
SF=1 예상 행수: 211,000

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `ctr_id` | CTR ID | bigint |  | PK |  |  |
| `report_no` | 보고번호 | varchar(24) |  | UQ |  |  |
| `company_code` | 보고법인 | char(3) |  | FK | `resort.company.company_code` |  |
| `customer_id` | 고객ID | bigint |  | FK | `customer.customer.customer_id` |  |
| `business_date` | 거래일 | date |  |  |  |  |
| `flow_type` | 거래방향 | varchar(2) |  |  |  | 01 영수(고객에게 받은 현금), 02 지급(고객에게 준 현금) |
| `amount` | 금액 | numeric(15,0) |  |  |  |  |
| `txn_count` | 거래건수 | integer |  |  |  |  |
| `due_date` | 보고기한 | date |  |  |  |  |
| `report_status` | 보고상태 | varchar(2) |  |  |  | 01 보고 대기, 02 전송중, 03 접수, 04 반려 기본값 '01' |
| `submitted_at` | 전송일시 | timestamptz | Y |  |  |  |
| `accepted_at` | 접수일시 | timestamptz | Y |  |  |  |
| `receipt_no` | 접수번호 | varchar(30) | Y |  |  |  |

### `compliance.str_report` — 의심거래보고

보고하기로 정한 의심거래. 결정한 날부터 3영업일 안에 보고한다. 보고 사실은 준법 담당자만 볼 수 있다  
구분: transaction  
SF=1 예상 행수: 80

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `str_id` | STR ID | bigint |  | PK |  |  |
| `report_no` | 보고번호 | varchar(24) |  | UQ |  |  |
| `alert_id` | 탐지ID | bigint |  | UQ,FK | `compliance.aml_alert.alert_id` |  |
| `company_code` | 보고법인 | char(3) |  | FK | `resort.company.company_code` |  |
| `customer_id` | 고객ID | bigint |  | FK | `customer.customer.customer_id` |  |
| `decided_date` | 보고결정일 | date |  |  |  |  |
| `due_date` | 보고기한 | date |  |  |  |  |
| `summary` | 의심사유 | varchar(1000) |  |  |  |  |
| `report_status` | 보고상태 | varchar(2) |  |  |  | 01 보고 대기, 02 전송중, 03 접수, 04 반려 기본값 '01' |
| `submitted_at` | 전송일시 | timestamptz | Y |  |  |  |
| `accepted_at` | 접수일시 | timestamptz | Y |  |  |  |
| `receipt_no` | 접수번호 | varchar(30) | Y |  |  |  |

### `compliance.inspection` — 검사·점검

카지노기구와 전산시설 검사, 자체 점검 이력  
구분: transaction  
SF=1 예상 행수: 376

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `inspection_id` | 검사ID | bigint |  | PK |  |  |
| `property_code` | 사업장코드 | char(3) |  | FK | `resort.property.property_code` |  |
| `target_type` | 검사대상 | varchar(2) |  |  |  | 01 머신, 02 카지노 전산시설, 03 폐쇄회로, 04 카운트룸 |
| `machine_id` | 머신ID | integer | Y | FK | `casino.gaming_machine.machine_id` |  |
| `inspected_date` | 검사일 | date |  |  |  |  |
| `valid_until` | 유효일 | date | Y |  |  |  |
| `inspector_name` | 검사기관 | varchar(100) |  |  |  |  |
| `inspection_result` | 검사결과 | varchar(2) |  |  |  | 01 적합, 02 부적합, 03 조건부 적합 |
| `remark` | 비고 | varchar(500) | Y |  |  |  |

### `compliance.levy` — 기금·세금적립

영업장별 연간 누계 매출로 계산한 관광진흥개발기금과 개별소비세(누진)  
구분: transaction  
SF=1 예상 행수: 192

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `property_code` | 사업장코드 | char(3) |  | PK,FK | `resort.property.property_code` |  |
| `levy_type` | 적립구분 | varchar(2) |  | PK |  | 01 관광진흥개발기금, 02 개별소비세 |
| `base_month` | 기준월 | date |  | PK |  | 그 달의 1일 |
| `month_revenue` | 월매출 | numeric(15,0) |  |  |  |  |
| `year_revenue` | 연누계매출 | numeric(15,0) |  |  |  |  |
| `year_amount` | 연누계적립액 | numeric(15,0) |  |  |  |  |
| `month_amount` | 월적립액 | numeric(15,0) |  |  |  |  |
| `updated_at` | 계산일시 | timestamptz |  |  |  | 기본값 now() |

### `compliance.levy_bracket` — 기금·세금구간

누진 구간과 요율  
구분: reference  
SF=1 예상 행수: 6

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `levy_type` | 적립구분 | varchar(2) |  | PK |  | 01 관광진흥개발기금, 02 개별소비세 |
| `lower_amount` | 구간하한 | numeric(15,0) |  | PK |  |  |
| `upper_amount` | 구간상한 | numeric(15,0) | Y |  |  |  |
| `levy_rate` | 요율 | numeric(5,4) |  |  |  |  |
| `legal_basis` | 근거 | varchar(100) |  |  |  |  |

### `compliance.regulatory_report` — 감독기관보고

다음 달 10일까지 감독기관에 내는 월별 보고(영업준칙 제37조)  
구분: transaction  
SF=1 예상 행수: 276

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `report_id` | 보고ID | bigint |  | PK |  |  |
| `property_code` | 사업장코드 | char(3) |  | FK | `resort.property.property_code` |  |
| `report_type` | 보고구분 | varchar(2) |  |  |  | 01 입장객 현황, 02 매출액 현황, 03 크레딧 내역 |
| `report_month` | 대상월 | date |  |  |  | 그 달의 1일 |
| `due_date` | 제출기한 | date |  |  |  |  |
| `content` | 보고내용 | jsonb |  |  |  |  |
| `report_status` | 보고상태 | varchar(2) |  |  |  | 01 보고 대기, 02 전송중, 03 접수, 04 반려 기본값 '01' |
| `submitted_at` | 제출일시 | timestamptz | Y |  |  |  |
| `accepted_at` | 접수일시 | timestamptz | Y |  |  |  |
| `receipt_no` | 접수번호 | varchar(30) | Y |  |  |  |

## surveillance (서베일런스)

### `surveillance.camera` — 카메라

고정형 영상정보처리기기 관리대장  
구분: master  
SF=1 예상 행수: 660

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `camera_id` | 카메라ID | integer |  | PK |  |  |
| `property_code` | 사업장코드 | char(3) |  | FK | `resort.property.property_code` |  |
| `camera_no` | 카메라번호 | varchar(12) |  |  |  |  |
| `scene_code` | 촬영장면 | varchar(2) |  |  |  | 01 영업장 출입, 02 환전·출납, 03 게임 진행, 04 카운트룸 계산, 05 호텔 공용부, 06 직원 통제구역 |
| `camera_type` | 카메라종류 | varchar(2) |  |  |  | 01 고정, 02 회전(PTZ), 03 전방위 |
| `location_name` | 설치장소 | varchar(100) |  |  |  |  |
| `floor_x` | 배치X | smallint | Y |  |  | 카지노 영업장 안의 카메라만 |
| `floor_y` | 배치Y | smallint | Y |  |  |  |
| `retention_days` | 보관일수 | smallint |  |  |  | 영업준칙 하한(계산 장면 20일, 그 밖 6일) 이상, 회사 방침 30일 |
| `installed_date` | 설치일 | date |  |  |  |  |
| `camera_status` | 카메라상태 | varchar(2) |  |  |  | 01 정상, 02 장애, 03 점검중 기본값 '01' |

참조하는 테이블: `surveillance.camera_target.camera_id`, `surveillance.camera_outage.camera_id`, `surveillance.recording.camera_id`, `surveillance.alert.camera_id`, `surveillance.evidence.camera_id`, `surveillance.footage_request.camera_id`

### `surveillance.camera_target` — 카메라감시대상

카메라가 비추는 테이블·머신. 사각지대를 찾는 데 쓴다  
구분: master  
SF=1 예상 행수: 890

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `target_id` | 감시대상ID | integer |  | PK |  |  |
| `camera_id` | 카메라ID | integer |  | FK | `surveillance.camera.camera_id` |  |
| `table_id` | 테이블ID | integer | Y | FK | `casino.gaming_table.table_id` |  |
| `machine_id` | 머신ID | integer | Y | FK | `casino.gaming_machine.machine_id` |  |
| `primary_yn` | 주카메라여부 | char(1) |  |  |  | 기본값 'Y' |

### `surveillance.camera_outage` — 카메라장애

녹화가 끊긴 구간  
구분: history  
SF=1 예상 행수: 1,370

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `outage_id` | 장애ID | bigint |  | PK |  |  |
| `camera_id` | 카메라ID | integer |  | FK | `surveillance.camera.camera_id` |  |
| `business_date` | 영업일자 | date |  |  |  |  |
| `started_at` | 시작일시 | timestamptz |  |  |  |  |
| `ended_at` | 복구일시 | timestamptz | Y |  |  |  |
| `cause_code` | 원인 | varchar(2) |  |  |  | 01 통신, 02 전원, 03 저장장치, 04 정기점검 |
| `handled_by` | 처리자 | varchar(30) | Y | FK | `common.app_user.user_id` |  |
| `remark` | 비고 | varchar(300) | Y |  |  |  |

### `surveillance.recording` — 녹화보관

카메라·영업일별 녹화물. 보관기간이 지나면 파기하고 사건에 묶인 영상만 남긴다  
구분: transaction  
SF=1 예상 행수: 20,400

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `camera_id` | 카메라ID | integer |  | PK,FK | `surveillance.camera.camera_id` |  |
| `business_date` | 영업일자 | date |  | PK |  |  |
| `control_no` | 관리번호 | varchar(40) |  | UQ |  | 촬영장소와 날짜로 만든 번호(영업준칙) |
| `size_gb` | 용량 | numeric(8,1) |  |  |  |  |
| `gap_minutes` | 녹화공백 | smallint |  |  |  | 분 기본값 0 |
| `expires_on` | 파기예정일 | date |  |  |  |  |
| `recording_status` | 보관상태 | varchar(2) |  |  |  | 01 보관, 02 사건 보존 기본값 '01' |

### `surveillance.recording_disposal` — 녹화파기대장

날마다 파기한 녹화물 건수와 용량  
구분: history  
SF=1 예상 행수: 2,780

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `property_code` | 사업장코드 | char(3) |  | PK,FK | `resort.property.property_code` |  |
| `disposed_date` | 파기일 | date |  | PK |  |  |
| `recorded_date` | 녹화일 | date |  | PK |  |  |
| `recording_count` | 파기건수 | integer |  |  |  |  |
| `size_gb` | 파기용량 | numeric(12,1) |  |  |  |  |
| `disposed_by` | 처리자 | varchar(30) |  |  |  | 자동 파기는 SYSTEM |

### `surveillance.watch_log` — 모니터링일지

관제실 근무조별 감시 기록  
구분: transaction  
SF=1 예상 행수: 8,700

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `watch_id` | 일지ID | bigint |  | PK |  |  |
| `property_code` | 사업장코드 | char(3) |  | FK | `resort.property.property_code` |  |
| `business_date` | 영업일자 | date |  |  |  |  |
| `shift_code` | 근무조 | varchar(2) |  |  |  | 01 주간(06시), 02 오후(14시), 03 야간(22시) |
| `observer_user_id` | 감시자 | varchar(30) |  | FK | `common.app_user.user_id` |  |
| `patrol_count` | 순회점검횟수 | smallint |  |  |  | 카메라 전체를 한 바퀴 돌려 본 횟수 |
| `finding_count` | 특이사항건수 | smallint |  |  |  |  |
| `summary` | 내용 | varchar(500) |  |  |  |  |

### `surveillance.alert` — 감시알림

입장, 마감, 머신, 케이지, 카메라에서 올라온 확인 요청  
구분: transaction  
SF=1 예상 행수: 14,700

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `alert_id` | 알림ID | bigint |  | PK |  |  |
| `property_code` | 사업장코드 | char(3) |  | FK | `resort.property.property_code` |  |
| `business_date` | 영업일자 | date |  |  |  |  |
| `alert_at` | 발생일시 | timestamptz |  |  |  |  |
| `alert_type` | 알림구분 | varchar(2) |  |  |  | 01 출입제한자 입장 시도, 02 테이블 홀드 이상, 03 계수 차이, 04 머신 문열림, 05 고액 현금, 06 카메라 장애, 07 모니터링 발견, 08 티켓 이상 |
| `severity` | 중요도 | varchar(2) |  |  |  | 01 낮음, 02 보통, 03 높음 |
| `title` | 제목 | varchar(200) |  |  |  |  |
| `table_id` | 테이블ID | integer | Y | FK | `casino.gaming_table.table_id` |  |
| `machine_id` | 머신ID | integer | Y | FK | `casino.gaming_machine.machine_id` |  |
| `camera_id` | 카메라ID | integer | Y | FK | `surveillance.camera.camera_id` |  |
| `customer_id` | 고객ID | bigint | Y | FK | `customer.customer.customer_id` |  |
| `source_id` | 발생원천ID | bigint | Y |  |  |  |
| `alert_status` | 처리상태 | varchar(2) |  |  |  | 01 미확인, 02 확인중, 03 사건 전환, 04 이상 없음 기본값 '01' |
| `handled_by` | 처리자 | varchar(30) | Y | FK | `common.app_user.user_id` |  |
| `handled_at` | 처리일시 | timestamptz | Y |  |  |  |
| `handle_note` | 처리내용 | varchar(500) | Y |  |  |  |

참조하는 테이블: `surveillance.incident.alert_id`

### `surveillance.incident` — 사건

영업장에서 일어난 사건과 조사 결과  
구분: transaction  
SF=1 예상 행수: 1,270

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `incident_id` | 사건ID | bigint |  | PK |  |  |
| `incident_no` | 사건번호 | varchar(20) |  | UQ |  |  |
| `property_code` | 사업장코드 | char(3) |  | FK | `resort.property.property_code` |  |
| `business_date` | 영업일자 | date |  |  |  |  |
| `occurred_at` | 발생일시 | timestamptz |  |  |  |  |
| `incident_type` | 사건구분 | varchar(2) |  |  |  | 01 부정행위 의심, 02 칩스 분실·절도, 03 딜러 착오 지급, 04 고객 분쟁, 05 응급환자, 06 소란, 07 출입제한자, 08 직원 비위 의심, 09 시설·안전 |
| `severity` | 중요도 | varchar(2) |  |  |  | 01 낮음, 02 보통, 03 높음 |
| `alert_id` | 알림ID | bigint | Y | FK | `surveillance.alert.alert_id` |  |
| `table_id` | 테이블ID | integer | Y | FK | `casino.gaming_table.table_id` |  |
| `machine_id` | 머신ID | integer | Y | FK | `casino.gaming_machine.machine_id` |  |
| `customer_id` | 고객ID | bigint | Y | FK | `customer.customer.customer_id` |  |
| `employee_id` | 직원ID | bigint | Y | FK | `hr.employee.employee_id` |  |
| `loss_amount` | 손실금액 | numeric(15,0) |  |  |  | 기본값 0 |
| `recovered_amount` | 회수금액 | numeric(15,0) |  |  |  | 기본값 0 |
| `summary` | 내용 | varchar(1000) |  |  |  |  |
| `incident_status` | 사건상태 | varchar(2) |  |  |  | 01 접수, 02 조사중, 03 종결 기본값 '01' |
| `assigned_to` | 조사담당 | varchar(30) | Y | FK | `common.app_user.user_id` |  |
| `police_reported_yn` | 수사기관신고여부 | char(1) |  |  |  | 기본값 'N' |
| `closed_at` | 종결일시 | timestamptz | Y |  |  |  |
| `conclusion` | 조사결과 | varchar(1000) | Y |  |  |  |

참조하는 테이블: `surveillance.incident_action.incident_id`, `surveillance.evidence.incident_id`

### `surveillance.incident_action` — 사건조치

사건별 조치 이력  
구분: history  
SF=1 예상 행수: 5,120

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `action_id` | 조치ID | bigint |  | PK |  |  |
| `incident_id` | 사건ID | bigint |  | FK | `surveillance.incident.incident_id` |  |
| `action_at` | 조치일시 | timestamptz |  |  |  |  |
| `action_type` | 조치구분 | varchar(2) |  |  |  | 01 접수, 02 영상 확인, 03 현장 확인, 04 영상 보존, 05 신고, 06 종결 |
| `note` | 내용 | varchar(500) |  |  |  |  |
| `acted_by` | 조치자 | varchar(30) |  | FK | `common.app_user.user_id` |  |

### `surveillance.evidence` — 보존영상

사건 때문에 보관기간이 지나도 남겨 두는 영상 구간  
구분: transaction  
SF=1 예상 행수: 1,260

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `evidence_id` | 보존영상ID | bigint |  | PK |  |  |
| `incident_id` | 사건ID | bigint |  | FK | `surveillance.incident.incident_id` |  |
| `camera_id` | 카메라ID | integer |  | FK | `surveillance.camera.camera_id` |  |
| `business_date` | 녹화영업일 | date |  |  |  |  |
| `clip_from` | 구간시작 | timestamptz |  |  |  |  |
| `clip_to` | 구간종료 | timestamptz |  |  |  |  |
| `file_name` | 파일명 | varchar(200) |  |  |  |  |
| `file_hash` | 파일해시 | char(64) |  |  |  | SHA-256. 보존한 뒤 바뀌지 않았는지 확인한다 |
| `hold_until` | 보존기한 | date |  |  |  |  |
| `evidence_status` | 보존상태 | varchar(2) |  |  |  | 01 보존, 02 파기 기본값 '01' |
| `stored_by` | 보존처리자 | varchar(30) |  | FK | `common.app_user.user_id` |  |
| `stored_at` | 보존일시 | timestamptz |  |  |  |  |

### `surveillance.footage_request` — 영상열람신청

영상 열람·반출 신청과 처리. 정보주체의 열람 요구에는 10일 안에 답한다(개인정보 보호법 제35조)  
구분: transaction  
SF=1 예상 행수: 225

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `request_id` | 신청ID | bigint |  | PK |  |  |
| `request_no` | 신청번호 | varchar(20) |  | UQ |  |  |
| `property_code` | 사업장코드 | char(3) |  | FK | `resort.property.property_code` |  |
| `requester_type` | 신청자구분 | varchar(2) |  |  |  | 01 정보주체 본인, 02 수사기관, 03 감독기관, 04 내부 감사 |
| `requester_name` | 신청자 | varchar(100) |  |  |  |  |
| `purpose` | 목적 | varchar(500) |  |  |  |  |
| `document_no` | 근거문서번호 | varchar(50) | Y |  |  | 수사기관과 감독기관은 공문 번호 |
| `received_date` | 접수일 | date |  |  |  |  |
| `due_date` | 처리기한 | date |  |  |  |  |
| `camera_id` | 카메라ID | integer |  | FK | `surveillance.camera.camera_id` |  |
| `footage_from` | 영상시작 | timestamptz |  |  |  |  |
| `footage_to` | 영상종료 | timestamptz |  |  |  |  |
| `masking_yn` | 비식별처리여부 | char(1) |  |  |  | 다른 사람의 얼굴을 가렸는지 기본값 'Y' |
| `request_status` | 신청상태 | varchar(2) |  |  |  | 01 접수, 02 제공, 03 거절 기본값 '01' |
| `provided_type` | 제공방법 | varchar(2) | Y |  |  | 01 열람, 02 사본 |
| `decided_by` | 처리자 | varchar(30) | Y | FK | `common.app_user.user_id` |  |
| `decided_at` | 처리일시 | timestamptz | Y |  |  |  |
| `decision_reason` | 처리사유 | varchar(500) | Y |  |  |  |

## integration (외부연동)

### `integration.partner` — 연동기관

연동하는 외부 기관과 설비  
구분: reference  
SF=1 예상 행수: 7

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `partner_code` | 기관코드 | varchar(10) |  | PK |  |  |
| `partner_name` | 기관명 | varchar(100) |  |  |  |  |
| `partner_type` | 기관구분 | varchar(2) |  |  |  | 01 공공기관, 02 카지노 설비, 03 금융, 04 판매채널 |
| `owner_dept` | 담당부서 | varchar(50) |  |  |  |  |
| `description` | 설명 | varchar(500) | Y |  |  |  |

참조하는 테이블: `integration.interface.partner_code`

### `integration.interface` — 연동정의

연동 종류별 방향, 주기, 재시도 정책  
구분: reference  
SF=1 예상 행수: 10

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `interface_code` | 연동코드 | varchar(20) |  | PK |  |  |
| `partner_code` | 기관코드 | varchar(10) |  | FK | `integration.partner.partner_code` |  |
| `interface_name` | 연동명 | varchar(100) |  |  |  |  |
| `direction` | 방향 | varchar(2) |  |  |  | 01 송신, 02 수신 |
| `trigger_type` | 주기 | varchar(2) |  |  |  | 01 실시간, 02 하루 한 번, 03 한 달에 한 번 |
| `legal_basis` | 근거 | varchar(200) | Y |  |  |  |
| `endpoint_path` | 주소경로 | varchar(100) |  |  |  |  |
| `timeout_ms` | 응답제한시간 | integer |  |  |  |  |
| `max_attempts` | 최대시도횟수 | smallint |  |  |  |  |
| `retry_minutes` | 재시도간격 | smallint |  |  |  |  |
| `interface_status` | 사용상태 | varchar(2) |  |  |  | 01 사용, 02 중지 기본값 '01' |

참조하는 테이블: `integration.message.interface_code`(논리)

### `integration.message` — 연동전문

주고받은 전문. 같은 열쇠의 전문은 한 번만 만든다  
구분: transaction  
SF=1 예상 행수: 412,000  
파티션: RANGE(created_at) 월별 2025-01-01 ~ 2027-04-01 + DEFAULT

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `message_id` | 전문ID | bigint |  | PK |  |  |
| `created_at` | 생성일시 | timestamptz |  | PK |  | 기본값 now() |
| `business_date` | 영업일자 | date |  |  |  |  |
| `interface_code` | 연동코드 | varchar(20) |  |  | `integration.interface.interface_code (논리)` |  |
| `property_code` | 사업장코드 | char(3) | Y |  | `resort.property.property_code (논리)` |  |
| `message_key` | 전문열쇠 | varchar(80) |  |  |  | 보고번호처럼 업무에서 정한 고유 번호 |
| `payload` | 내용 | jsonb |  |  |  |  |
| `message_status` | 전문상태 | varchar(2) |  |  |  | 01 대기, 02 성공, 03 재시도 대기, 04 중단 기본값 '01' |
| `attempt_count` | 시도횟수 | smallint |  |  |  | 기본값 0 |
| `next_attempt_at` | 다음시도일시 | timestamptz | Y |  |  |  |
| `completed_at` | 완료일시 | timestamptz | Y |  |  |  |
| `response_code` | 응답코드 | varchar(10) | Y |  |  |  |
| `response_message` | 응답내용 | varchar(300) | Y |  |  |  |
| `receipt_no` | 접수번호 | varchar(30) | Y |  |  |  |
| `source_type` | 발생원천 | varchar(20) | Y |  |  | CTR, STR, REPORT, CARD, METER, FX, OTA |
| `source_id` | 발생원천ID | bigint | Y |  |  |  |

참조하는 테이블: `integration.message_attempt.message_id`(논리)

### `integration.message_attempt` — 연동시도이력

전문을 보낼 때마다 남기는 결과  
구분: history  
SF=1 예상 행수: 433,000  
파티션: RANGE(attempted_at) 월별 2025-01-01 ~ 2027-04-01 + DEFAULT

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `attempt_id` | 시도ID | bigint |  | PK |  |  |
| `attempted_at` | 시도일시 | timestamptz |  | PK |  |  |
| `message_id` | 전문ID | bigint |  |  | `integration.message.message_id (논리)` |  |
| `attempt_no` | 시도순번 | smallint |  |  |  |  |
| `elapsed_ms` | 응답시간 | integer |  |  |  |  |
| `result_code` | 결과코드 | varchar(10) |  |  |  |  |
| `result_message` | 결과내용 | varchar(300) | Y |  |  |  |

### `integration.machine_event` — 머신이벤트

머신 관제 게이트웨이가 보낸 상태 변화. 코드는 SAS 예외 코드를 따른다  
구분: history  
SF=1 예상 행수: 1,060,000  
파티션: RANGE(event_at) 월별 2025-01-01 ~ 2027-04-01 + DEFAULT

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `event_id` | 이벤트ID | bigint |  | PK |  |  |
| `event_at` | 발생일시 | timestamptz |  | PK |  |  |
| `business_date` | 영업일자 | date |  |  |  |  |
| `property_code` | 사업장코드 | char(3) |  |  | `resort.property.property_code (논리)` |  |
| `machine_id` | 머신ID | integer |  |  | `casino.gaming_machine.machine_id (논리)` |  |
| `event_code` | 이벤트코드 | char(2) |  |  |  | 11 문 열림, 12 문 닫힘, 17 전원 켜짐, 18 전원 꺼짐, 1B 현금함 분리, 1C 현금함 장착, 27 현금함 가득 참, 28 지폐 걸림, 60 프린터 통신 오류, 61 용지 없음 |
| `work_order_no` | 작업번호 | varchar(20) | Y |  |  | 예정된 작업이면 적힌다. 문 열림에 작업번호가 없으면 서베일런스에 알린다 |

### `integration.card_settlement` — 카드매입정산

호텔 카드 결제의 매입 요청과 입금 확인  
구분: transaction  
SF=1 예상 행수: 2,900

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `settlement_id` | 정산ID | bigint |  | PK |  |  |
| `property_code` | 사업장코드 | char(3) |  | FK | `resort.property.property_code` |  |
| `business_date` | 영업일자 | date |  |  |  |  |
| `approval_count` | 승인건수 | integer |  |  |  |  |
| `approval_amount` | 승인금액 | numeric(15,0) |  |  |  |  |
| `fee_amount` | 수수료 | numeric(15,0) |  |  |  |  |
| `deposit_due_date` | 입금예정일 | date |  |  |  |  |
| `deposit_amount` | 입금액 | numeric(15,0) | Y |  |  |  |
| `deposit_date` | 입금일 | date | Y |  |  |  |
| `settlement_status` | 정산상태 | varchar(2) |  |  |  | 01 매입 요청, 02 입금 완료, 03 금액 차이 기본값 '01' |

## accounting (회계)

### `accounting.gl_account` — 계정과목

총계정원장 계정과목  
구분: reference  
SF=1 예상 행수: 30

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `account_code` | 계정코드 | varchar(10) |  | PK |  |  |
| `account_name` | 계정과목명 | varchar(100) |  |  |  |  |
| `account_type` | 계정구분 | varchar(2) |  |  |  | 01 자산, 02 부채, 03 자본, 04 수익, 05 비용 |
| `use_yn` | 사용여부 | char(1) |  |  |  | 기본값 'Y' |

참조하는 테이블: `accounting.journal_entry.account_code`(논리)

### `accounting.journal_entry` — 회계분개

영업일 마감이 만드는 전표. 전표번호마다 차변과 대변의 합이 같다  
구분: transaction  
SF=1 예상 행수: 96,400  
파티션: RANGE(entry_date) 월별 2025-01-01 ~ 2027-04-01 + DEFAULT

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `entry_id` | 분개ID | bigint |  | PK |  |  |
| `entry_date` | 전표일자 | date |  | PK |  |  |
| `journal_no` | 전표번호 | varchar(30) |  |  |  |  |
| `line_no` | 줄번호 | smallint |  |  |  |  |
| `property_code` | 사업장코드 | char(3) |  |  | `resort.property.property_code (논리)` |  |
| `account_code` | 계정코드 | varchar(10) |  |  | `accounting.gl_account.account_code (논리)` |  |
| `debit_amount` | 차변금액 | numeric(18,0) |  |  |  | 기본값 0 |
| `credit_amount` | 대변금액 | numeric(18,0) |  |  |  | 기본값 0 |
| `source_type` | 발생업무 | varchar(20) |  |  |  | CASINO, MACHINE, CAGE, HOTEL, FACILITY, LEVY, PAYROLL |
| `description` | 적요 | varchar(200) |  |  |  |  |
| `posted_at` | 전기일시 | timestamptz |  |  |  | 기본값 now() |

## dw (데이터웨어하우스)

### `dw.dim_date` — 날짜차원

날짜 속성  
구분: reference  
SF=1 예상 행수: 1,100

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `date_key` | 날짜 | date |  | PK |  |  |
| `year_no` | 연도 | smallint |  |  |  |  |
| `quarter_no` | 분기 | smallint |  |  |  |  |
| `month_start` | 월 | date |  |  |  | 그 달의 1일 |
| `weekday_name` | 요일 | varchar(3) |  |  |  |  |
| `holiday_yn` | 공휴일여부 | char(1) |  |  |  |  |
| `season_name` | 시즌 | varchar(20) |  |  |  |  |

### `dw.dim_property` — 사업장차원

사업장과 법인 속성  
구분: reference  
SF=1 예상 행수: 4

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `property_code` | 사업장코드 | char(3) |  | PK |  |  |
| `property_name` | 사업장명 | varchar(100) |  |  |  |  |
| `short_name` | 약칭 | varchar(20) |  |  |  |  |
| `company_name` | 법인명 | varchar(100) |  |  |  |  |
| `type_name` | 사업장구분명 | varchar(20) |  |  |  |  |
| `sort_order` | 정렬순서 | smallint |  |  |  |  |

### `dw.dim_game` — 게임차원

게임 속성  
구분: reference  
SF=1 예상 행수: 8

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `game_code` | 게임코드 | varchar(4) |  | PK |  |  |
| `game_name` | 게임명 | varchar(30) |  |  |  |  |
| `class_name` | 게임구분명 | varchar(20) |  |  |  |  |
| `expected_hold` | 기준홀드율 | numeric(5,3) |  |  |  |  |

### `dw.fact_casino_day` — 카지노일별사실

날짜·사업장·게임별 드롭, 매출, 이론매출  
구분: transaction  
SF=1 예상 행수: 23,200

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `date_key` | 날짜 | date |  | PK |  |  |
| `property_code` | 사업장코드 | char(3) |  | PK |  |  |
| `game_code` | 게임코드 | varchar(4) |  | PK |  |  |
| `unit_count` | 가동기구수 | integer |  |  |  |  |
| `drop_amount` | 드롭 | numeric(15,0) |  |  |  |  |
| `win_amount` | 매출 | numeric(15,0) |  |  |  |  |
| `theo_win` | 이론매출 | numeric(15,0) |  |  |  |  |
| `turnover` | 총베팅액 | numeric(15,0) |  |  |  |  |
| `session_count` | 게임기록수 | integer |  |  |  |  |

### `dw.fact_visit_day` — 입장일별사실

날짜·사업장·국적·등급별 입장과 소비  
구분: transaction  
SF=1 예상 행수: 135,000

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `date_key` | 날짜 | date |  | PK |  |  |
| `property_code` | 사업장코드 | char(3) |  | PK |  |  |
| `nationality_code` | 국적코드 | char(3) |  | PK |  |  |
| `tier_code` | 등급코드 | varchar(2) |  | PK |  |  |
| `visit_count` | 입장수 | integer |  |  |  |  |
| `drop_amount` | 드롭 | numeric(15,0) |  |  |  |  |
| `win_amount` | 매출 | numeric(15,0) |  |  |  |  |

### `dw.fact_revenue_day` — 매출일별사실

날짜·사업장·부문별 매출  
구분: transaction  
SF=1 예상 행수: 11,600

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `date_key` | 날짜 | date |  | PK |  |  |
| `property_code` | 사업장코드 | char(3) |  | PK |  |  |
| `revenue_type` | 매출부문 | varchar(2) |  | PK |  | 01 테이블, 02 머신, 03 객실, 04 식음, 05 기타 부대시설 |
| `gross_amount` | 총매출 | numeric(15,0) |  |  |  |  |
| `comp_amount` | 콤프금액 | numeric(15,0) |  |  |  | 기본값 0 |

### `dw.fact_labor_month` — 인건비월별사실

월·사업장·부문별 인원, 근로시간, 인건비  
구분: transaction  
SF=1 예상 행수: 253

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `month_key` | 월 | date |  | PK |  |  |
| `property_code` | 사업장코드 | char(3) |  | PK |  |  |
| `segment_code` | 원가부문 | varchar(2) |  | PK |  |  |
| `head_count` | 인원 | integer |  |  |  |  |
| `worked_hours` | 근로시간 | numeric(12,1) |  |  |  |  |
| `overtime_hours` | 연장시간 | numeric(12,1) |  |  |  |  |
| `labor_cost` | 인건비 | numeric(15,0) |  |  |  |  |

### `dw.customer_value` — 고객가치

달마다 만드는 고객별 최근성·빈도·금액 점수  
구분: transaction  
SF=1 예상 행수: 2,740,000

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `snapshot_month` | 기준월 | date |  | PK |  |  |
| `customer_id` | 고객ID | bigint |  | PK |  |  |
| `visit_count` | 12개월방문수 | integer |  |  |  |  |
| `last_visit_date` | 최근방문일 | date |  |  |  |  |
| `theo_win` | 12개월이론매출 | numeric(15,0) |  |  |  |  |
| `actual_win` | 12개월매출 | numeric(15,0) |  |  |  |  |
| `comp_amount` | 12개월콤프 | numeric(15,0) |  |  |  |  |
| `segment_code` | 고객군 | varchar(2) |  |  |  | 01 핵심, 02 성장, 03 일반, 04 이탈 위험, 05 휴면 |

### `dw.dq_result` — 데이터품질결과

영업일마다 돌리는 데이터 품질 점검 결과  
구분: history  
SF=1 예상 행수: 720

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `check_date` | 점검일 | date |  | PK |  |  |
| `check_code` | 점검코드 | varchar(10) |  | PK |  |  |
| `check_name` | 점검항목 | varchar(200) |  |  |  |  |
| `error_count` | 오류건수 | integer |  |  |  |  |
| `checked_at` | 점검일시 | timestamptz |  |  |  | 기본값 now() |

## audit (감사/보안)

### `audit.audit_log` — 감사로그

누가 언제 무엇을 바꿨는지. 고치거나 지울 수 없다  
구분: history  
SF=1 예상 행수: 563,000  
파티션: RANGE(logged_at) 월별 2025-01-01 ~ 2027-04-01 + DEFAULT

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `audit_id` | 감사로그ID | bigint |  | PK |  |  |
| `logged_at` | 기록일시 | timestamptz |  | PK |  |  |
| `user_id` | 사용자ID | varchar(30) |  |  | `common.app_user.user_id (논리)` |  |
| `action_type` | 행위구분 | varchar(10) |  |  |  | LOGIN, LOGOUT, INSERT, UPDATE, DELETE, APPROVE, EXPORT |
| `target_schema` | 대상스키마 | varchar(30) | Y |  |  |  |
| `target_table` | 대상테이블 | varchar(63) | Y |  |  |  |
| `target_key` | 대상키 | varchar(100) | Y |  |  |  |
| `customer_id` | 고객ID | bigint | Y |  | `customer.customer.customer_id (논리)` |  |
| `client_ip` | 접속IP | inet | Y |  |  |  |
| `app_name` | 프로그램명 | varchar(50) | Y |  |  |  |
| `before_data` | 변경전 | jsonb | Y |  |  |  |
| `after_data` | 변경후 | jsonb | Y |  |  |  |
| `result_code` | 결과 | varchar(2) |  |  |  | 01 성공, 02 실패 기본값 '01' |

### `audit.personal_data_access_log` — 개인정보접근기록

직원이 고객 정보를 볼 때마다 남기는 기록  
구분: history  
SF=1 예상 행수: 1,080,000  
파티션: RANGE(accessed_at) 월별 2025-01-01 ~ 2027-04-01 + DEFAULT

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `access_id` | 접근기록ID | bigint |  | PK |  |  |
| `accessed_at` | 접근일시 | timestamptz |  | PK |  |  |
| `user_id` | 사용자ID | varchar(30) |  |  | `common.app_user.user_id (논리)` |  |
| `customer_id` | 고객ID | bigint | Y |  | `customer.customer.customer_id (논리)` | 영상 열람처럼 고객을 특정할 수 없으면 비운다 |
| `access_type` | 접근유형 | varchar(2) |  |  |  | 01 조회, 02 신분증 번호 열람, 03 다운로드, 04 영상 열람 |
| `purpose_code` | 접근목적 | varchar(2) |  |  |  | 01 입장 확인, 02 거래 처리, 03 투숙 업무, 04 준법 업무, 05 감시·사건, 06 고객 응대 |
| `menu_code` | 화면 | varchar(30) | Y |  |  |  |
| `client_ip` | 접속IP | inet | Y |  |  |  |
| `record_count` | 조회건수 | integer |  |  |  | 기본값 1 |

## digital (디지털채널)

### `digital.online_account` — 온라인회원

고객 사이트 로그인 계정  
구분: master  
SF=1 예상 행수: 138,000

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `account_id` | 계정ID | bigint |  | PK |  |  |
| `customer_id` | 고객ID | bigint |  | UQ,FK | `customer.customer.customer_id` |  |
| `login_id` | 로그인ID | varchar(50) |  | UQ |  |  |
| `password_hash` | 비밀번호해시 | varchar(200) | Y |  |  | Argon2id PHC 문자열. 생성된 계정은 비어 있어 체험 로그인만 된다 |
| `account_status` | 계정상태 | varchar(2) |  |  |  | 01 정상, 02 잠김, 03 탈퇴 기본값 '01' |
| `login_fail_count` | 연속로그인실패횟수 | smallint |  |  |  | 기본값 0 |
| `locked_until` | 잠금해제일시 | timestamptz | Y |  |  |  |
| `last_login_at` | 최종로그인일시 | timestamptz | Y |  |  |  |
| `joined_at` | 가입일시 | timestamptz |  |  |  |  |

참조하는 테이블: `digital.web_session.account_id`, `digital.login_history.account_id`(논리)

### `digital.web_session` — 웹세션

로그인 세션. 토큰은 해시만 저장한다  
구분: transaction  
SF=1 예상 행수: 0

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `token_hash` | 토큰해시 | char(64) |  | PK |  |  |
| `user_type` | 사용자구분 | varchar(2) |  |  |  | 01 고객, 02 직원 |
| `account_id` | 계정ID | bigint | Y | FK | `digital.online_account.account_id` |  |
| `user_id` | 직원사용자ID | varchar(30) | Y | FK | `common.app_user.user_id` |  |
| `created_at` | 생성일시 | timestamptz |  |  |  | 기본값 now() |
| `last_seen_at` | 최근접속일시 | timestamptz |  |  |  | 기본값 now() |
| `expires_at` | 만료일시 | timestamptz |  |  |  |  |
| `client_ip` | 접속IP | inet | Y |  |  |  |

### `digital.login_history` — 로그인이력

고객 사이트 로그인 시도  
구분: history  
SF=1 예상 행수: 1,330,000  
파티션: RANGE(attempted_at) 월별 2025-01-01 ~ 2027-04-01 + DEFAULT

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `login_history_id` | 로그인이력ID | bigint |  | PK |  |  |
| `attempted_at` | 시도일시 | timestamptz |  | PK |  |  |
| `account_id` | 계정ID | bigint |  |  | `digital.online_account.account_id (논리)` |  |
| `access_channel` | 접속채널 | varchar(2) |  |  |  | 01 PC웹, 02 모바일웹 |
| `client_ip` | 접속IP | inet | Y |  |  |  |
| `success_yn` | 성공여부 | char(1) |  |  |  |  |

### `digital.notice` — 공지사항

고객 사이트 공지  
구분: reference  
SF=1 예상 행수: 7

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `notice_id` | 공지ID | integer |  | PK |  |  |
| `title` | 제목 | varchar(200) |  |  |  |  |
| `body` | 내용 | varchar(4000) |  |  |  |  |
| `published_date` | 게시일 | date |  |  |  |  |
| `pinned_yn` | 상단고정여부 | char(1) |  |  |  | 기본값 'N' |

### `digital.faq` — 자주묻는질문

고객 사이트 FAQ  
구분: reference  
SF=1 예상 행수: 12

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `faq_id` | FAQ ID | integer |  | PK |  |  |
| `faq_category` | 분류 | varchar(2) |  |  |  | 01 객실 예약, 02 멤버십, 03 카지노 이용, 04 개인정보 |
| `question` | 질문 | varchar(300) |  |  |  |  |
| `answer` | 답변 | varchar(2000) |  |  |  |  |
| `sort_order` | 정렬순서 | integer |  |  |  |  |

### `digital.inquiry` — 1:1문의

고객 문의와 답변  
구분: transaction  
SF=1 예상 행수: 9,000

| 컬럼 | 한글명 | 타입 | NULL | 키 | 참조 | 설명 |
|---|---|---|---|---|---|---|
| `inquiry_id` | 문의ID | bigint |  | PK |  |  |
| `customer_id` | 고객ID | bigint |  | FK | `customer.customer.customer_id` |  |
| `inquiry_category` | 분류 | varchar(2) |  |  |  | 01 객실 예약, 02 멤버십, 03 카지노 이용, 04 개인정보 |
| `title` | 제목 | varchar(200) |  |  |  |  |
| `body` | 내용 | varchar(2000) |  |  |  |  |
| `asked_at` | 문의일시 | timestamptz |  |  |  |  |
| `inquiry_status` | 문의상태 | varchar(2) |  |  |  | 01 답변 대기, 02 답변 완료 기본값 '01' |
| `answer` | 답변 | varchar(2000) | Y |  |  |  |
| `answered_at` | 답변일시 | timestamptz | Y |  |  |  |
| `answered_by` | 답변자 | varchar(30) | Y | FK | `common.app_user.user_id` |  |

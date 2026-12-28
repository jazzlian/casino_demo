# 06 화면·API설계서

## 1. 화면

| 시스템 | 탭 | 내용 | 처리 기능(역할) |
|---|---|---|---|
| IR | 경영현황 | 매출·점유율, 월별 추이, 확인할 일, 사업장 비교 | |
| CMS | 영업현황 | 드롭, 매출, 홀드율, 국적별 입장, 거절 사유 | |
| | 입장·출납 | 최근 입장과 거래 | 입장 판정, 출납, 고객확인(casino) |
| | 테이블 마감 | 카운트 차이, 테이블별 마감 | |
| | 머신 배당률 | 이론·실제 비교, 통보 대상 | |
| | 고객·크레딧 | 게임평가, 미상환 크레딧, 모집인 정산 | |
| TITO | 현황·대사 | 발행·회수·미사용 잔액, 미터 대사 | |
| | 발행·회수 | 티켓 이력 조회 | 발행, 지급, 무효(casino) |
| PMS | 현황 | 점유율, ADR, RevPAR, 채널 | |
| | 도착·출발 | 오늘 도착, 투숙 고객 | 체크인, 체크아웃(hotel) |
| | 객실 | 층별 객실 상태 | 청소 완료(hotel) |
| | 예약 등록 | 객실타입과 오늘 단가 | 예약(hotel) |
| HR | 인력·급여, 근로시간·임금, 교육 | 인원, 급여, 52시간, 최저임금, 이수율 | |
| 단가 | 단가표, 변경요청·승인, 발주단가 점검, 메뉴 원가 | | 요청(prcstaff), 승인(prcmgr, exec) |
| 준법 | 거래 보고 | 의심거래, 고액현금거래 | 판단, 보고, 탐지 실행(aml) |
| | 고객확인 | 재확인 기한 | 고객확인, 여권번호 열람(aml) |
| | 기금·세금 | 영업장별 산출, 개정안 영향 | |
| | 법령 규칙 | 검사 유효기간, 법령 대응표 | |
| DW | 경영분석, 정합성·적재 | 국적·등급 분석, 비용, 검증 결과 | 재적재(admin) |
| 감사 | 감사로그 | 위변조 검증, 기록, 사용자 | |

사업장과 기간은 화면 위에서 한 번 고르면 모든 탭에 적용된다. 처리 버튼은 권한이 있는 역할에만 보이고 서버에서도 다시 확인한다.

![경영현황](images/01_경영현황.png)
![입장·출납 처리](images/06_입장_출납_처리.png)
![호텔 객실](images/03_호텔_객실.png)
![준법 거래보고](images/04_준법_거래보고.png)
![기금·세금](images/05_준법_기금세금.png)

## 2. API

공통: 요청과 응답은 JSON, 인증은 세션 쿠키. 오류는 `{"code": "...", "error": "설명"}` 형식이다.

| 상태 | code | 뜻 |
|---|---|---|
| 400 | INVALID | 입력값 오류 |
| 401 | LOGIN | 로그인 필요 또는 실패 |
| 403 | FORBIDDEN | 권한 없음 |
| 409 | REJECTED | 업무 규칙에 따라 거절 |
| 409 | KYC_REQUIRED | 고객확인 필요 |
| 429 | LOCKED | 로그인 잠금 |

| 메서드 | 경로 | 역할 | 입력 |
|---|---|---|---|
| POST | /api/login | 전체 | login, password |
| POST | /api/logout | 전체 | |
| GET | /api/me | 전체 | |
| GET | /api/view/{이름} | 모듈 권한 | prop, from, to, q |
| GET | /api/levy | 준법 조회 | threshold(억원), rate(%) |
| POST | /api/cms/admission | casino | casino_id, doc_type, doc_no, nationality, birth_date, name_en, gender, casino_staff |
| POST | /api/cms/cage | casino | casino_id, customer_id, txn_type, pay_method, currency, amount |
| POST | /api/cmp/kyc | aml, casino | customer_id, risk_grade, fund_source |
| POST | /api/cmp/id-doc | aml | customer_id, reason |
| POST | /api/cmp/ctr-report | aml | id |
| POST | /api/cmp/str-decide | aml | id, report, note |
| POST | /api/cmp/scan | aml | |
| POST | /api/tito/issue | casino | machine_id, amount |
| POST | /api/tito/redeem | casino | casino_id, validation_no |
| POST | /api/tito/void | casino | casino_id, validation_no, reason |
| POST | /api/pms/reserve | hotel | room_type_id, customer_id, arrive_on, nights, guests, plan_code |
| POST | /api/pms/checkin | hotel | id(예약) |
| POST | /api/pms/checkout | hotel | id(투숙) |
| POST | /api/pms/clean | hotel | id(객실) |
| POST | /api/prc/request | prcstaff | item_id, supplier_id, new_price, apply_from, reason |
| POST | /api/prc/decide | prcmgr, exec | id, approve |
| POST | /api/dw/etl | admin | |

조회 이름은 `crates/server/src/views.rs`에 모두 등록되어 있다.

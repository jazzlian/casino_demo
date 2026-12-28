//! 복합리조트 데모 데이터베이스(casino)의 데이터모델 메타데이터.
//!
//! 이 크레이트 하나가 DDL(`sql/01·02·06·99`), 데이터 사전(`docs/data_dictionary.md`),
//! 논리·물리 ERD(`erd/`)의 공통 소스다. 테이블을 바꾸려면 [`tables`] 아래 파일을 고친 뒤
//! `casino gen all` 을 실행한다.

pub mod ddl;
pub mod dictionary;
pub mod dsl;
pub mod erd;
pub mod tables;

use dsl::{Schema, Table};

pub const SCHEMAS: [Schema; 16] = [
    schema("common", "공통", "공통코드, 국가·통화, 영업달력, 시스템 사용자, 영업일, 업무 기준값, 배치이력"),
    schema("resort", "복합리조트", "IR(복합리조트) 법인·사업장·부대업장, 인허가, 부대업장 매출, 경영목표"),
    schema("customer", "고객", "카지노와 호텔이 함께 쓰는 고객, 신분증, 동의, 멤버십·포인트·콤프, 출입제한"),
    schema("casino", "카지노운영", "CMS. 입장, 테이블·머신, 게임기록, 칩스전표, 계수, 테이블·머신·카지노 일마감, 마감 차이"),
    schema("cage", "케이지", "환전, 칩스 교환, 크레딧, 현금·칩스 시재 마감"),
    schema("tito", "티켓", "TITO. 머신 티켓의 발권과 회수, 무인 교환기"),
    schema("hotel", "호텔", "PMS. 객실·요금·예약·투숙·고객계정, 객실정비, 야간감사(영업일 마감)"),
    schema("pricing", "단가관리", "품목·공급사·단가계약, 단가변경 결재, 발주, 메뉴 원가"),
    schema("hr", "인사", "부서·직원, 근무기록, 휴가, 급여, 법정교육"),
    schema("compliance", "준법", "고객확인, 의심거래 탐지, CTR·STR, 검사, 기금·세금, 감독기관 보고"),
    schema("surveillance", "서베일런스", "카메라, 녹화 보관·파기, 모니터링, 감시 알림, 사건, 보존 영상, 영상 열람·반출"),
    schema("integration", "외부연동", "머신 관제, 금융정보분석원, 감독기관, 카드사, 환율, 온라인여행사 연동과 재시도"),
    schema("accounting", "회계", "계정과목, 영업일 마감이 만드는 회계분개"),
    schema("dw", "데이터웨어하우스", "DW. 차원과 일별 사실, 고객가치, 데이터 품질 점검"),
    schema("audit", "감사/보안", "시스템 감사로그, 개인정보 접근기록"),
    schema("digital", "디지털채널", "고객 사이트 회원·세션, 로그인 이력, 문의, 공지, FAQ"),
];

const fn schema(name: &'static str, kname: &'static str, desc: &'static str) -> Schema {
    Schema { name, kname, desc }
}

/// 자식 컬럼 → 부모 컬럼 참조
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relation {
    pub child: String,
    pub child_col: &'static str,
    pub parent: String,
    pub parent_col: &'static str,
    /// `true` = FK 제약, `false` = 논리 참조
    pub hard: bool,
}

/// 모델 전체. 생성기들이 이 값을 받아 산출물을 만든다.
pub struct Model {
    pub tables: Vec<Table>,
    pub relations: Vec<Relation>,
}

impl Model {
    pub fn load() -> Self {
        let tables = tables::all();
        let relations = tables
            .iter()
            .flat_map(|t| {
                t.cols.iter().filter_map(|c| {
                    let (parent, parent_col) = c.target()?.rsplit_once('.').expect("참조는 schema.table.column 형식");
                    Some(Relation { child: t.full(), child_col: c.name, parent: parent.to_string(), parent_col, hard: c.fk.is_some() })
                })
            })
            .collect();
        Model { tables, relations }
    }

    pub fn table(&self, full: &str) -> Option<&Table> {
        self.tables.iter().find(|t| t.full() == full)
    }

    pub fn in_schema<'a>(&'a self, schema: &'a str) -> impl Iterator<Item = &'a Table> + 'a {
        self.tables.iter().filter(move |t| t.schema == schema)
    }

    pub fn column_count(&self) -> usize {
        self.tables.iter().map(|t| t.cols.len()).sum()
    }
}

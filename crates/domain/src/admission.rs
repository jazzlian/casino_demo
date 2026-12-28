//! R-01~R-03 카지노 입장 판정 (관광진흥법 제28조 제1항 제4호·제8호, 제29조)
use chrono::{Datelike, NaiveDate};

pub struct Applicant<'a> {
    /// ISO 3166-1 alpha-3
    pub nationality: &'a str,
    /// 해외이주법상 해외이주자(영주권 서류로 확인된 경우)
    pub overseas_korean: bool,
    pub birth_date: NaiveDate,
    /// PASSPORT / PR_CARD / NONE
    pub doc_type: &'a str,
    pub excluded: bool,
    pub casino_staff: bool,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Deny {
    NoDocument,
    KoreanNational,
    Underage,
    Excluded,
    Staff,
}

impl Deny {
    pub fn code(self) -> &'static str {
        match self {
            Deny::NoDocument => "NO_DOC",
            Deny::KoreanNational => "KOREAN",
            Deny::Underage => "UNDERAGE",
            Deny::Excluded => "EXCLUDED",
            Deny::Staff => "STAFF",
        }
    }
    pub fn message(self) -> &'static str {
        match self {
            Deny::NoDocument => "신분 확인 서류가 없어 외국인 여부를 확인할 수 없습니다 (관광진흥법 제29조)",
            Deny::KoreanNational => "내국인은 입장할 수 없습니다. 해외이주자는 영주권 서류가 필요합니다 (관광진흥법 제28조 제1항 제4호)",
            Deny::Underage => "19세 미만은 입장할 수 없습니다 (관광진흥법 제28조 제1항 제8호)",
            Deny::Excluded => "출입제한자로 등록되어 있습니다",
            Deny::Staff => "카지노 종사원은 게임에 참여할 수 없습니다 (관광진흥법 제28조 제2항)",
        }
    }
}

/// 만 나이
pub fn age_on(birth: NaiveDate, on: NaiveDate) -> i32 {
    let mut age = on.year() - birth.year();
    if (on.month(), on.day()) < (birth.month(), birth.day()) {
        age -= 1;
    }
    age
}

pub fn check(a: &Applicant, on: NaiveDate) -> Result<(), Deny> {
    if a.doc_type == "NONE" {
        return Err(Deny::NoDocument);
    }
    if a.nationality == "KOR" && !(a.overseas_korean && a.doc_type == "PR_CARD") {
        return Err(Deny::KoreanNational);
    }
    if age_on(a.birth_date, on) < 19 {
        return Err(Deny::Underage);
    }
    if a.excluded {
        return Err(Deny::Excluded);
    }
    if a.casino_staff {
        return Err(Deny::Staff);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }
    fn who(nat: &'static str) -> Applicant<'static> {
        Applicant { nationality: nat, overseas_korean: false, birth_date: d(1990, 1, 1), doc_type: "PASSPORT", excluded: false, casino_staff: false }
    }

    #[test]
    fn foreigner_with_passport_is_allowed() {
        assert_eq!(check(&who("JPN"), d(2026, 12, 27)), Ok(()));
    }
    #[test]
    fn korean_national_is_denied_even_with_passport() {
        assert_eq!(check(&who("KOR"), d(2026, 12, 27)), Err(Deny::KoreanNational));
    }
    #[test]
    fn overseas_korean_needs_residence_document() {
        let mut a = who("KOR");
        a.overseas_korean = true;
        assert_eq!(check(&a, d(2026, 12, 27)), Err(Deny::KoreanNational));
        a.doc_type = "PR_CARD";
        assert_eq!(check(&a, d(2026, 12, 27)), Ok(()));
    }
    #[test]
    fn age_boundary_is_the_19th_birthday() {
        let mut a = who("CHN");
        a.birth_date = d(2007, 12, 28);
        assert_eq!(check(&a, d(2026, 12, 27)), Err(Deny::Underage));
        assert_eq!(check(&a, d(2026, 12, 28)), Ok(()));
    }
    #[test]
    fn missing_document_excluded_and_staff_are_denied() {
        let on = d(2026, 12, 27);
        assert_eq!(check(&Applicant { doc_type: "NONE", ..who("USA") }, on), Err(Deny::NoDocument));
        assert_eq!(check(&Applicant { excluded: true, ..who("USA") }, on), Err(Deny::Excluded));
        assert_eq!(check(&Applicant { casino_staff: true, ..who("USA") }, on), Err(Deny::Staff));
    }
}

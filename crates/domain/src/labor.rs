//! R-40~R-42 근로시간·임금 (근로기준법 제50조·제53조·제56조, 최저임금법)
use chrono::{Datelike, NaiveDate};

pub const WEEK_LIMIT_MINUTES: i32 = 52 * 60;
pub const MONTHLY_HOURS: i64 = 209;

pub fn minimum_wage(on: NaiveDate) -> i64 {
    if on.year() >= 2027 { 10_700 } else { 10_320 }
}
pub fn hourly(base: i64) -> i64 {
    base / MONTHLY_HOURS
}
/// 연장근로 1.5배
pub fn overtime_pay(base: i64, minutes: i64) -> i64 {
    base * minutes * 3 / (MONTHLY_HOURS * 60 * 2)
}
/// 야간근로 가산 0.5배
pub fn night_pay(base: i64, minutes: i64) -> i64 {
    base * minutes / (MONTHLY_HOURS * 60 * 2)
}
pub fn week_limit_exceeded(minutes: i32) -> bool {
    minutes > WEEK_LIMIT_MINUTES
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pay_multipliers() {
        let base = 10_000 * 209;
        assert_eq!(overtime_pay(base, 120), 30_000);
        assert_eq!(night_pay(base, 120), 10_000);
    }
    #[test]
    fn minimum_wage_by_year() {
        assert_eq!(minimum_wage(NaiveDate::from_ymd_opt(2026, 12, 31).unwrap()), 10_320);
        assert_eq!(minimum_wage(NaiveDate::from_ymd_opt(2027, 1, 1).unwrap()), 10_700);
        assert_eq!(minimum_wage(NaiveDate::from_ymd_opt(2026, 1, 1).unwrap()) * MONTHLY_HOURS, 2_156_880);
    }
    #[test]
    fn week_limit() {
        assert!(!week_limit_exceeded(3120));
        assert!(week_limit_exceeded(3121));
    }
}

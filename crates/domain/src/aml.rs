//! R-10~R-13 자금세탁방지 (특정금융정보법 제4조, 제4조의2, 제5조의2)
use chrono::{Duration, NaiveDate};

/// 칩스 거래 고객확인 기준금액
pub const KYC_CHIP_KRW: i64 = 3_000_000;
/// 외화표시 거래 고객확인 기준금액(미화 상당액)
pub const KYC_FX_USD: i64 = 10_000;
/// 고액현금거래보고 기준: 동일인·1거래일, 지급과 영수를 각각 합산
pub const CTR_KRW: i64 = 10_000_000;
pub const CTR_DUE_DAYS: i64 = 30;

pub fn kyc_required_chip(krw: i64) -> bool {
    krw >= KYC_CHIP_KRW
}
/// 외화금액을 매매기준율로 미화 환산해 판단한다. 매입·매도율을 쓰면 기준이 스프레드만큼 어긋난다.
pub fn kyc_required_fx(fcy: i64, base_rate: f64, usd_base_rate: f64) -> bool {
    // 부동소수 오차로 정확히 1만달러인 거래를 놓치지 않도록 센트 미만은 반올림한다
    (fcy as f64 * base_rate / usd_base_rate * 100.0).round() >= (KYC_FX_USD * 100) as f64
}
/// 현금 영수(cash_in)와 지급(cash_out)은 서로 더하지 않고 각각 판단한다
pub fn ctr_required(cash_in: i64, cash_out: i64) -> bool {
    cash_in >= CTR_KRW || cash_out >= CTR_KRW
}
pub fn ctr_due(biz_date: NaiveDate) -> NaiveDate {
    biz_date + Duration::days(CTR_DUE_DAYS)
}
/// 재확인 주기(자체 정책): 고위험 1년, 중위험 2년, 저위험 3년
pub fn next_kyc_due(risk: &str, on: NaiveDate) -> NaiveDate {
    let days = match risk {
        "HIGH" => 365,
        "MID" => 730,
        _ => 1095,
    };
    on + Duration::days(days)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn kyc_threshold_is_inclusive() {
        assert!(!kyc_required_chip(2_999_999));
        assert!(kyc_required_chip(3_000_000));
        assert!(kyc_required_fx(10_000, 1_387.35, 1_387.35));
        assert!(!kyc_required_fx(9_999, 1_387.35, 1_387.35));
        assert!(kyc_required_fx(1_500_000, 9.34, 1_400.0)); // 엔화 150만엔 = 10,007달러
    }
    #[test]
    fn ctr_judges_in_and_out_separately() {
        assert!(!ctr_required(9_000_000, 9_000_000));
        assert!(ctr_required(10_000_000, 0));
        assert!(ctr_required(0, 10_000_000));
    }
}

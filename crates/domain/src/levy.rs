//! R-30~R-32 관광진흥개발기금(관광진흥법 시행령 제30조)·개별소비세(개별소비세법 제1조 제5항)
//! 두 부담금 모두 영업장별 연간 총매출액에 누진 적용한다.

#[derive(Debug, Clone, Copy)]
pub struct Bracket {
    /// 이 금액을 초과하는 부분에 적용
    pub lower: i64,
    /// 만분율(10% = 1000)
    pub rate_bp: i64,
}

const EOK: i64 = 100_000_000;

pub const FUND: [Bracket; 3] = [
    Bracket { lower: 0, rate_bp: 100 },
    Bracket { lower: 10 * EOK, rate_bp: 500 },
    Bracket { lower: 100 * EOK, rate_bp: 1000 },
];
pub const EXCISE: [Bracket; 3] = [
    Bracket { lower: 0, rate_bp: 0 },
    Bracket { lower: 500 * EOK, rate_bp: 200 },
    Bracket { lower: 1000 * EOK, rate_bp: 400 },
];

/// 구간 누진 계산. brackets 는 lower 오름차순이어야 한다.
pub fn progressive(amount: i64, brackets: &[Bracket]) -> i64 {
    let mut total: i128 = 0;
    for (i, b) in brackets.iter().enumerate() {
        let upper = brackets.get(i + 1).map_or(i64::MAX, |n| n.lower);
        let part = amount.min(upper) - b.lower;
        if part > 0 {
            total += part as i128 * b.rate_bp as i128;
        }
    }
    (total / 10_000) as i64
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fund_matches_decree_formula() {
        assert_eq!(progressive(10 * EOK, &FUND), 10_000_000);
        // 100억원: 1천만원 + 90억원 × 5% = 4억6천만원
        assert_eq!(progressive(100 * EOK, &FUND), 460_000_000);
        assert_eq!(progressive(1000 * EOK, &FUND), 460_000_000 + 90 * EOK);
    }
    #[test]
    fn excise_matches_statute_formula() {
        assert_eq!(progressive(500 * EOK, &EXCISE), 0);
        assert_eq!(progressive(1000 * EOK, &EXCISE), 10 * EOK);
        assert_eq!(progressive(3000 * EOK, &EXCISE), 90 * EOK);
    }
    #[test]
    fn zero_or_negative_revenue_is_free() {
        assert_eq!(progressive(0, &FUND), 0);
        assert_eq!(progressive(-5, &FUND), 0);
    }
}

//! R-04, R-20 카지노 영업 계산식
/// 테이블 매출액 = 드롭 + 마감칩스 + 콜렉션 - 개시칩스 - 필
pub fn table_win(drop: i64, opening: i64, fill: i64, collection: i64, closing: i64) -> i64 {
    drop + closing + collection - opening - fill
}
/// 실제 배당률
pub fn actual_rtp(coin_in: i64, win: i64) -> Option<f64> {
    (coin_in > 0).then(|| 1.0 - win as f64 / coin_in as f64)
}
pub const MIN_RTP: f64 = 0.75;
pub const RTP_DEVIATION_LIMIT: f64 = 0.05;
/// 이론적 배당률과 실제 배당률의 차이가 5%p 이상이면 검사기관 통보 대상
pub fn rtp_notice_required(theoretical: f64, actual: f64) -> bool {
    (theoretical - actual).abs() >= RTP_DEVIATION_LIMIT
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn win_formula() {
        // 개시 1억, 드롭 5천만, 칩 4,500만이 손님에게 나감 → 마감 5,500만, 매출 500만
        assert_eq!(table_win(50_000_000, 100_000_000, 0, 0, 55_000_000), 5_000_000);
        // 필은 매출에 영향을 주지 않는다
        assert_eq!(table_win(50_000_000, 100_000_000, 45_000_000, 0, 100_000_000), 5_000_000);
    }
    #[test]
    fn rtp_deviation() {
        assert_eq!(actual_rtp(1000, 80), Some(0.92));
        assert_eq!(actual_rtp(0, 0), None);
        assert!(rtp_notice_required(0.92, 0.86));
        assert!(!rtp_notice_required(0.92, 0.89));
    }
}

//! 단가변경 승인 권한
/// 인상률이 10%를 넘으면 경영진 승인이 필요하다(자체 정책)
pub fn needs_exec_approval(old: i64, new: i64) -> bool {
    new as i128 * 100 > old as i128 * 110
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ten_percent_boundary() {
        assert!(!needs_exec_approval(10_000, 11_000));
        assert!(needs_exec_approval(10_000, 11_001));
        assert!(!needs_exec_approval(10_000, 5_000));
    }
}

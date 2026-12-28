//! TITO 검증번호: 영업장 2자리 + 발행일 3자리 + 난수 12자리 + Luhn 체크디지트 1자리
//! 난수를 써서 번호 추측을 어렵게 하고, 체크디지트로 입력 오류를 걸러낸다.
use chrono::{Datelike, NaiveDate};
use rand::{CryptoRng, Rng, RngCore};

pub const VALID_DAYS: i64 = 180;

pub fn casino_digit(casino_id: &str) -> u32 {
    match casino_id {
        "ICN" => 11,
        "SEL" => 12,
        "PUS" => 13,
        "CJU" => 14,
        _ => 99,
    }
}

pub fn luhn(digits: &str) -> u32 {
    let sum: u32 = digits
        .bytes()
        .rev()
        .enumerate()
        .map(|(i, b)| {
            let d = (b - b'0') as u32;
            if i % 2 == 0 {
                let x = d * 2;
                if x > 9 { x - 9 } else { x }
            } else {
                d
            }
        })
        .sum();
    (10 - sum % 10) % 10
}

pub fn new_validation_no<R: RngCore + CryptoRng>(casino_id: &str, day: NaiveDate, rng: &mut R) -> String {
    let body = format!("{:02}{:03}{:012}", casino_digit(casino_id), day.ordinal(), rng.gen_range(0..1_000_000_000_000u64));
    let c = luhn(&body);
    format!("{body}{c}")
}

pub fn is_well_formed(no: &str) -> bool {
    no.len() == 18 && no.bytes().all(|b| b.is_ascii_digit()) && luhn(&no[..17]) == (no.as_bytes()[17] - b'0') as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn luhn_known_value() {
        assert_eq!(luhn("7992739871"), 3);
    }
    #[test]
    fn generated_number_is_valid_and_typo_is_caught() {
        let no = new_validation_no("ICN", NaiveDate::from_ymd_opt(2026, 12, 27).unwrap(), &mut rand::rngs::OsRng);
        assert!(is_well_formed(&no));
        for i in 0..18 {
            let mut b = no.clone().into_bytes();
            b[i] = b'0' + (b[i] - b'0' + 1) % 10;
            assert!(!is_well_formed(std::str::from_utf8(&b).unwrap()));
        }
        assert!(!is_well_formed("123"));
        assert!(!is_well_formed("가나다라마바"));
    }
}

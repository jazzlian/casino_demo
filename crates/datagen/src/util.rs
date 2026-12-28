use chrono::{DateTime, Datelike, Duration, FixedOffset, NaiveDate, TimeZone};
use rand::Rng;
use rand_chacha::ChaCha8Rng;

pub type R = ChaCha8Rng;

pub fn d(y: i32, m: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, day).expect("유효한 날짜")
}
/// 영업일 자정 기준 분(minute)을 한국시간 일시로 변환. 24시를 넘으면 다음 날 새벽이다.
pub fn at(day: NaiveDate, minute: i64, sec: i64) -> DateTime<FixedOffset> {
    let kst = FixedOffset::east_opt(9 * 3600).expect("KST");
    kst.from_local_datetime(&(day.and_hms_opt(0, 0, 0).expect("자정") + Duration::minutes(minute) + Duration::seconds(sec)))
        .single()
        .expect("고정 오프셋은 유일")
}
pub fn month_start(x: NaiveDate) -> NaiveDate {
    d(x.year(), x.month(), 1)
}
pub fn next_month(x: NaiveDate) -> NaiveDate {
    if x.month() == 12 { d(x.year() + 1, 1, 1) } else { d(x.year(), x.month() + 1, 1) }
}
pub fn chance(r: &mut R, p: f64) -> bool {
    r.gen::<f64>() < p
}
pub fn normal(r: &mut R) -> f64 {
    let (a, b): (f64, f64) = (r.gen_range(1e-12..1.0), r.gen());
    (-2.0 * a.ln()).sqrt() * (std::f64::consts::TAU * b).cos()
}
/// 평균이 mean 인 로그정규 난수
pub fn lognorm(r: &mut R, mean: f64, sigma: f64) -> f64 {
    mean * (sigma * normal(r) - sigma * sigma / 2.0).exp()
}
pub fn round_to(v: f64, unit: i64) -> i64 {
    (v / unit as f64).round() as i64 * unit
}
pub fn weighted<'a, T>(r: &mut R, items: &'a [(T, f64)]) -> &'a T {
    let total: f64 = items.iter().map(|x| x.1).sum();
    let mut x = r.gen::<f64>() * total;
    for (v, w) in items {
        x -= w;
        if x <= 0.0 {
            return v;
        }
    }
    &items[items.len() - 1].0
}
pub fn pick<'a, T>(r: &mut R, items: &'a [T]) -> &'a T {
    &items[r.gen_range(0..items.len())]
}
/// 계절·요일·연휴 수요 계수
pub fn demand(day: NaiveDate) -> f64 {
    const M: [f64; 12] = [1.02, 1.05, 0.92, 0.95, 1.05, 0.97, 1.02, 1.08, 0.96, 1.12, 1.0, 1.08];
    const W: [f64; 7] = [0.90, 0.88, 0.90, 0.95, 1.10, 1.30, 1.12];
    let md = day.month() * 100 + day.day();
    let holiday = match md {
        214..=222 => 1.35,
        429..=505 => 1.22,
        1001..=1007 => 1.30,
        1224..=1231 => 1.18,
        _ => 1.0,
    };
    M[day.month0() as usize] * W[day.weekday().num_days_from_monday() as usize] * holiday
}

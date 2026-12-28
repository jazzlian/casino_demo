use crate::{row, sheet::Sheet, util::*, Ctx};
use anyhow::Result;
use cbr_domain::levy;
use chrono::Duration;

/// (시설ID, 사업장, 이름, 구분, 수용인원)
pub const FACILITIES: [(i32, &str, &str, &str, i32); 18] = [
    (1, "ICN", "그랜드 뷔페 온플레이트", "FNB", 320),
    (2, "ICN", "광둥식당 임페리얼 클라우드", "FNB", 120),
    (3, "ICN", "일식당 라쿠", "FNB", 80),
    (4, "ICN", "라운지 가든", "FNB", 90),
    (5, "ICN", "스파 씨클라우드", "SPA", 500),
    (6, "ICN", "클럽 크로마", "CLUB", 1500),
    (7, "ICN", "그랜드볼룸 컨벤션", "CONVENTION", 1600),
    (8, "ICN", "플라자 부티크", "RETAIL", 200),
    (9, "ICN", "플라자 편집숍", "RETAIL", 150),
    (10, "ICN", "패밀리파크 원더", "THEMEPARK", 2000),
    (11, "SEL", "카지노 라운지 서울", "FNB", 60),
    (12, "PUS", "오션 뷔페", "FNB", 260),
    (13, "PUS", "한식당 해운", "FNB", 90),
    (14, "PUS", "라운지 파노라마", "FNB", 70),
    (15, "PUS", "오션스파 씨메르앤", "SPA", 400),
    (16, "PUS", "오션 부티크", "RETAIL", 80),
    (17, "PUS", "시사이드 컨벤션", "CONVENTION", 700),
    (18, "CJU", "카지노 라운지 제주", "FNB", 50),
];
const PARTNER: [(&str, f64); 6] = [("USD", 1385.0), ("JPY", 9.25), ("CNY", 192.0), ("HKD", 177.0), ("TWD", 43.5), ("EUR", 1570.0)];

pub async fn run(c: &mut Ctx) -> Result<()> {
    let p = c.pool.clone();
    let mut s = Sheet::new("ir.company (company_id, company_name, biz_type, parent_id)");
    row!(s, "CBG", "㈜클라우드브로그룹", "지주회사", None::<&str>);
    row!(s, "CBC", "클라우드브로시티㈜", "복합리조트", "CBG");
    row!(s, "CBR", "클라우드브로리조트㈜", "카지노·호텔", "CBG");
    s.load(&p).await?;

    let mut s = Sheet::new("ir.property (property_id, company_id, property_name, property_type, region, jurisdiction, opened_on)");
    row!(s, "ICN", "CBC", "클라우드브로시티 인천", "IR", "인천 중구", "MCST", d(2018, 4, 20));
    row!(s, "SEL", "CBR", "클라우드브로카지노 서울", "CASINO", "서울 광진구", "MCST", d(2005, 3, 2));
    row!(s, "PUS", "CBR", "클라우드브로호텔 부산", "HOTEL_CASINO", "부산 해운대구", "MCST", d(2001, 7, 14));
    row!(s, "CJU", "CBR", "클라우드브로카지노 제주", "CASINO", "제주 제주시", "JEJU", d(2007, 9, 1));
    s.load(&p).await?;

    let mut s = Sheet::new("ir.facility");
    for f in FACILITIES {
        row!(s, f.0, f.1, f.2, f.3, f.4);
    }
    s.load(&p).await?;

    let mut s = Sheet::new("ir.loyalty_tier");
    for (code, name, lv, comp, disc) in [
        ("CLASSIC", "클래식", 1, 0.10, 0.05),
        ("SILVER", "실버", 2, 0.12, 0.08),
        ("GOLD", "골드", 3, 0.16, 0.12),
        ("PLATINUM", "플래티넘", 4, 0.20, 0.18),
        ("DIAMOND", "다이아몬드", 5, 0.25, 0.25),
    ] {
        row!(s, code, name, lv, comp, disc);
    }
    s.load(&p).await?;

    let mut s = Sheet::new("ir.fx_rate");
    let mut rates = PARTNER.map(|x| x.1);
    for day in c.days() {
        for (i, (cur, base)) in PARTNER.iter().enumerate() {
            rates[i] *= 1.0 + normal(&mut c.r) * 0.004 + (base / rates[i] - 1.0) * 0.02;
            let b = rates[i];
            row!(s, day, *cur, format!("{b:.4}"), format!("{:.4}", b * 0.9825), format!("{:.4}", b * 1.0175));
        }
    }
    s.load(&p).await?;

    let mut s = Sheet::new("cmp.levy_bracket");
    for b in levy::FUND {
        row!(s, "FUND", b.lower, b.rate_bp as f64 / 10_000.0, "관광진흥법 시행령 제30조 제2항");
    }
    for b in levy::EXCISE {
        row!(s, "EXCISE", b.lower, b.rate_bp as f64 / 10_000.0, "개별소비세법 제1조 제5항");
    }
    s.load(&p).await?;

    let mut s = Sheet::new("ir.facility_sale (facility_id, biz_date, sold_at, pay_method, net_amount, vat_amount)");
    for day in c.days() {
        let dm = demand(day);
        for f in FACILITIES {
            // 컨벤션은 행사가 있는 날만 매출이 발생한다
            let (n, mean, p_open) = match f.3 {
                "FNB" => (10, 1_050_000.0, 1.0),
                "SPA" => (8, 1_400_000.0, 1.0),
                "CLUB" => (5, 5_200_000.0, if dm > 1.0 { 1.0 } else { 0.25 }),
                "CONVENTION" => (2, 42_000_000.0, 0.45),
                "RETAIL" => (9, 1_150_000.0, 1.0),
                _ => (8, 1_900_000.0, 1.0),
            };
            if !chance(&mut c.r, p_open) {
                continue;
            }
            let scale = f.4 as f64 / 200.0;
            for k in 0..n {
                let net = round_to(lognorm(&mut c.r, mean * dm * scale.sqrt(), 0.35), 100).max(10_000);
                let start = if f.3 == "CLUB" { 21 * 60 } else { 9 * 60 };
                let minute = start + (k as i64 * 13 * 60 / n as i64).min(8 * 60 + 13 * 60) + 40;
                let pay = *weighted(&mut c.r, &[("CARD", 0.86), ("CASH", 0.08), ("POINT", 0.06)]);
                row!(s, f.0, day, at(day, minute, 0), pay, net, net / 10);
            }
        }
    }
    s.load(&p).await?;

    let mut s = Sheet::new("ir.system_param");
    row!(s, "BIZ_DATE", (c.asof + Duration::days(1)).to_string(), "현재 영업일자(영업일 마감 시 하루씩 증가)");
    row!(s, "DATA_START", c.start.to_string(), "샘플데이터 시작일자");
    row!(s, "BIZ_DAY_CUTOFF", "06:00", "카지노 영업일 경계 시각(자정 이후 06시 전 거래는 전일 영업일)");
    s.load(&p).await?;
    Ok(())
}

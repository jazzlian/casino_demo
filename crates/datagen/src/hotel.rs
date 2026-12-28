use crate::{row, sheet::Sheet, util::*, Ctx};
use anyhow::Result;
use chrono::{Datelike, Duration};
use rand::Rng;

const FUTURE_DAYS: i64 = 60;
/// (타입ID, 호텔, 코드, 이름, 인원, 공시요금, 객실수)
const TYPES: [(i32, &str, &str, &str, i32, i64, i32); 8] = [
    (1, "HICN", "DLX", "디럭스", 3, 420_000, 200),
    (2, "HICN", "PRM", "프리미어", 3, 560_000, 84),
    (3, "HICN", "STE", "스위트", 4, 1_250_000, 30),
    (4, "HICN", "PVL", "풀빌라", 6, 4_800_000, 6),
    (5, "HPUS", "CTY", "시티뷰", 3, 330_000, 110),
    (6, "HPUS", "OCN", "오션뷰", 3, 460_000, 70),
    (7, "HPUS", "FAM", "패밀리", 5, 590_000, 14),
    (8, "HPUS", "RYL", "로열스위트", 4, 2_100_000, 6),
];
const PLANS: [(&str, &str, f64); 5] = [
    ("BAR", "최적판매가", 1.0), ("MEM", "멤버십", 0.90), ("OTA", "온라인여행사", 0.86), ("CRP", "기업·MICE", 0.82), ("CMP", "카지노 콤프", 1.0),
];

pub async fn run(c: &mut Ctx) -> Result<()> {
    let p = c.pool.clone();
    let mut s = Sheet::new("pms.hotel");
    row!(s, "HICN", "ICN", "클라우드브로시티 호텔 인천", 5);
    row!(s, "HPUS", "PUS", "클라우드브로호텔 부산", 5);
    s.load(&p).await?;
    let mut s = Sheet::new("pms.room_type");
    for t in TYPES {
        row!(s, t.0, t.1, t.2, t.3, t.4, t.5);
    }
    s.load(&p).await?;
    let mut s = Sheet::new("pms.rate_plan");
    for x in PLANS {
        row!(s, x.0, x.1, x.2);
    }
    s.load(&p).await?;

    // 일별 BAR: 공시요금 × 수요계수
    let total_days = (c.asof - c.start).num_days() + 1 + FUTURE_DAYS + 10;
    let mut s = Sheet::new("prc.room_rate");
    let mut bar = vec![vec![0i64; total_days as usize]; 9];
    for t in TYPES {
        for i in 0..total_days {
            let day = c.start + Duration::days(i);
            let v = round_to(t.5 as f64 * (0.42 + 0.30 * demand(day)) * c.r.gen_range(0.97..1.03), 1000);
            bar[t.0 as usize][i as usize] = v;
            row!(s, t.0, day, v);
        }
    }
    let rate_sheet = s;

    let foreign: Vec<(i64, usize, chrono::NaiveDate)> = c.customers.iter().filter(|x| x.foreign).map(|x| (x.id, x.tier, x.joined)).collect();
    let domestic: Vec<(i64, usize, chrono::NaiveDate)> = c.customers.iter().filter(|x| !x.foreign).map(|x| (x.id, x.tier, x.joined)).collect();
    let mut rooms = Sheet::new("pms.room");
    let mut rs = Sheet::new("pms.reservation (reservation_id, hotel_id, customer_id, room_type_id, plan_code, channel, arrive_on, depart_on, guests, room_amount, status, booked_at)");
    let mut st = Sheet::new("pms.stay (stay_id, reservation_id, room_id, period, checkin_at, checkout_at)");
    let mut fo = Sheet::new("pms.folio_item (stay_id, biz_date, item_kind, net_amount, vat_amount, pay_method)");
    let today = c.asof + Duration::days(1);
    let end = today + Duration::days(FUTURE_DAYS);
    let (mut rid, mut sid, mut room_id) = (0i64, 0i64, 0i32);
    let mut next_floor = [5i32, 5];
    for t in TYPES {
        let icn = t.1 == "HICN";
        // 타입마다 새 층에서 시작하고 한 층에 24실을 둔다
        let base_floor = next_floor[!icn as usize];
        next_floor[!icn as usize] += (t.6 + 23) / 24;
        for k in 0..t.6 {
            room_id += 1;
            let floor = base_floor + k / 24;
            let mut in_house = false;
            let mut vacated_today = false;
            let mut day = c.start;
            if chance(&mut c.r, 0.25) {
                day += Duration::days(1);
            }
            while day < end {
                let nights = *weighted(&mut c.r, &[(1i64, 0.46), (2, 0.32), (3, 0.14), (4, 0.08)]);
                let depart = day + Duration::days(nights);
                let lead = (day - today).num_days();
                if lead >= 0 && !chance(&mut c.r, (0.80 - lead as f64 * 0.013).max(0.08)) {
                    day += Duration::days(1);
                    continue;
                }
                let is_foreign = chance(&mut c.r, if icn { 0.46 } else { 0.34 });
                let (cust, tier, _) = *pick(&mut c.r, if is_foreign { &foreign } else { &domestic });
                let comp = is_foreign && tier >= 3 && chance(&mut c.r, 0.6) || t.0 == 4 && is_foreign;
                let plan = if comp { 4 } else { *weighted(&mut c.r, &[(0usize, 0.30), (1, 0.22), (2, 0.33), (3, 0.15)]) };
                let channel = match plan {
                    4 => "CASINO_HOST",
                    2 => *pick(&mut c.r, &["OTA_A", "OTA_B", "OTA_C"]),
                    3 => "CORPORATE",
                    _ => *pick(&mut c.r, &["WEB", "APP", "PHONE"]),
                };
                let nightly: Vec<i64> = (0..nights)
                    .map(|i| round_to(bar[t.0 as usize][((day - c.start).num_days() + i) as usize] as f64 * PLANS[plan].2, 100))
                    .collect();
                let amount: i64 = nightly.iter().sum();
                let status = if depart <= c.asof { "CHECKED_OUT" } else if day <= c.asof { "CHECKED_IN" } else { "RESERVED" };
                rid += 1;
                let booked = day.min(today) - Duration::days(c.r.gen_range(1..45));
                row!(rs, rid, t.1, cust, t.0, PLANS[plan].0, channel, day, depart, c.r.gen_range(1..=t.4.min(4)), amount, status, at(booked, c.r.gen_range(480..1380), 0));
                if status != "RESERVED" {
                    sid += 1;
                    let out = (status == "CHECKED_OUT").then(|| at(depart, c.r.gen_range(480..720), 0));
                    row!(st, sid, rid, room_id, format!("[{day},{depart})"), at(day, c.r.gen_range(900..1380), 0), out);
                    let mut extra = 0i64;
                    for (i, net) in nightly.iter().enumerate() {
                        let bd = day + Duration::days(i as i64);
                        if bd > c.asof {
                            break;
                        }
                        row!(fo, sid, bd, "ROOM", *net, net / 10, None::<&str>);
                        for (kind, prob, mean) in [("FNB", 0.34, 110_000.0), ("MINIBAR", 0.10, 22_000.0), ("SPA", 0.06, 160_000.0)] {
                            if chance(&mut c.r, prob) {
                                let n = round_to(lognorm(&mut c.r, mean, 0.5), 100).max(3_000);
                                row!(fo, sid, bd, kind, n, n / 10, None::<&str>);
                                extra += n + n / 10;
                            }
                        }
                    }
                    let room_gross: i64 = nightly.iter().map(|n| n + n / 10).sum();
                    if status == "CHECKED_OUT" {
                        if comp {
                            row!(fo, sid, depart, "PAYMENT", -room_gross, 0, "COMP");
                            if extra > 0 {
                                row!(fo, sid, depart, "PAYMENT", -extra, 0, "CARD");
                            }
                        } else {
                            row!(fo, sid, depart, "PAYMENT", -(room_gross + extra), 0, if chance(&mut c.r, 0.94) { "CARD" } else { "CASH" });
                        }
                        c.points.push((cust, if icn { "ICN" } else { "PUS" }, depart, "HOTEL", if comp { 0 } else { (amount / 1000) as i32 }));
                    }
                    if comp {
                        c.comps.push((if icn { 0 } else { 2 }, cust, day, "ROOM", room_gross, Some(rid)));
                    }
                    in_house |= status == "CHECKED_IN";
                    vacated_today |= depart == c.asof;
                }
                // 취소·노쇼 예약은 객실을 점유하지 않는다
                if chance(&mut c.r, 0.07) {
                    rid += 1;
                    let (cu, _, _) = *pick(&mut c.r, &domestic);
                    let st_ = if lead < 0 && chance(&mut c.r, 0.25) { "NO_SHOW" } else { "CANCELLED" };
                    row!(rs, rid, t.1, cu, t.0, "OTA", "OTA_A", day, depart, 2, amount, st_, at(booked, 600, 0));
                }
                let weekend = matches!(depart.weekday(), chrono::Weekday::Fri | chrono::Weekday::Sat);
                let gap = if chance(&mut c.r, if weekend { 0.86 } else { 0.62 }) { 0 } else { c.r.gen_range(1..4) };
                day = depart + Duration::days(gap);
            }
            let status = if in_house { "OC" } else if vacated_today || chance(&mut c.r, 0.08) { "VD" } else if chance(&mut c.r, 0.02) { "OOO" } else { "VC" };
            row!(rooms, room_id, t.1, format!("{floor}{:02}", k % 24 + 1), floor, t.0, status);
        }
    }
    rooms.load(&p).await?;
    rate_sheet.load(&p).await?;
    rs.load(&p).await?;
    st.load(&p).await?;
    fo.load(&p).await?;
    Ok(())
}

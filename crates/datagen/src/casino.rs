use crate::{row, sheet::Sheet, util::*, Ctx, PROPS};
use anyhow::Result;
use cbr_domain::{aml, tito};
use chrono::Duration;
use rand::Rng;

struct Site {
    tables: usize,
    machines: usize,
    /// 테이블 1대 1일 평균 드롭
    drop: f64,
    visitors: f64,
    /// 머신 1회 평균 투입액
    credit: f64,
}
const SITES: [Site; 4] = [
    Site { tables: 130, machines: 160, drop: 59_000_000.0, visitors: 360.0, credit: 800_000.0 },
    Site { tables: 80, machines: 90, drop: 55_000_000.0, visitors: 250.0, credit: 700_000.0 },
    Site { tables: 36, machines: 50, drop: 32_000_000.0, visitors: 90.0, credit: 420_000.0 },
    Site { tables: 30, machines: 40, drop: 26_000_000.0, visitors: 70.0, credit: 420_000.0 },
];
/// (코드, 이름, 구분, 하우스엣지, 홀드율, 구성비)
const GAMES: [(&str, &str, &str, f64, f64, f64); 8] = [
    ("BAC", "바카라", "TABLE", 0.0125, 0.112, 0.66),
    ("BJ", "블랙잭", "TABLE", 0.0120, 0.135, 0.12),
    ("ROU", "룰렛", "TABLE", 0.0270, 0.190, 0.09),
    ("SIC", "다이사이", "TABLE", 0.0278, 0.185, 0.07),
    ("POK", "포커", "TABLE", 0.0250, 0.210, 0.06),
    ("SLOT", "슬롯머신", "MACHINE", 0.0800, 0.0, 0.70),
    ("VID", "비디오게임", "MACHINE", 0.0600, 0.0, 0.20),
    ("ETG", "전자테이블게임", "MACHINE", 0.0400, 0.0, 0.10),
];
const PIT_HOURS: std::ops::Range<i64> = 540..1560;

pub async fn run(c: &mut Ctx) -> Result<()> {
    let p = c.pool.clone();
    let mut s = Sheet::new("cms.casino (casino_id, casino_name, license_no, floor_area_m2, it_inspected_on)");
    for (i, (name, area)) in [("클라우드브로시티 카지노", 8_720), ("클라우드브로카지노 서울", 2_680), ("클라우드브로카지노 부산", 1_480), ("클라우드브로카지노 제주", 1_260)].iter().enumerate() {
        // 부산은 전산시설 검사 만료가 45일 뒤로 다가온 상태로 만든다
        let on = if i == 2 { c.asof + Duration::days(45) - Duration::days(1096) } else { c.start - Duration::days(90 + 120 * i as i64) };
        row!(s, PROPS[i], *name, format!("DEMO-CASINO-{:02}", i + 1), *area, on);
    }
    s.load(&p).await?;
    let mut s = Sheet::new("cms.game_type");
    for g in GAMES {
        row!(s, g.0, g.1, g.2, g.3);
    }
    s.load(&p).await?;

    tables(c).await?;
    machines(c).await?;
    floor(c).await?;
    comps_credit_agent(c).await
}

async fn tables(c: &mut Ctx) -> Result<()> {
    let p = c.pool.clone();
    let mut ts = Sheet::new("cms.gaming_table (table_id, casino_id, table_no, game_code, pit_name, min_bet, max_bet)");
    let mut daily = Sheet::new("cms.table_daily (table_id, biz_date, opening_chips, fill_amount, collection_amount, closing_chips, drop_amount)");
    let mut moves = Sheet::new("cms.chip_move (table_id, biz_date, move_kind, amount, requested_by, approved_by)");
    let mut count = Sheet::new("cms.drop_count");
    let mut id = 0i32;
    let total: usize = SITES.iter().map(|s| s.tables).sum();
    // 의도 데이터: 카운트룸 계산금액이 드롭액과 다른 4건
    let bad: Vec<(i32, i64)> = (0..4).map(|k| ((k * total / 4 + 11) as i32, 20 + k as i64 * 70)).collect();
    for (si, site) in SITES.iter().enumerate() {
        let dealers = c.staff(PROPS[si], "딜러");
        let pits = c.staff(PROPS[si], "피트매니저");
        let counters = c.staff(PROPS[si], "계산원");
        for k in 0..site.tables {
            id += 1;
            let mut acc = 0.0;
            let q = (k as f64 + 0.5) / site.tables as f64;
            let g = GAMES[..5].iter().find(|g| { acc += g.5; q < acc }).unwrap_or(&GAMES[0]);
            let vip = g.0 == "BAC" && k % 6 == 0;
            let (min, max) = if vip { (500_000i64, 100_000_000i64) } else { (*pick(&mut c.r, &[10_000, 20_000, 50_000]), 20_000_000) };
            row!(ts, id, PROPS[si], format!("T{:03}", k + 1), g.0, if vip { "VIP존" } else { ["A구역", "B구역", "C구역"][k % 3] }, min, max);
            let par = if vip { 1_000_000_000i64 } else { 300_000_000 };
            let mean = site.drop * if vip { 2.6 } else { 0.78 } * if g.0 == "BAC" { 1.1 } else { 0.72 };
            let mut chips = par;
            for (di, day) in c.days().enumerate() {
                let drop = round_to(lognorm(&mut c.r, mean * demand(day), 0.45), 10_000);
                let hold = g.4 + normal(&mut c.r) * 0.10;
                let win = round_to(drop as f64 * hold, 10_000);
                // 필·콜렉션으로 마감칩스를 기준보유량 근처(1천만원 단위)로 되돌린다
                let before = chips + win - drop;
                let need = (par - before) / 10_000_000 * 10_000_000;
                let (fill, coll) = (need.max(0), (-need).max(0));
                let closing = before + fill - coll;
                row!(daily, id, day, chips, fill, coll, closing, drop);
                if need != 0 {
                    row!(moves, id, day, if need > 0 { "FILL" } else { "COLLECTION" }, need.abs(), *pick(&mut c.r, &dealers), *pick(&mut c.r, &pits));
                }
                let a = c.r.gen_range(0..counters.len());
                let b = (a + c.r.gen_range(1..counters.len())) % counters.len();
                let diff = if bad.contains(&(id, di as i64)) { -100_000 } else { 0 };
                row!(count, id, day, format!("{}-B{:03}", PROPS[si], k + 1), drop + diff, counters[a], counters[b], at(day, 1830 + (k % 60) as i64, 0));
                chips = closing;
            }
        }
    }
    ts.load(&p).await?;
    daily.load(&p).await?;
    moves.load(&p).await?;
    count.load(&p).await?;
    Ok(())
}

struct Slip {
    id: i64,
    amount: i64,
    ready: i64,
}

async fn machines(c: &mut Ctx) -> Result<()> {
    let p = c.pool.clone();
    let mut ks = Sheet::new("tito.kiosk");
    let mut ms = Sheet::new("cms.machine (machine_id, casino_id, machine_no, game_code, maker, denom, rtp_theoretical, inspected_on)");
    let mut daily = Sheet::new("cms.machine_daily (machine_id, biz_date, sessions, coin_in, coin_out, handpay, bill_in, ticket_in, ticket_out)");
    let mut tk = Sheet::new("tito.ticket");
    let mut ev = Sheet::new("tito.ticket_event (ticket_id, event_kind, event_at, detail)");
    let (mut mid, mut tid, mut kid) = (0i32, 0i64, 0i32);
    for (si, site) in SITES.iter().enumerate() {
        let casino = PROPS[si];
        let kiosks: Vec<i32> = (0..(site.machines / 30 + 1)).map(|k| {
            kid += 1;
            row!(ks, kid, casino, format!("{casino}-K{:02}", k + 1));
            kid
        }).collect();
        let base = mid;
        let mut rtp = vec![];
        for k in 0..site.machines {
            mid += 1;
            let q = (k as f64 + 0.5) / site.machines as f64;
            let g = &GAMES[if q < 0.7 { 5 } else if q < 0.9 { 6 } else { 7 }];
            let t = ((1.0 - g.3 + c.r.gen_range(-0.015..0.015)) * 10_000.0).round() / 10_000.0;
            rtp.push(t);
            let maker = *pick(&mut c.r, &["아스트라게이밍", "노바플레이", "오로라시스템즈"]);
            row!(ms, mid, casino, format!("M{:03}", k + 1), g.0, maker, *pick(&mut c.r, &[10, 50, 100, 500]), t, c.start - Duration::days(c.r.gen_range(30..700)));
        }
        for day in c.days() {
            let dm = demand(day);
            // 시각순으로 처리해야 앞서 발행된 티켓만 다시 투입된다
            let mut plays: Vec<(i64, usize)> = vec![];
            for k in 0..site.machines {
                let mut n = 0;
                for _ in 0..5 {
                    n += chance(&mut c.r, 0.44 * dm.min(1.6)) as i32;
                }
                for _ in 0..n {
                    plays.push((c.r.gen_range(540..1620), k));
                }
            }
            plays.sort_unstable();
            let mut acc = vec![(0i32, 0i64, 0i64, 0i64, 0i64, 0i64, 0i64); site.machines];
            let mut pool: Vec<Slip> = vec![];
            let mut pending: Vec<(i64, i64, i64, char, usize)> = vec![]; // 티켓ID, 금액, 발행분, 회수계획, 발행머신
            let mut redeemed: std::collections::HashMap<i64, (&'static str, Option<i32>, i64)> = Default::default();
            for (start, k) in plays {
                let mut credit = 0;
                let mut tin = 0;
                if chance(&mut c.r, 0.5) {
                    if let Some(pos) = pool.iter().position(|x| x.ready <= start) {
                        let slip = pool.remove(pos);
                        tin = slip.amount;
                        credit = tin;
                        redeemed.insert(slip.id, ("MACHINE", Some(base + k as i32 + 1), start));
                    }
                }
                let mut bill = 0;
                if credit == 0 || chance(&mut c.r, 0.4) {
                    bill = round_to(lognorm(&mut c.r, site.credit, 0.5), 10_000).max(10_000);
                    credit += bill;
                }
                // 최종 잔액 배수: 43%는 전액 소진, 나머지는 0.5~2.2배 → 기대 손실률 23%
                let mult = if chance(&mut c.r, 0.43) { 0.0 } else { c.r.gen_range(0.5..2.2) };
                let out = round_to(credit as f64 * mult, 100);
                // 의도 데이터: 인천 머신 3대는 실제 배당률이 이론보다 크게 낮다
                let rigged = si == 0 && matches!(k, 17 | 58 | 101);
                let coin_in = round_to(credit as f64 * 0.2305 / (1.0 - rtp[k]) * c.r.gen_range(0.85..1.15) * if rigged { 0.33 } else { 1.0 }, 100).max(credit);
                let (tout, hand) = if out > 5_000_000 { (0, out) } else { (out, 0) };
                let coin_out = coin_in - (credit - tout);
                let a = &mut acc[k];
                a.0 += 1;
                a.1 += coin_in;
                a.2 += coin_out;
                a.3 += hand;
                a.4 += bill;
                a.5 += tin;
                a.6 += tout;
                if tout > 0 {
                    tid += 1;
                    let end = start + c.r.gen_range(10..90);
                    let plan = *weighted(&mut c.r, &[('M', 0.24), ('K', 0.60), ('C', 0.135), ('N', 0.025)]);
                    if plan == 'M' {
                        pool.push(Slip { id: tid, amount: tout, ready: end + 2 });
                    }
                    pending.push((tid, tout, end, plan, k));
                }
            }
            for (k, a) in acc.iter().enumerate() {
                if a.0 > 0 {
                    row!(daily, base + k as i32 + 1, day, a.0, a.1, a.2, a.3, a.4, a.5, a.6);
                }
            }
            for (t, amount, end, plan, k) in pending {
                let exp = day + Duration::days(tito::VALID_DAYS);
                let red = match (redeemed.get(&t), plan) {
                    (Some(x), _) => Some(*x),
                    (None, 'N') => None,
                    (None, 'C') => Some(("CAGE", None, end + c.r.gen_range(3..60))),
                    _ => Some(("KIOSK", Some(*pick(&mut c.r, &kiosks)), end + c.r.gen_range(2..50))),
                };
                let status = if red.is_some() { "REDEEMED" } else if exp < c.asof + Duration::days(1) { "EXPIRED" } else { "ISSUED" };
                let no = tito::new_validation_no(casino, day, &mut c.r);
                let issued = at(day, end, 0);
                row!(tk, t, no, casino, base + k as i32 + 1, day, issued, amount, status, exp,
                    red.map(|x| x.0), red.and_then(|x| x.1), red.map(|_| day), red.map(|x| at(day, x.2, 0)));
                row!(ev, t, "ISSUE", issued, None::<&str>);
                if let Some(x) = red {
                    row!(ev, t, "REDEEM", at(day, x.2, 0), x.0);
                } else if status == "EXPIRED" {
                    row!(ev, t, "EXPIRE", at(exp + Duration::days(1), 0, 0), "유효기간 경과");
                }
            }
        }
    }
    ks.load(&p).await?;
    ms.load(&p).await?;
    daily.load(&p).await?;
    tk.load(&p).await?;
    ev.load(&p).await?;
    Ok(())
}

const BET: [f64; 6] = [0.0, 50_000.0, 120_000.0, 350_000.0, 900_000.0, 2_500_000.0];
const BUY: [f64; 6] = [0.0, 800_000.0, 2_000_000.0, 5_500_000.0, 18_000_000.0, 70_000_000.0];
const COMP_RATE: [f64; 6] = [0.0, 0.10, 0.12, 0.16, 0.20, 0.25];

/// 입장 → 출납 → 게임(레이팅) 흐름
async fn floor(c: &mut Ctx) -> Result<()> {
    let p = c.pool.clone();
    let mut ad = Sheet::new("cms.admission (casino_id, biz_date, requested_at, customer_id, nationality, doc_type, result, deny_reason)");
    let mut cg = Sheet::new("cms.cage_txn (casino_id, biz_date, txn_at, customer_id, txn_type, pay_method, currency, fcy_amount, fx_rate, krw_amount, kyc_verified, cashier_id)");
    let mut ps = Sheet::new("cms.player_session (customer_id, table_id, biz_date, started_at, minutes, avg_bet, hands, theo_win, actual_win, comp_earned)");
    let fx: Vec<(chrono::NaiveDate, String, f64, f64)> =
        sqlx::query_as("SELECT rate_date, currency::text, buy_rate::float8, sell_rate::float8 FROM ir.fx_rate").fetch_all(&p).await?;
    let fx: std::collections::HashMap<(chrono::NaiveDate, String), (f64, f64)> = fx.into_iter().map(|x| ((x.0, x.1), (x.2, x.3))).collect();
    let excluded: Vec<(i64, chrono::NaiveDate)> = sqlx::query_as("SELECT customer_id, start_on FROM cmp.exclusion").fetch_all(&p).await?;
    let nat_of: std::collections::HashMap<i64, &'static str> = c.customers.iter().map(|x| (x.id, x.nationality)).collect();

    // 분할거래 의심 의도 데이터: 5명이 5일 연속 850만~990만원 현금 칩스구매
    let split: Vec<(i64, usize, chrono::NaiveDate)> = (0..5usize)
        .map(|i| {
            let x = c.customers.iter().filter(|x| x.casino == Some(i % 3) && x.tier <= 2).nth(40 + i * 11).expect("고객 풀");
            (x.id, i % 3, c.asof - Duration::days(12 + 40 * i as i64))
        })
        .collect();

    // 게임 없는 환전 의도 데이터: 3명이 고액 칩스를 사서 게임 없이 되바꿈
    let wash: Vec<(i64, usize, chrono::NaiveDate)> = (0..3usize)
        .map(|i| {
            let x = c.customers.iter().filter(|x| x.casino == Some(i) && x.tier <= 2).nth(150 + i * 7).expect("고객 풀");
            (x.id, i, c.asof - Duration::days(5 + 60 * i as i64))
        })
        .collect();

    let mut table_base = 0i32;
    for (si, site) in SITES.iter().enumerate() {
        let casino = PROPS[si];
        let cashiers = c.staff(casino, "출납원");
        // 등급이 높을수록 자주 방문한다
        let mut pool: Vec<(i64, usize, &'static str)> = vec![];
        for x in c.customers.iter().filter(|x| x.casino == Some(si)) {
            for _ in 0..[0, 1, 2, 4, 6, 8][x.tier] {
                pool.push((x.id, x.tier, x.nationality));
            }
        }
        for day in c.days() {
            let n = (site.visitors * demand(day) * c.r.gen_range(0.93..1.07)) as usize;
            for _ in 0..n {
                let (cust, tier, nat) = *pick(&mut c.r, &pool);
                let t0 = c.r.gen_range(PIT_HOURS);
                row!(ad, casino, day, at(day, t0, 0), cust, nat, if nat == "KOR" { "PR_CARD" } else { "PASSPORT" }, "ALLOW", None::<&str>);
                // ① 외화 매입
                let mut t = t0 + c.r.gen_range(2..10);
                let buy = round_to(lognorm(&mut c.r, BUY[tier], 0.55), 10_000).max(30_000);
                let cur = match nat { "CHN" => "CNY", "JPN" => "JPY", "HKG" => "HKD", "TWN" => "TWD", "KOR" => "USD", _ => "USD" };
                if chance(&mut c.r, 0.34) {
                    let rate = fx[&(day, cur.to_string())].0;
                    let unit = if cur == "JPY" { 10_000 } else { 100 };
                    let f = round_to(buy as f64 / rate, unit).max(unit);
                    let krw = (f as f64 * rate) as i64;
                    row!(cg, casino, day, at(day, t, 0), cust, "FX_BUY", "CASH", cur, f, format!("{rate:.4}"), krw, true, *pick(&mut c.r, &cashiers));
                    t += c.r.gen_range(1..6);
                }
                // ② 칩스 구매
                let bought = chance(&mut c.r, 0.55);
                if bought {
                    let wire = buy > 30_000_000 && chance(&mut c.r, 0.6);
                    let anon = buy < aml::KYC_CHIP_KRW && chance(&mut c.r, 0.2);
                    row!(cg, casino, day, at(day, t, 0), (!anon).then_some(cust), "CHIP_BUY", if wire { "WIRE" } else { "CASH" }, "KRW", None::<i64>, None::<String>, buy, !anon, *pick(&mut c.r, &cashiers));
                }
                // ③ 게임 평가
                let rated = tier >= 3 || chance(&mut c.r, 0.32);
                let mut minutes = c.r.gen_range(15..60);
                if rated {
                    minutes = c.r.gen_range(30..300);
                    let bet = round_to(lognorm(&mut c.r, BET[tier], 0.4), 10_000).max(10_000);
                    let k = c.r.gen_range(0..site.tables);
                    let q = (k as f64 + 0.5) / site.tables as f64;
                    let mut acc = 0.0;
                    let g = GAMES[..5].iter().find(|g| { acc += g.5; q < acc }).unwrap_or(&GAMES[0]);
                    let hands = (minutes as f64 * c.r.gen_range(0.7..1.2)) as i64 + 1;
                    let theo = (bet as f64 * hands as f64 * g.3) as i64;
                    let actual = round_to(theo as f64 + normal(&mut c.r) * bet as f64 * (hands as f64).sqrt(), 10_000);
                    row!(ps, cust, table_base + k as i32 + 1, day, at(day, t + 3, 0), minutes, bet, hands, theo, actual, (theo as f64 * COMP_RATE[tier]) as i64);
                    c.points.push((cust, casino, day, "GAMING", (theo / 1000) as i32));
                    if tier >= 2 && theo > 150_000 && chance(&mut c.r, 0.35) {
                        let kind = *weighted(&mut c.r, &[("FNB", 0.55), ("TRANSPORT", 0.25), ("GIFT", 0.20)]);
                        c.comps.push((si, cust, day, kind, round_to(theo as f64 * COMP_RATE[tier] * c.r.gen_range(0.2..0.6), 1000).max(10_000), None));
                    }
                }
                // ④ 칩스 환전, ⑤ 재환전. 영업일 경계(익일 06시)를 넘지 않게 한다
                let te = (t + minutes as i64 + 10).min(1780);
                if bought && chance(&mut c.r, 0.58) {
                    let cash = round_to(buy as f64 * c.r.gen_range(0.1..1.7), 10_000).max(10_000);
                    let wire = cash > 30_000_000 && chance(&mut c.r, 0.6);
                    row!(cg, casino, day, at(day, te, 0), cust, "CHIP_CASH", if wire { "WIRE" } else { "CASH" }, "KRW", None::<i64>, None::<String>, cash, true, *pick(&mut c.r, &cashiers));
                    if chance(&mut c.r, 0.12) {
                        let rate = fx[&(day, cur.to_string())].1;
                        let f = round_to(cash as f64 / rate, if cur == "JPY" { 1_000 } else { 10 });
                        if f > 0 {
                            row!(cg, casino, day, at(day, te + 5, 0), cust, "FX_SELL", "CASH", cur, f, format!("{rate:.4}"), (f as f64 * rate) as i64, true, *pick(&mut c.r, &cashiers));
                        }
                    }
                }
            }
            // 입장 거절
            for (code, mean) in [("KOREAN", 2.2), ("NO_DOC", 1.4), ("UNDERAGE", 0.8)] {
                let k = (mean * site.visitors / 200.0 * c.r.gen_range(0.3..1.7)) as usize;
                for _ in 0..k {
                    let (doc, nat) = match code {
                        "NO_DOC" => ("NONE", None),
                        "KOREAN" => ("PASSPORT", Some("KOR")),
                        _ => ("PASSPORT", Some(*pick(&mut c.r, &["CHN", "JPN", "USA", "TWN"]))),
                    };
                    row!(ad, casino, day, at(day, c.r.gen_range(PIT_HOURS), 0), None::<i64>, nat, doc, "DENY", code);
                }
            }
            if chance(&mut c.r, 0.10) {
                let active: Vec<i64> = excluded.iter().filter(|x| x.1 <= day).map(|x| x.0).collect();
                if !active.is_empty() {
                    let id = *pick(&mut c.r, &active);
                    row!(ad, casino, day, at(day, c.r.gen_range(PIT_HOURS), 0), id, nat_of[&id], "PASSPORT", "DENY", "EXCLUDED");
                }
            }
            for (cust, s, from) in split.iter().filter(|x| x.1 == si) {
                let k = (day - *from).num_days();
                if (0..5).contains(&k) && *s == si {
                    let t = 700 + k * 13;
                    row!(ad, casino, day, at(day, t, 0), *cust, nat_of[cust], if nat_of[cust] == "KOR" { "PR_CARD" } else { "PASSPORT" }, "ALLOW", None::<&str>);
                    row!(cg, casino, day, at(day, t + 6, 0), *cust, "CHIP_BUY", "CASH", "KRW", None::<i64>, None::<String>, c.r.gen_range(85..99) * 100_000i64, true, *pick(&mut c.r, &cashiers));
                }
            }
            for (cust, _, _) in wash.iter().filter(|x| x.1 == si && x.2 == day) {
                let buy = c.r.gen_range(25..45) * 1_000_000i64;
                row!(ad, casino, day, at(day, 820, 0), *cust, nat_of[cust], if nat_of[cust] == "KOR" { "PR_CARD" } else { "PASSPORT" }, "ALLOW", None::<&str>);
                for (minute, kind, amount) in [(828, "CHIP_BUY", buy), (874, "CHIP_CASH", buy * 96 / 100)] {
                    row!(cg, casino, day, at(day, minute, 0), *cust, kind, "CASH", "KRW", None::<i64>, None::<String>, amount, true, *pick(&mut c.r, &cashiers));
                }
            }
        }
        table_base += site.tables as i32;
    }
    ad.load(&p).await?;
    cg.load(&p).await?;
    ps.load(&p).await?;
    Ok(())
}

async fn comps_credit_agent(c: &mut Ctx) -> Result<()> {
    let p = c.pool.clone();
    let mut s = Sheet::new("cms.comp (casino_id, customer_id, biz_date, comp_type, amount, reservation_id, approved_by)");
    let pits: Vec<Vec<i32>> = PROPS.iter().map(|x| c.staff(x, "피트매니저")).collect();
    for (si, cust, day, kind, amount, res) in std::mem::take(&mut c.comps) {
        row!(s, PROPS[si], cust, day, kind, amount, res, *pick(&mut c.r, &pits[si]));
    }
    s.load(&p).await?;

    let mut cl = Sheet::new("cms.credit_line (credit_line_id, casino_id, customer_id, limit_amount, approved_on)");
    let mut mk = Sheet::new("cms.credit_marker (credit_line_id, issued_on, amount, due_on, repaid_on)");
    let vips: Vec<(i64, usize, usize)> = c.customers.iter().filter(|x| x.tier >= 4).filter_map(|x| x.casino.map(|k| (x.id, k, x.tier))).step_by(3).collect();
    for (i, (cust, si, tier)) in vips.iter().enumerate() {
        let id = i as i32 + 1;
        let limit = if *tier == 5 { c.r.gen_range(5..11) * 100_000_000i64 } else { c.r.gen_range(1..5) * 50_000_000 };
        row!(cl, id, PROPS[*si], *cust, limit, c.start - Duration::days(c.r.gen_range(10..300)));
        // 상환 후 다음 마커를 제공하므로 잔액이 한도를 넘지 않는다
        let mut day = c.start + Duration::days(c.r.gen_range(0..90));
        while day <= c.asof {
            let amount = round_to(limit as f64 * c.r.gen_range(0.2..0.9), 1_000_000);
            let due = day + Duration::days(30);
            let paid = day + Duration::days(c.r.gen_range(1..32));
            let paid = (paid <= c.asof && !(day > c.asof - Duration::days(120) && chance(&mut c.r, 0.08))).then_some(paid);
            row!(mk, id, day, amount, due, paid);
            match paid {
                Some(x) => day = x + Duration::days(c.r.gen_range(20..120)),
                None => break,
            }
        }
    }
    cl.load(&p).await?;
    mk.load(&p).await?;

    let mut ag = Sheet::new("cms.agent");
    let mut st = Sheet::new("cms.agent_settlement");
    for i in 0..18 {
        let rate = [0.008, 0.010, 0.012][i % 3];
        row!(ag, i as i32 + 1, format!("모집인-{:02}", i + 1), ["CHN", "JPN", "TWN", "HKG", "MNG", "THA"][i % 6], rate);
        let mut m = month_start(c.start);
        while next_month(m) <= c.asof + Duration::days(1) {
            let roll = round_to(lognorm(&mut c.r, [9e9, 6e9, 2e9, 1.5e9][i % 4], 0.4), 10_000);
            row!(st, i as i32 + 1, PROPS[i % 4], m, roll, (roll as f64 * rate).round() as i64);
            m = next_month(m);
        }
    }
    ag.load(&p).await?;
    st.load(&p).await?;
    Ok(())
}

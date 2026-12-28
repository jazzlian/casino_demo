use crate::{master::FACILITIES, row, sheet::Sheet, util::*, Ctx, PROPS};
use anyhow::Result;
use chrono::Duration;
use rand::Rng;
use std::collections::BTreeMap;

const ITEMS: [(&str, &str, &str, i64); 60] = [
    ("한우 등심 1++", "FOOD", "kg", 118_000), ("호주산 안심", "FOOD", "kg", 46_000), ("돈육 삼겹", "FOOD", "kg", 19_500),
    ("닭 정육", "FOOD", "kg", 9_800), ("활전복 대", "FOOD", "kg", 52_000), ("랍스터", "FOOD", "kg", 48_000),
    ("노르웨이 연어", "FOOD", "kg", 27_500), ("참치 뱃살", "FOOD", "kg", 96_000), ("새우 16-20", "FOOD", "kg", 21_000),
    ("관자", "FOOD", "kg", 34_000), ("건해삼", "FOOD", "kg", 310_000), ("쌀 이천", "FOOD", "kg", 3_900),
    ("밀가루 강력분", "FOOD", "kg", 1_700), ("생면", "FOOD", "kg", 4_200), ("계란", "FOOD", "판", 7_600),
    ("우유", "FOOD", "L", 2_600), ("버터", "FOOD", "kg", 14_500), ("모차렐라", "FOOD", "kg", 12_800),
    ("올리브유", "FOOD", "L", 15_400), ("대파", "FOOD", "kg", 3_100), ("양파", "FOOD", "kg", 1_900),
    ("마늘", "FOOD", "kg", 8_400), ("로메인", "FOOD", "kg", 6_700), ("토마토", "FOOD", "kg", 5_200),
    ("망고", "FOOD", "kg", 11_800), ("딸기", "FOOD", "kg", 16_500), ("간장", "FOOD", "L", 4_800), ("굴소스", "FOOD", "L", 9_300),
    ("원두 하우스블렌드", "BEVERAGE", "kg", 26_000), ("녹차잎", "BEVERAGE", "kg", 48_000), ("탄산수", "BEVERAGE", "병", 900),
    ("생수 500ml", "BEVERAGE", "병", 320), ("하우스와인 레드", "BEVERAGE", "병", 17_500), ("샴페인 브뤼", "BEVERAGE", "병", 62_000),
    ("위스키 12년", "BEVERAGE", "병", 58_000), ("병맥주", "BEVERAGE", "병", 1_650),
    ("샴푸 리필", "AMENITY", "L", 7_900), ("바디워시 리필", "AMENITY", "L", 8_100), ("칫솔세트", "AMENITY", "개", 420),
    ("슬리퍼", "AMENITY", "켤레", 780), ("캡슐커피", "AMENITY", "개", 540), ("화장지", "AMENITY", "롤", 610),
    ("객실 타월", "LINEN", "장", 8_900), ("배스로브", "LINEN", "벌", 34_000), ("침대시트 킹", "LINEN", "장", 29_500), ("베개커버", "LINEN", "장", 5_800),
    ("플레잉카드 바카라용", "GAMING", "덱", 2_350), ("플레잉카드 블랙잭용", "GAMING", "덱", 2_250), ("다이스 19mm", "GAMING", "세트", 14_800),
    ("룰렛볼", "GAMING", "개", 9_600), ("칩스 RFID", "GAMING", "개", 4_900), ("TITO 감열지", "GAMING", "롤", 6_300), ("테이블 레이아웃", "GAMING", "장", 285_000),
    ("딜러 유니폼", "UNIFORM", "벌", 146_000), ("조리복", "UNIFORM", "벌", 62_000), ("안전화", "UNIFORM", "켤레", 71_000),
    ("LED 전구", "MAINT", "개", 4_300), ("공조필터", "MAINT", "개", 38_000), ("세탁세제", "MAINT", "kg", 5_400), ("냉매", "MAINT", "kg", 27_000),
];
/// (시설, 메뉴, 판매단가, [(품목번호, 소요량)])
type Menu = (i32, &'static str, i64, &'static [(i32, f64)]);
const MENUS: [Menu; 20] = [
    (1, "디너 뷔페 1인", 145_000, &[(2, 0.25), (6, 0.35), (9, 0.2), (7, 0.15), (12, 0.1), (25, 0.15), (15, 0.05)]),
    (1, "런치 뷔페 1인", 98_000, &[(3, 0.2), (9, 0.15), (7, 0.1), (12, 0.1), (24, 0.1)]),
    (2, "건해삼 전복찜", 138_000, &[(11, 0.06), (5, 0.25), (28, 0.03), (20, 0.05)]),
    (2, "북경오리 반마리", 92_000, &[(4, 0.9), (13, 0.15), (20, 0.1), (27, 0.03)]),
    (2, "새우 볶음밥", 32_000, &[(9, 0.12), (12, 0.2), (15, 0.07), (20, 0.03)]),
    (3, "모둠 사시미", 128_000, &[(8, 0.12), (7, 0.18), (10, 0.12)]),
    (3, "한우 스키야키", 115_000, &[(1, 0.28), (20, 0.1), (27, 0.05), (15, 0.07)]),
    (4, "애프터눈티 2인", 88_000, &[(30, 0.02), (17, 0.08), (26, 0.2), (13, 0.12)]),
    (4, "아메리카노", 14_000, &[(29, 0.02)]),
    (4, "샴페인 보틀", 210_000, &[(34, 1.0)]),
    (11, "라운지 우육면", 24_000, &[(2, 0.12), (14, 0.18), (20, 0.03)]),
    (12, "디너 뷔페 1인", 128_000, &[(2, 0.2), (6, 0.3), (9, 0.2), (7, 0.12), (12, 0.1)]),
    (12, "조식 뷔페 1인", 58_000, &[(15, 0.1), (16, 0.2), (13, 0.08), (24, 0.08), (3, 0.08)]),
    (13, "한우 등심구이 200g", 98_000, &[(1, 0.2), (22, 0.02), (23, 0.05)]),
    (13, "전복 돌솥밥", 38_000, &[(5, 0.12), (12, 0.15)]),
    (13, "갈비탕", 29_000, &[(2, 0.25), (12, 0.12), (20, 0.03)]),
    (14, "하우스와인 글라스", 19_000, &[(33, 0.2)]),
    (14, "마르게리타 피자", 32_000, &[(13, 0.2), (18, 0.15), (24, 0.15), (19, 0.02)]),
    (18, "전복 라면", 26_000, &[(5, 0.1), (14, 0.15), (15, 0.03)]),
    (18, "위스키 온더락", 27_000, &[(35, 0.07)]),
];
const SUPPLIERS: [&str; 16] = [
    "한결푸드", "바다담은수산", "대지축산유통", "초록농산", "남양베버리지", "와인브릿지", "클린어메니티", "포근린넨",
    "에이스게이밍서플라이", "정밀칩스산업", "유니폼공방", "세이프기어", "빛나전기", "청정공조", "그린세제", "제일종합상사",
];

pub async fn run(c: &mut Ctx) -> Result<()> {
    let p = c.pool.clone();
    let mut s = Sheet::new("prc.supplier");
    for (i, n) in SUPPLIERS.iter().enumerate() {
        row!(s, i as i32 + 1, format!("㈜{n}"), format!("000-**-***{:02}", i + 1), *pick(&mut c.r, &[30, 45, 60]));
    }
    s.load(&p).await?;
    let mut s = Sheet::new("prc.item");
    for (i, (name, cat, unit, _)) in ITEMS.iter().enumerate() {
        row!(s, i as i32 + 1, format!("{}-{:04}", &cat[..2], i + 1), *name, *cat, *unit);
    }
    s.load(&p).await?;

    let sup_of = |cat: &str| -> &[i32] {
        match cat {
            "FOOD" => &[1, 2, 3, 4, 16],
            "BEVERAGE" => &[5, 6, 16],
            "AMENITY" => &[7, 16],
            "LINEN" => &[8, 16],
            "GAMING" => &[9, 10],
            "UNIFORM" => &[11, 12],
            _ => &[13, 14, 15],
        }
    };
    // 품목별 공급사 2곳, 하반기 단가 개정 1회
    let mid = c.start + Duration::days((c.asof - c.start).num_days() / 2);
    let mut s = Sheet::new("prc.unit_price (item_id, supplier_id, unit_price, valid_period)");
    let mut book: BTreeMap<(i32, i32), (i64, i64)> = BTreeMap::new();
    for (i, (_, cat, _, base)) in ITEMS.iter().enumerate() {
        let item = i as i32 + 1;
        let sup = sup_of(cat);
        let first = c.r.gen_range(0..sup.len());
        for k in 0..2 {
            let sid = sup[(first + k) % sup.len()];
            let unit = if *base >= 10_000 { 100 } else { 10 };
            let p1 = round_to(*base as f64 * (1.0 + 0.05 * k as f64 + c.r.gen_range(-0.03..0.03)), unit);
            let p2 = round_to(p1 as f64 * (1.0 + c.r.gen_range(-0.04..0.12)), unit);
            row!(s, item, sid, p1, format!("[{},{})", c.start - Duration::days(180), mid));
            row!(s, item, sid, p2, format!("[{mid},)"));
            book.insert((item, sid), (p1, p2));
        }
    }
    s.load(&p).await?;

    let mut m = Sheet::new("prc.menu");
    let mut rc = Sheet::new("prc.recipe");
    for (i, (fac, name, price, rec)) in MENUS.iter().enumerate() {
        debug_assert!(FACILITIES.iter().any(|f| f.0 == *fac && f.3 == "FNB"));
        row!(m, i as i32 + 1, *fac, *name, *price);
        for (item, q) in rec.iter() {
            row!(rc, i as i32 + 1, *item, *q);
        }
    }
    m.load(&p).await?;
    rc.load(&p).await?;

    let keys: Vec<(i32, i32)> = book.keys().copied().collect();
    let mut rq = Sheet::new("prc.price_request (item_id, supplier_id, old_price, new_price, apply_from, reason, status, requested_by, requested_at, decided_by, decided_at)");
    for i in 0..30 {
        let key = *pick(&mut c.r, &keys);
        let old = book[&key].1;
        let pending = i >= 24;
        let rate = if i == 24 { 1.18 } else { 1.0 + c.r.gen_range(-0.05..0.095) };
        let new = round_to(old as f64 * rate, 10).max(10);
        let day = if pending { c.asof - Duration::days(c.r.gen_range(0..5)) } else { c.start + Duration::days(c.r.gen_range(0..170)) };
        let reason = *pick(&mut c.r, &["원자재 시세 상승", "환율 변동 반영", "연간 물량 계약 할인", "경쟁 견적 비교 결과"]);
        // 과거 요청은 반려 건만 남긴다(승인 건은 구매단가 이력에 반영되어 있음)
        let (st, by, at_) = if pending { ("REQUESTED", None, None) } else { ("REJECTED", Some("prcmgr"), Some(at(day + Duration::days(2), 15 * 60, 0))) };
        row!(rq, key.0, key.1, old, new, if pending { c.asof + Duration::days(6) } else { day + Duration::days(14) }, reason, st, "prcstaff", at(day, 10 * 60, 0), by, at_);
    }
    rq.load(&p).await?;

    let mut po = Sheet::new("prc.purchase_order");
    let mut pl = Sheet::new("prc.purchase_line (po_id, line_no, item_id, quantity, order_price)");
    let mut id = 0;
    for day in c.days() {
        for (pi, prop) in PROPS.iter().enumerate() {
            let n = [6, 2, 4, 1][pi];
            for _ in 0..n {
                let sid = pick(&mut c.r, &keys).1;
                let items: Vec<i32> = keys.iter().filter(|k| k.1 == sid).map(|k| k.0).filter(|i| pi == 0 || pi == 2 || !matches!(ITEMS[*i as usize - 1].1, "AMENITY" | "LINEN")).collect();
                if items.is_empty() {
                    continue;
                }
                id += 1;
                row!(po, id, *prop, sid, day);
                let lines = c.r.gen_range(1..=4usize.min(items.len()));
                let first = c.r.gen_range(0..items.len());
                for l in 0..lines {
                    let item = items[(first + l) % items.len()];
                    let (p1, p2) = book[&(item, sid)];
                    let contract = if day < mid { p1 } else { p2 };
                    // 의도 데이터: 발주단가가 계약단가를 벗어난 건 약 0.8%
                    let price = if chance(&mut c.r, 0.008) { round_to(contract as f64 * c.r.gen_range(1.03..1.15), 10) } else { contract };
                    let budget = lognorm(&mut c.r, 1_600_000.0, 0.6) * demand(day);
                    row!(pl, id, l as i32 + 1, item, ((budget / price as f64) as i32).max(1), price);
                }
            }
        }
    }
    po.load(&p).await?;
    pl.load(&p).await?;
    Ok(())
}

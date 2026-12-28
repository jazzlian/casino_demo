use crate::{row, sheet::Sheet, util::*, Ctx, Customer, Emp};
use anyhow::Result;
use cbr_domain::{crypto::mask_id, labor};
use chrono::{Datelike, Duration};
use rand::{Rng, RngCore};

const SURNAMES: [(&str, f64); 14] = [
    ("김", 21.0), ("이", 15.0), ("박", 8.5), ("최", 4.7), ("정", 4.4), ("강", 2.4), ("조", 2.1),
    ("윤", 2.1), ("장", 2.0), ("임", 1.7), ("한", 1.5), ("오", 1.5), ("서", 1.5), ("신", 1.4),
];
const G1: [&str; 16] = ["민", "서", "지", "현", "수", "영", "은", "준", "도", "하", "성", "재", "예", "승", "윤", "태"];
const G2: [&str; 16] = ["준", "연", "우", "희", "진", "호", "아", "훈", "경", "빈", "원", "혁", "린", "석", "주", "미"];

/// (사업장, 부서명, 원가부문, [(직무, 인원)])
type Dept = (&'static str, &'static str, &'static str, &'static [(&'static str, usize)]);
const DEPTS: [Dept; 19] = [
    ("ICN", "테이블영업팀", "CASINO", &[("딜러", 112), ("피트매니저", 14)]),
    ("ICN", "머신영업팀", "CASINO", &[("머신담당", 18)]),
    ("ICN", "출납환전팀", "CASINO", &[("출납원", 24), ("계산원", 10)]),
    ("ICN", "안전관리팀", "CASINO", &[("안전요원", 26)]),
    ("ICN", "객실팀", "HOTEL", &[("프런트", 26), ("하우스키핑", 44)]),
    ("ICN", "식음팀", "FACILITY", &[("서비스", 40), ("조리사", 34)]),
    ("ICN", "부대시설팀", "FACILITY", &[("시설운영", 30)]),
    ("ICN", "경영지원팀", "ADMIN", &[("사무", 34)]),
    ("SEL", "테이블영업팀", "CASINO", &[("딜러", 74), ("피트매니저", 10)]),
    ("SEL", "출납환전팀", "CASINO", &[("출납원", 16), ("계산원", 8), ("머신담당", 10)]),
    ("SEL", "안전관리팀", "CASINO", &[("안전요원", 14)]),
    ("PUS", "테이블영업팀", "CASINO", &[("딜러", 34), ("피트매니저", 6)]),
    ("PUS", "출납환전팀", "CASINO", &[("출납원", 10), ("계산원", 6), ("머신담당", 6), ("안전요원", 8)]),
    ("PUS", "객실팀", "HOTEL", &[("프런트", 18), ("하우스키핑", 28)]),
    ("PUS", "식음팀", "FACILITY", &[("서비스", 26), ("조리사", 22)]),
    ("PUS", "경영지원팀", "ADMIN", &[("사무", 16)]),
    ("CJU", "테이블영업팀", "CASINO", &[("딜러", 28), ("피트매니저", 5)]),
    ("CJU", "출납환전팀", "CASINO", &[("출납원", 8), ("계산원", 4), ("머신담당", 5), ("안전요원", 6)]),
    ("CJU", "경영지원팀", "ADMIN", &[("사무", 6)]),
];

pub async fn employees(c: &mut Ctx) -> Result<()> {
    let p = c.pool.clone();
    let mut ds = Sheet::new("hr.department");
    let mut es = Sheet::new("hr.employee");
    let mut id = 1000;
    for (di, (prop, name, seg, roles)) in DEPTS.iter().enumerate() {
        let dept = di as i32 + 1;
        row!(ds, dept, *prop, *name, *seg);
        for (title, n) in roles.iter() {
            for k in 0..*n {
                id += 1;
                let grade = match (k * 10 / n, *title) {
                    (_, "피트매니저") => "과장",
                    (0, _) => "과장",
                    (1..=2, _) => "대리",
                    (3..=5, _) => "주임",
                    _ => "사원",
                };
                let contract = grade == "사원" && chance(&mut c.r, 0.3);
                let base = match grade {
                    "과장" => c.r.gen_range(480..620),
                    "대리" => c.r.gen_range(370..460),
                    "주임" => c.r.gen_range(295..360),
                    _ if contract => c.r.gen_range(217..240),
                    _ => c.r.gen_range(248..290),
                } * 10_000i64;
                let hired = c.start - Duration::days(c.r.gen_range(120..5200));
                let left = (k == n - 1 && *n > 20).then(|| c.start + Duration::days(c.r.gen_range(120..300)));
                let nm = format!("{}{}{}", weighted(&mut c.r, &SURNAMES), pick(&mut c.r, &G1), pick(&mut c.r, &G2));
                row!(es, id, format!("E{id:05}"), nm, dept, *title, grade, if contract { "CONTRACT" } else { "REGULAR" }, hired, left, base, *seg == "CASINO");
                if left.is_none() {
                    c.emps.push(Emp { id, property: prop, title });
                }
            }
        }
    }
    ds.load(&p).await?;
    es.load(&p).await?;
    let mut s = Sheet::new("hr.shift");
    row!(s, "DAY", "주간조", 6, 480, 0);
    row!(s, "SWING", "오후조", 14, 480, 60);
    row!(s, "NIGHT", "야간조", 22, 480, 420);
    row!(s, "OFFICE", "일반근무", 9, 480, 0);
    s.load(&p).await?;
    Ok(())
}

const NATIONS: [(&str, f64); 12] = [
    ("CHN", 33.0), ("JPN", 29.0), ("TWN", 9.0), ("HKG", 6.0), ("MNG", 4.0), ("THA", 4.0),
    ("USA", 4.5), ("VNM", 3.0), ("PHL", 2.5), ("SGP", 2.0), ("MYS", 1.8), ("RUS", 1.2),
];
const LAST: [(&str, &[&str]); 5] = [
    ("CHN", &["WANG", "LI", "ZHANG", "LIU", "CHEN", "YANG", "HUANG", "ZHAO", "WU", "ZHOU"]),
    ("JPN", &["SATO", "SUZUKI", "TAKAHASHI", "TANAKA", "ITO", "WATANABE", "YAMAMOTO", "NAKAMURA", "KOBAYASHI"]),
    ("KOR", &["KIM", "LEE", "PARK", "CHOI", "JUNG", "KANG", "CHO", "YOON", "JANG", "LIM"]),
    ("MNG", &["BATBAYAR", "GANBOLD", "ENKHTUYA", "TSEREN", "DORJ"]),
    ("ETC", &["SMITH", "NGUYEN", "TRAN", "SANTOS", "REYES", "TAN", "LIM", "WONG", "SOMCHAI", "IVANOV", "MILLER", "CRUZ"]),
];
const SYL: [&str; 24] = [
    "WEI", "JING", "MIN", "HUI", "LEI", "NA", "TAO", "MEI", "KEN", "YUKI", "HARU", "AKI", "SORA", "RIN", "JOON", "SEO",
    "HYUN", "ARA", "ANN", "LEO", "MAX", "IVY", "KAI", "DAN",
];
const TIERS: [&str; 5] = ["CLASSIC", "SILVER", "GOLD", "PLATINUM", "DIAMOND"];

pub async fn customers(c: &mut Ctx) -> Result<()> {
    let p = c.pool.clone();
    let mut s = Sheet::new("ir.customer (customer_id, member_no, name_en, nationality, resident_type, birth_date, gender, id_doc_enc, id_doc_hash, id_doc_mask, tier_code, marketing_yn, joined_on)");
    let mut k = Sheet::new("cmp.kyc_record (customer_id, kyc_level, verified_on, next_due_on, risk_grade, fund_source)");
    for i in 0..15_000i64 {
        let id = i + 1;
        let (nat, resident) = if i < 9_800 {
            (*weighted(&mut c.r, &NATIONS), "FOREIGN")
        } else if i < 10_000 {
            ("KOR", "OVERSEAS_KR")
        } else {
            ("KOR", "DOMESTIC")
        };
        let foreign = resident != "DOMESTIC";
        let names = LAST.iter().find(|x| x.0 == nat).unwrap_or(&LAST[4]).1;
        let name = format!("{} {}{}", pick(&mut c.r, names), pick(&mut c.r, &SYL), pick(&mut c.r, &SYL));
        let birth = d(1950 + c.r.gen_range(0..56), c.r.gen_range(1..13), c.r.gen_range(1..29));
        let gender = if chance(&mut c.r, 0.56) { 'M' } else { 'F' };
        let tier = *weighted(&mut c.r, &[(1usize, 0.60), (2, 0.25), (3, 0.10), (4, 0.04), (5, 0.01)]);
        let joined = c.start - Duration::days(c.r.gen_range(1..1800));
        // ZZ 로 시작하는 가상 여권번호(실제 발급되지 않는 형식)
        let doc = foreign.then(|| format!("ZZ{:07}", 1_000_000 + i * 577));
        let mut nonce = [0u8; 12];
        c.r.fill_bytes(&mut nonce);
        row!(s, id, format!("CB{:08}", 10_000_000 + id), name, nat, resident, birth, gender,
            doc.as_ref().map(|x| c.cipher.encrypt(x, nonce)), doc.as_ref().map(|x| c.cipher.blind_index(x)), doc.as_ref().map(|x| mask_id(x)),
            TIERS[tier - 1], chance(&mut c.r, 0.55), joined);
        let casino = (foreign && chance(&mut c.r, 0.7)).then(|| *weighted(&mut c.r, &[(0usize, 0.46), (1, 0.32), (2, 0.12), (3, 0.10)]));
        if foreign && (casino.is_some() || chance(&mut c.r, 0.25)) {
            let risk = if tier >= 4 || chance(&mut c.r, 0.02) { "HIGH" } else if tier == 3 { "MID" } else { "LOW" };
            // 카지노 이용 고객의 고객확인은 기간 시작 전에 끝나 있고, 미이용 고객 중 일부는 재확인기한이 지났다
            let (on, due) = if casino.is_some() {
                let on = c.start - Duration::days(c.r.gen_range(1..5));
                (on, labor_safe_due(risk, on, c))
            } else {
                let due = c.asof - Duration::days(c.r.gen_range(-200..60));
                (due - Duration::days(1095), due)
            };
            let edd = risk == "HIGH";
            let src = edd.then(|| *pick(&mut c.r, &["사업소득", "근로소득", "투자소득", "부동산매각대금", "상속"]));
            row!(k, id, if edd { "EDD" } else { "CDD" }, on, due, risk, src);
        }
        c.customers.push(Customer { id, foreign, tier, joined, nationality: nat, casino });
    }
    s.load(&p).await?;
    k.load(&p).await?;

    let mut s = Sheet::new("cmp.exclusion (customer_id, reason, start_on, end_on)");
    for i in 0..40 {
        // 카지노 미이용 고객에서 뽑아 과거 입장기록과 충돌하지 않게 한다
        let pool: Vec<i64> = c.customers.iter().filter(|x| x.foreign && x.casino.is_none()).map(|x| x.id).collect();
        let cust = pool[i * 37];
        let from = c.asof - Duration::days(c.r.gen_range(10..300));
        let reason = *weighted(&mut c.r, &[("SELF", 0.45), ("FAMILY", 0.15), ("MISCONDUCT", 0.25), ("AML", 0.15)]);
        row!(s, cust, reason, from, (reason != "AML").then(|| from + Duration::days(365)));
    }
    s.load(&p).await?;
    Ok(())
}
/// 재확인기한이 데이터 기간 안에 끝나지 않도록 한 영업일 이상 여유를 둔다
fn labor_safe_due(risk: &str, on: chrono::NaiveDate, c: &Ctx) -> chrono::NaiveDate {
    cbr_domain::aml::next_kyc_due(risk, on).max(c.asof + Duration::days(7))
}

pub async fn labor(c: &mut Ctx) -> Result<()> {
    let p = c.pool.clone();
    let rows: Vec<(i32, String, String, i64, Option<chrono::NaiveDate>)> = sqlx::query_as(
        "SELECT e.emp_id, e.job_title, d.segment, e.base_salary, e.left_on FROM hr.employee e JOIN hr.department d USING (dept_id) ORDER BY 1",
    )
    .fetch_all(&p)
    .await?;
    let mut a = Sheet::new("hr.attendance");
    let mut pay = Sheet::new("hr.payroll (emp_id, pay_month, base_pay, overtime_pay, night_pay, deduction)");
    let mut tr = Sheet::new("hr.training (emp_id, course_code, completed_on, valid_until)");
    // 주 52시간 초과 점검용 의도 데이터: 12명, 기간 끝에서 2~10주 전의 한 주
    let over: Vec<i32> = (0..12).map(|i| rows[i * 53 + 7].0).collect();
    let monday = c.asof - Duration::days(c.asof.weekday().num_days_from_monday() as i64);
    for (idx, (emp, title, seg, base, left)) in rows.iter().enumerate() {
        let office = seg == "ADMIN";
        let bad_week = over.iter().position(|x| x == emp).map(|k| monday - Duration::days(7 * (2 + k as i64 % 9)));
        let last = left.map_or(c.asof, |l| l.min(c.asof));
        let mut day = c.start;
        let (mut ot_m, mut night_m) = (0i64, 0i64);
        while day <= last {
            let wd = day.weekday().num_days_from_monday() as usize;
            let bad = bad_week.is_some_and(|m| day >= m && day < m + Duration::days(7));
            let off = if office { wd >= 5 } else { let o = (wd + idx) % 7; o >= 5 };
            let off = if bad { (wd + idx) % 7 == 6 } else { off };
            if !off && !chance(&mut c.r, 0.045) || bad && !off {
                let shift = if office { 3 } else if title == "조리사" || title == "하우스키핑" { idx % 2 } else { (idx + day.month() as usize) % 3 };
                let (code, start, night) = [("DAY", 6, 0), ("SWING", 14, 60), ("NIGHT", 22, 420), ("OFFICE", 9, 0)][shift];
                let ot = if bad { 120 } else if chance(&mut c.r, 0.14) { c.r.gen_range(1..5) * 30 } else { 0 };
                let night = night + if code == "SWING" { ot } else { 0 };
                let jitter = c.r.gen_range(-14..1);
                row!(a, *emp, day, code, at(day, start * 60 + jitter, 0), at(day, start * 60 + 540 + ot as i64 + c.r.gen_range(0..10), 0), 480, ot, night);
                ot_m += ot as i64;
                night_m += night as i64;
            }
            let next = day + Duration::days(1);
            if next.day() == 1 {
                let (o, n) = (labor::overtime_pay(*base, ot_m), labor::night_pay(*base, night_m));
                let gross = base + o + n;
                // 간이 공제: 사회보험 약 9.7% + 소득세 간이(누진 근사)
                let tax = gross * if gross > 5_000_000 { 7 } else if gross > 3_500_000 { 4 } else { 2 } / 100;
                row!(pay, *emp, month_start(day), *base, o, n, gross * 97 / 1000 + tax);
                (ot_m, night_m) = (0, 0);
            }
            day = next;
        }
        let courses: &[&str] = if seg == "CASINO" { &["AML", "RESPONSIBLE", "SAFETY", "HARASS", "PRIVACY"] } else { &["SAFETY", "HARASS", "PRIVACY"] };
        for course in courses {
            let on = c.asof - Duration::days(if chance(&mut c.r, 0.05) { c.r.gen_range(366..430) } else { c.r.gen_range(5..350) });
            row!(tr, *emp, *course, on, on + Duration::days(365));
        }
    }
    a.load(&p).await?;
    pay.load(&p).await?;
    tr.load(&p).await?;
    Ok(())
}

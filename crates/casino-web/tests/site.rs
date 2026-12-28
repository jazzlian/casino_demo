//! 실제 데이터베이스에 대고 사이트를 돌려 보는 시험.
//!
//! `CASINO_TEST_DB` 에 시험용 데이터베이스 이름을 넣었을 때만 돌아간다. 접속 정보는 PGHOST 등을 따른다.
//! 예약과 거래를 실제로 만들고 영업일도 넘기므로, 지워도 되는 데이터베이스를 쓴다.
//!
//! ```text
//! casino build -s 0.02 -d casino_test --drop
//! CASINO_TEST_DB=casino_test cargo test -p casino-web --test site
//! ```

mod browser;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::atomic::{AtomicU32, Ordering};

use axum::http::StatusCode;
use browser::{Browser, Fields, Site, fields, site};
use casino_web::domain::integration;
use chrono::{Datelike, Days, NaiveDate};

const PASSWORD: &str = "test-cloud-2026";

/// 시험마다 겹치지 않는 번호
fn unique() -> String {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).expect("시각").as_millis() % 100_000_000;
    format!("{now}{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

async fn number(site: &Site, sql: &str, id: i64) -> i64 {
    site.db()
        .await
        .query_one(&format!("SELECT ({sql})::bigint FROM (SELECT $1::bigint AS id) x"), &[&id])
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e:?}"))
        .get(0)
}

async fn text(site: &Site, sql: &str, id: i64) -> String {
    site.db()
        .await
        .query_one(&format!("SELECT ({sql})::text FROM (SELECT $1::bigint AS id) x"), &[&id])
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e:?}"))
        .get::<_, Option<String>>(0)
        .unwrap_or_default()
}

/// 조건에 맞는 첫 번째 번호
async fn find(site: &Site, sql: &str) -> i64 {
    site.db()
        .await
        .query_opt(&format!("SELECT v::bigint FROM ({sql} LIMIT 1) x(v)"), &[])
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e:?}"))
        .unwrap_or_else(|| panic!("찾는 자료가 없습니다: {sql}"))
        .get(0)
}

async fn today(site: &Site) -> NaiveDate {
    site.state.today().await.expect("영업일")
}

async fn staff(site: &Site, role: &str) -> Browser {
    let mut b = site.browser();
    let page = b.enter_as(role).await;
    assert_eq!(page.path, "/staff", "{role} {} {}", page.status, page.problem());
    b
}

/// 새 고객으로 가입하고 로그인된 브라우저를 돌려준다
async fn join(site: &Site, name: &str) -> (Browser, String, i64) {
    let mut b = site.browser();
    let login = format!("t{}", unique());
    let form = b.get("/join").await;
    let page = b
        .submit(
            &form,
            "/join",
            &[
                ("name", name),
                ("birth", "1990-04-05"),
                ("gender", "F"),
                ("mobile", "010-0123-4567"),
                ("email", "test@example.com"),
                ("login_id", &login),
                ("password", PASSWORD),
                ("password2", PASSWORD),
                ("agree_privacy", "Y"),
            ],
        )
        .await;
    assert!(b.cookies.contains_key("cb_session"), "가입 실패: {}", page.problem());
    let id = site
        .db()
        .await
        .query_one("SELECT customer_id FROM digital.online_account WHERE login_id = $1", &[&login])
        .await
        .expect("새 계정")
        .get(0);
    (b, login, id)
}

/// 하루를 마감하고 다음 날을 연다
async fn close_day(site: &Site) {
    let before = today(site).await;
    let mut it = staff(site, "IT_OPS").await;
    let page = it.get("/staff/day-close").await;
    let done = it.submit(&page, "/staff/day-close", &[("days", "1")]).await;
    assert!(done.flash().contains("마감"), "{before} 마감 실패: {} {}", done.status, done.problem());
    assert_eq!(today(site).await, before + Days::new(1));
}

/// 앞 시험이 마감을 시작해 두었으면 새 영업일로 넘긴다
async fn open_day(site: &Site) {
    let busy = "SELECT (SELECT count(*) FROM casino.casino_day WHERE business_date = common.fn_business_date() AND close_status <> '01') + (SELECT count(*) FROM hotel.night_audit WHERE business_date = common.fn_business_date() AND started_at IS NOT NULL)";
    if number(site, busy, 0).await > 0 {
        close_day(site).await;
    }
}

/// 첫 답이 늦어 다시 보내야 하는 전문도 있다. 다음 시도 시각을 당겨 끝까지 보낸다
async fn deliver(site: &Site) {
    for _ in 0..3 {
        integration::drain(&site.state).await.expect("전송");
        site.db()
            .await
            .execute("UPDATE integration.message SET next_attempt_at = now() WHERE message_status = '03'", &[])
            .await
            .expect("재시도");
    }
}

/// 여권을 보고 새 외국인 고객을 등록한다. 입장 판정 화면까지 온다
async fn register(site: &Site) -> (Browser, i64) {
    let mut entry = staff(site, "ENTRY").await;
    let form = entry.get("/staff/admission/new?p=ICN").await;
    let no = format!("ZZ{}", unique());
    let page = entry
        .submit(
            &form,
            "/staff/admission/new",
            &[
                ("name", "TEST ALPHA"),
                ("country", "JPN"),
                ("birth", "1990-01-01"),
                ("gender", "F"),
                ("document_type", "01"),
                ("document_no", &no),
                ("expiry", "2032-01-01"),
                ("consent", "Y"),
            ],
        )
        .await;
    let id = page.id_after("/staff/admission/");
    let row = site
        .db()
        .await
        .query_one("SELECT document_no_enc, document_no_masked FROM customer.identity_document WHERE customer_id = $1", &[&id])
        .await
        .expect("신분증");
    let (sealed, masked): (Vec<u8>, String) = (row.get(0), row.get(1));
    assert!(!String::from_utf8_lossy(&sealed).contains(&no) && masked != no, "신분증 번호가 그대로 저장되었습니다");
    (entry, id)
}

// ---------------------------------------------------------------------------
// 화면
// ---------------------------------------------------------------------------

#[tokio::test]
async fn every_public_page_opens() {
    let Some(site) = site(true).await else { return };
    let mut b = site.browser();
    let mut paths: Vec<String> =
        ["/", "/rooms", "/facilities", "/membership", "/casino", "/support", "/login", "/join", "/staff/login"].map(String::from).to_vec();
    let c = site.db().await;
    paths.extend(
        c.query("SELECT room_type_id FROM hotel.room_type", &[])
            .await
            .expect("객실유형")
            .iter()
            .map(|r| format!("/rooms/{}", r.get::<_, i32>(0))),
    );
    paths.extend(
        c.query("SELECT notice_id FROM digital.notice", &[])
            .await
            .expect("공지")
            .iter()
            .map(|r| format!("/notices/{}", r.get::<_, i32>(0))),
    );
    for path in &paths {
        let page = b.get(path).await;
        assert_eq!(page.status, StatusCode::OK, "{path}");
        assert!(page.body.contains("클라우드브로리조트") && !page.body.contains(" style="), "{path}");
        let header = |name: &str| page.headers.get(name).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
        assert!(header("content-security-policy").contains("frame-ancestors 'none'"), "{path}");
        assert_eq!((header("x-content-type-options").as_str(), header("cache-control").as_str()), ("nosniff", "no-store"), "{path}");
    }
    assert_eq!(b.get("/rooms/999").await.status, StatusCode::NOT_FOUND);
    assert_eq!(b.get("/no-such-page").await.status, StatusCode::NOT_FOUND);
    // 엉뚱한 입력에도 서버 오류를 내지 않는다
    for bad in [
        "/rooms?from=x&to=y&guests=-3",
        "/rooms/1?from=2027-01-10&to=2027-01-01&guests=99&month=2099-13",
        "/rooms?p=ZZZ&from=1999-01-01&to=1999-01-02&guests=2",
        "/rooms/1?month=0001-01",
    ] {
        let page = b.get(bad).await;
        assert!(!page.status.is_server_error(), "{bad}: {}", page.status);
    }
}

/// 번호와 날짜를 지운 주소 모양
fn shape(path: &str) -> String {
    let plain = path.split(['?', '#']).next().unwrap_or("");
    plain
        .split('/')
        .map(|s| if !s.is_empty() && s.chars().all(|c| c.is_ascii_digit() || c == '-') { "N" } else { s })
        .collect::<Vec<_>>()
        .join("/")
}

/// 역할마다 화면에 보이는 모든 링크를 따라가 본다. 메뉴에 보이는데 열 수 없는 화면이 있으면 안 된다
#[tokio::test]
async fn every_link_leads_somewhere() {
    let Some(site) = site(true).await else { return };
    let roles = [
        "EXECUTIVE",
        "CASINO_MANAGER",
        "PIT",
        "COUNT",
        "CAGE",
        "ENTRY",
        "HOST",
        "FRONT",
        "NIGHT_AUDIT",
        "SURVEILLANCE",
        "COMPLIANCE",
        "PURCHASE",
        "HR",
        "IT_OPS",
    ];
    let mut shapes = BTreeSet::new();
    // 마감을 여러 번 한 데이터베이스에는 '지금 묵고 있는 고객' 같은 체험 고객이 없는 날도 있다
    let login = site.browser().get("/login").await;
    let personas: Vec<&str> =
        ["1", "2", "3", "4", "5"].into_iter().filter(|p| login.body.contains(&format!("name=\"persona\" value=\"{p}\""))).collect();
    assert!(personas.len() >= 3, "체험 고객 {personas:?}");
    for who in roles.iter().map(|r| (true, *r)).chain(personas.iter().map(|p| (false, *p))) {
        let mut b = site.browser();
        let first = if who.0 { b.enter_as(who.1).await } else { b.post("/login/demo", &fields(&[("persona", who.1)])).await };
        assert!(first.status.is_success(), "{who:?} {}", first.status);
        let mut seen: BTreeMap<String, u32> = BTreeMap::new();
        let mut done = BTreeSet::new();
        let mut queue: VecDeque<String> = if who.0 { ["/staff".to_string()].into() } else { ["/".to_string(), "/my".into()].into() };
        while let Some(link) = queue.pop_front() {
            let path = link.split('#').next().unwrap_or("").to_string();
            if path.starts_with("/staff") != who.0 || !done.insert(path.clone()) {
                continue;
            }
            let n = seen.entry(shape(&path)).or_default();
            *n += 1;
            if *n > 3 {
                continue;
            }
            let page = b.get(&path).await;
            assert!(page.status.is_success(), "{who:?} {path}: {} {}", page.status, page.problem());
            assert!(!page.body.contains(" style="), "{who:?} {path}: 인라인 스타일");
            let base = path.split('?').next().unwrap_or("").to_string();
            queue.extend(
                page.links()
                    .into_iter()
                    .filter_map(|l| if l.starts_with('?') { Some(format!("{base}{l}")) } else { l.starts_with('/').then_some(l) }),
            );
        }
        shapes.extend(seen.into_keys());
    }
    assert!(shapes.len() >= 65, "연 화면이 줄었습니다: {} {shapes:?}", shapes.len());
}

// ---------------------------------------------------------------------------
// 고객
// ---------------------------------------------------------------------------

#[tokio::test]
async fn a_guest_books_asks_and_cancels() {
    let Some(site) = site(true).await else { return };
    let (mut b, _, customer) = join(&site, "시험예약").await;
    let day = today(&site).await;
    let (from, to) = (day + Days::new(40), day + Days::new(42));
    let list = b.get(&format!("/rooms?from={from}&to={to}&guests=2")).await;
    let link = list.link("/rooms/").unwrap_or_else(|| panic!("빈 객실이 없습니다: {}", list.problem()));
    let page = b.get(&link).await;
    let action = format!("{}/book", link.split('?').next().unwrap());
    let refused = b.submit(&page, &action, &[]).await;
    assert!(refused.problem().contains("동의"), "{}", refused.problem());
    let booked = b.submit(&page, &action, &[("agree", "Y"), ("note", "높은 층 <b>부탁</b>")]).await;
    assert!(booked.flash().contains("예약했습니다"), "{} {}", booked.status, booked.problem());
    assert!(booked.body.contains("&#60;b&#62;") && !booked.body.contains("<b>부탁"), "요청사항은 글자 그대로 보인다");
    let id = booked.id_after("/my/reservations/");
    // 클래식 회원 5% 할인을 박마다 100원 단위로 반올림해 더한 값이다
    let expected = "SELECT sum(round(c.rate_amount * 0.95, -2)) FROM hotel.reservation r JOIN hotel.rate_calendar c ON c.room_type_id = r.room_type_id AND c.stay_date >= r.arrival_date AND c.stay_date < r.departure_date WHERE r.reservation_id = id";
    assert_eq!(
        number(&site, "SELECT room_amount FROM hotel.reservation WHERE reservation_id = id", id).await,
        number(&site, expected, id).await
    );
    assert_eq!(
        text(&site, "SELECT channel_code || reservation_status || customer_id FROM hotel.reservation WHERE reservation_id = id", id).await,
        format!("0101{customer}")
    );
    let twice = b.submit(&page, &action, &[("agree", "Y")]).await;
    assert!(twice.problem().contains("이미 있습니다"), "{}", twice.problem());
    // 취소는 한 번만 된다
    let cancel = format!("/my/reservations/{id}/cancel");
    assert!(b.submit(&booked, &cancel, &[]).await.flash().contains("취소했습니다"));
    assert_eq!(b.post(&cancel, &Fields::new()).await.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(text(&site, "SELECT reservation_status FROM hotel.reservation WHERE reservation_id = id", id).await, "04");

    // 문의를 남기면 고객 관리 직원이 답한다
    let page = b.get("/my/inquiries").await;
    assert!(
        b.submit(&page, "/my/inquiries", &[("title", "늦은 체크인"), ("body", "밤 11시에 도착합니다.")]).await.flash().contains("등록")
    );
    let inquiry = number(&site, "SELECT max(inquiry_id) FROM digital.inquiry WHERE customer_id = id", customer).await;
    let mut host = staff(&site, "HOST").await;
    let path = format!("/staff/inquiries/{inquiry}");
    let page = host.get(&path).await;
    assert!(host.submit(&page, &path, &[("answer", "프런트는 밤새 열려 있습니다.")]).await.flash().contains("답변"));
    assert_eq!(host.post(&path, &fields(&[("answer", "두 번째")])).await.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(b.get("/my/inquiries").await.body.contains("프런트는 밤새 열려 있습니다."));

    // 마케팅 동의를 바꾸면 이력이 한 줄 쌓인다
    let page = b.get("/my/profile").await;
    assert!(b.submit(&page, "/my/profile/contact", &[("mobile", "+81-90-1234-5678"), ("marketing", "Y")]).await.flash().contains("저장"));
    assert_eq!(number(&site, "SELECT count(*) FROM customer.consent WHERE customer_id = id AND consent_type = '02'", customer).await, 2);
}

/// 마지막 한 실을 여럿이 동시에 눌러도 한 사람만 예약된다
#[tokio::test]
async fn the_last_room_is_sold_once() {
    let Some(site) = site(true).await else { return };
    let day = today(&site).await;
    // 한 실만 남은 날을 만든다: 풀 빌라처럼 적은 유형에서 남은 수만큼 먼저 예약한다
    let room_type = find(&site, "SELECT room_type_id FROM hotel.room WHERE room_status <> '04' GROUP BY 1 ORDER BY count(*), 1").await;
    let mut offset = 70;
    let (from, to, left) = loop {
        let from = day + Days::new(offset);
        let sql = format!(
            "SELECT (SELECT count(*) FROM hotel.room WHERE room_type_id = id AND room_status <> '04') - (SELECT count(*) FROM hotel.reservation WHERE room_type_id = id AND reservation_status IN ('01','02') AND arrival_date <= DATE '{from}' AND departure_date > DATE '{from}')"
        );
        let left = number(&site, &sql, room_type).await;
        if left >= 1 {
            break (from, from + Days::new(1), left);
        }
        offset += 1;
    };
    let mut buyers = Vec::new();
    for n in 0..left + 3 {
        buyers.push(join(&site, &format!("동시{n}")).await.0);
    }
    let action = format!("/rooms/{room_type}/book");
    let form = fields(&[("from", &from.to_string()), ("to", &to.to_string()), ("guests", "1"), ("agree", "Y")]);
    let results = futures_util::future::join_all(buyers.iter_mut().map(|b| b.post(&action, &form))).await;
    let sold = results.iter().filter(|p| p.flash().contains("예약했습니다")).count() as i64;
    assert_eq!(sold, left, "{:?}", results.iter().map(|p| p.problem()).collect::<Vec<_>>());
    assert!(results.iter().filter(|p| p.flash().is_empty()).all(|p| p.problem().contains("마지막 객실")));
}

// ---------------------------------------------------------------------------
// 호텔
// ---------------------------------------------------------------------------

#[tokio::test]
async fn a_stay_runs_from_check_in_to_check_out() {
    let Some(site) = site(true).await else { return };
    open_day(&site).await;
    let mut desk = staff(&site, "EXECUTIVE").await;
    // 이틀 넘게 묵을 도착 예정 손님
    let id = find(&site, "SELECT r.reservation_id FROM hotel.reservation r WHERE r.reservation_status = '01' AND r.arrival_date = common.fn_business_date() AND r.departure_date >= common.fn_business_date() + 2 AND r.comp_id IS NULL AND EXISTS (SELECT 1 FROM hotel.room x WHERE x.room_type_id = r.room_type_id AND x.room_status IN ('01','02')) ORDER BY 1").await;
    let dirty = site.db().await.query("SELECT x.room_id FROM hotel.room x JOIN hotel.reservation r USING (room_type_id) WHERE r.reservation_id = $1 AND x.room_status = '02'", &[&id]).await.expect("객실");
    for room in &dirty {
        let done = desk.post(&format!("/staff/hotel/rooms/{}", room.get::<_, i32>(0)), &fields(&[("action", "ready")])).await;
        assert!(done.flash().contains("바로 입실"), "{}", done.problem());
    }
    let page = desk.get(&format!("/staff/hotel/reservations/{id}")).await;
    let action = format!("/staff/hotel/reservations/{id}/check-in");
    let stayed = desk.submit(&page, &action, &[]).await;
    assert!(stayed.flash().contains("입실"), "{} {}", stayed.status, stayed.problem());
    assert_eq!(desk.post(&action, &page.form(&action)).await.status, StatusCode::UNPROCESSABLE_ENTITY, "두 번 입실할 수 없다");
    let stay = number(&site, "SELECT stay_id FROM hotel.stay WHERE reservation_id = id", id).await;
    let at = |what: &str| format!("/staff/hotel/stays/{stay}/{what}");
    let balance = "SELECT COALESCE(sum(l.amount), 0) FROM hotel.folio f JOIN hotel.folio_line l USING (folio_id) WHERE f.stay_id = id";

    let page = desk.get(&format!("/staff/hotel/stays/{stay}")).await;
    let page = desk.submit(&page, &at("charge"), &[("description", "미니바"), ("amount", "10,000")]).await;
    assert!(page.flash().contains("올렸습니다"), "{}", page.problem());
    assert_eq!(number(&site, balance, stay).await, 11_000, "부가세 10%를 더한다");
    assert!(desk.submit(&page, &at("check-out"), &[]).await.problem().contains("11,000원"), "받지 않은 금액이 있으면 나갈 수 없다");
    assert!(desk.submit(&page, &at("pay"), &[("amount", "20000")]).await.problem().contains("11,000원"), "더 받을 수 없다");
    let page = desk.submit(&page, &at("pay"), &[("method", "11"), ("amount", "11,000")]).await;
    assert!(page.flash().contains("결제"), "{}", page.problem());
    assert!(desk.submit(&page, &at("check-out"), &[]).await.problem().contains("오늘 들어온"));

    // 야간감사가 하룻밤 객실료를 올린다
    close_day(&site).await;
    let night = "SELECT hotel.fn_night_rate(r.room_type_id, s.check_in_date, r.discount_rate) FROM hotel.stay s JOIN hotel.reservation r USING (reservation_id) WHERE s.stay_id = id";
    let rate = number(&site, night, stay).await;
    let posted = number(
        &site,
        "SELECT sum(l.net_amount) FROM hotel.folio f JOIN hotel.folio_line l USING (folio_id) WHERE f.stay_id = id AND l.line_type = '01'",
        stay,
    )
    .await;
    assert_eq!(posted, rate);
    let page = desk.get(&format!("/staff/hotel/stays/{stay}")).await;
    let page = desk.submit(&page, &at("pay"), &[]).await;
    assert!(page.flash().contains("결제"), "{}", page.problem());
    let left = desk.submit(&page, &at("check-out"), &[]).await;
    assert!(left.flash().contains("퇴실"), "{}", left.problem());
    assert_eq!(number(&site, balance, stay).await, 0);
    let after = "SELECT s.stay_status || f.folio_status || r.reservation_status || m.room_status FROM hotel.stay s JOIN hotel.folio f USING (stay_id) JOIN hotel.reservation r ON r.reservation_id = s.reservation_id JOIN hotel.room m USING (room_id) WHERE s.stay_id = id";
    assert_eq!(text(&site, after, stay).await, "02020302", "투숙·계정·예약·객실 상태");
}

#[tokio::test]
async fn a_walk_in_guest_is_registered_at_the_desk() {
    let Some(site) = site(true).await else { return };
    open_day(&site).await;
    let mut desk = staff(&site, "FRONT").await;
    // 객실이 넉넉한 두 달 뒤
    let day = today(&site).await + Days::new(63);
    let until = day + Days::new(2);
    let ask = |who: &str| format!("/staff/hotel/reservations/new?p=ICN&customer={}&from={day}&to={until}&guests=2", who.replace(' ', "+"));
    let name = format!("DOE {}", unique().to_uppercase());

    let page = desk.get(&ask(&name)).await;
    assert!(page.problem().contains("처음 온 손님"), "{} {}", page.status, page.problem());
    let action = "/staff/hotel/guests";
    let person = [
        ("name", name.as_str()),
        ("country", "USA"),
        ("birth", "1988-04-05"),
        ("gender", "F"),
        ("mobile", "+81 9012345678"),
        ("consent", "Y"),
    ];
    let with = |key: &'static str, value: &'static str| person.map(|(k, v)| if k == key { (k, value) } else { (k, v) });
    assert!(desk.submit(&page, action, &with("mobile", "12")).await.problem().contains("연락처"));
    assert!(desk.submit(&page, action, &with("birth", "2015-01-01")).await.problem().contains("19세"));
    assert!(desk.submit(&page, action, &with("consent", "")).await.problem().contains("동의"));
    let choose = desk.submit(&page, action, &person).await;
    assert!(choose.flash().contains("등록했습니다"), "{} {}", choose.status, choose.problem());
    assert!(choose.body.contains(&format!("{name}님께")), "바로 객실을 고른다");

    let guest = find(&site, &format!("SELECT customer_id FROM customer.customer WHERE customer_name = '{name}' AND casino_yn = 'N' AND customer_id NOT IN (SELECT customer_id FROM customer.membership)")).await;
    let room = find(&site, "SELECT room_type_id::bigint FROM hotel.room_type WHERE property_code = 'ICN' ORDER BY sort_order").await;
    let order = fields(&[
        ("customer_id", &guest.to_string()),
        ("room_type", &room.to_string()),
        ("from", &day.to_string()),
        ("to", &until.to_string()),
        ("guests", "2"),
    ]);
    let booked = desk.post("/staff/hotel/reservations/new", &order).await;
    assert!(booked.flash().contains("예약했습니다"), "{} {}", booked.status, booked.problem());

    // 같은 사람을 다시 등록하면 새로 만들지 않고 그 고객을 쓴다
    let again = desk.submit(&page, action, &person).await;
    assert!(again.body.contains(&format!("{name}님께")), "{}", again.problem());
    let same = site.db().await.query_one("SELECT count(*) FROM customer.customer WHERE customer_name = $1", &[&name]).await.expect("고객");
    assert_eq!(same.get::<_, i64>(0), 1);

    // 같은 이름이 여럿이면 고르게 하고, 연락처는 가린다
    let sql = "SELECT customer_name FROM customer.customer WHERE mobile_no IS NOT NULL AND customer_status <> '03' GROUP BY 1 HAVING count(*) > 1 ORDER BY count(*) DESC, 1 LIMIT 1";
    let common: String = site.db().await.query_one(sql, &[]).await.expect("이름").get(0);
    let list = desk.get(&ask(&common)).await;
    assert!(list.body.contains("손님을 골라 주세요") && list.body.contains("****"), "{common} {}", list.problem());
}

#[tokio::test]
async fn the_night_audit_closes_the_hotel_day() {
    let Some(site) = site(true).await else { return };
    open_day(&site).await;
    let mut auditor = staff(&site, "NIGHT_AUDIT").await;
    let page = auditor.get("/staff/night-audit/ICN").await;
    let early = auditor.post("/staff/night-audit/ICN/finish", &Fields::new()).await;
    assert!(early.problem().contains("먼저 시작"), "{}", early.problem());
    let page = auditor.submit(&page, "/staff/night-audit/ICN/start", &[]).await;
    assert!(page.flash().contains("감사를 시작"), "{} {}", page.status, page.problem());
    // 두 창에서 동시에 끝내도 한 번만 처리한다
    let mut other = auditor.clone();
    let finish = "/staff/night-audit/ICN/finish";
    let (x, y) = tokio::join!(auditor.submit(&page, finish, &[]), other.submit(&page, finish, &[]));
    let done = [&x, &y].iter().filter(|p| p.flash().contains("마쳤습니다")).count();
    assert_eq!(done, 1, "{} / {}", x.problem(), y.problem());
    let day = today(&site).await;
    let sum = |what: &str| {
        format!(
            "SELECT {what} FROM hotel.night_audit a JOIN hotel.hotel_day h USING (property_code, business_date) WHERE a.property_code = 'ICN' AND a.business_date = DATE '{day}'"
        )
    };
    assert_eq!(number(&site, &sum("(a.audit_status = '02')::int"), 0).await, 1);
    let posted = format!(
        "SELECT sum(net_amount) FROM hotel.folio_line WHERE property_code = 'ICN' AND business_date = DATE '{day}' AND line_type = '01'"
    );
    assert_eq!(number(&site, &sum("h.room_revenue"), 0).await, number(&site, &posted, 0).await, "실적의 객실매출은 올린 객실료와 같다");
    assert_eq!(
        number(&site, &sum("h.rooms_sold"), 0).await,
        number(&site, "SELECT count(*) FROM hotel.stay WHERE property_code = 'ICN' AND stay_status = '01'", 0).await
    );
    assert_eq!(number(&site, "SELECT count(*) FROM hotel.night_audit_step s JOIN hotel.night_audit a USING (audit_id) WHERE a.property_code = 'ICN' AND a.business_date = common.fn_business_date()", 0).await, 7);
    // 마친 뒤에는 오늘 고객계정에 더 올릴 수 없다
    let stay = find(&site, "SELECT stay_id FROM hotel.stay WHERE property_code = 'ICN' AND stay_status = '01'").await;
    let late = auditor.post(&format!("/staff/hotel/stays/{stay}/charge"), &fields(&[("description", "미니바"), ("amount", "10000")])).await;
    assert!(late.problem().contains("야간감사를 마친"), "{}", late.problem());
    assert_eq!(auditor.get(&format!("/staff/night-audit/ICN/{day}")).await.status, StatusCode::OK);
}

// ---------------------------------------------------------------------------
// 카지노
// ---------------------------------------------------------------------------

#[tokio::test]
async fn the_door_and_the_cage_follow_the_rules() {
    let Some(site) = site(true).await else { return };
    open_day(&site).await;
    let (mut entry, guest) = register(&site).await;
    let show = format!("/staff/admission/{guest}?p=ICN");
    let page = entry.get(&show).await;
    let mut cage = staff(&site, "CAGE").await;
    let desk = format!("/staff/cage/customers/{guest}");
    // 입장 기록이 없으면 거래할 수 없다
    let early = cage.post(&format!("{desk}/chips"), &fields(&[("p", "ICN"), ("txn_type", "07"), ("amount", "1000000")])).await;
    assert!(early.problem().contains("입장한 기록이 없는"), "{}", early.problem());
    assert!(entry.submit(&page, &format!("/staff/admission/{guest}"), &[]).await.flash().contains("입장을 기록"));

    let page = cage.get(&format!("{desk}?p=ICN")).await;
    let done = cage.submit(&page, &format!("{desk}/exchange"), &[("txn_type", "01"), ("currency", "USD"), ("foreign", "1,000")]).await;
    assert!(done.flash().contains("환전"), "{}", done.problem());
    // 300만원부터는 고객확인을 해야 한다
    let chips = format!("{desk}/chips");
    let refused = cage.submit(&page, &chips, &[("txn_type", "07"), ("amount", "3,000,000")]).await;
    assert!(refused.problem().contains("고객확인"), "{}", refused.problem());
    assert!(cage.submit(&page, &chips, &[("txn_type", "07"), ("amount", "2,990,000")]).await.flash().contains("칩스 거래"));
    let big = cage.submit(&page, &chips, &[("txn_type", "07"), ("amount", "7,010,000"), ("kyc", "Y")]).await;
    assert!(big.flash().contains("칩스 거래") && big.body.contains("CTR 대상"), "{}", big.problem());
    assert!(!cage.submit(&page, &chips, &[("txn_type", "03"), ("amount", "12345")]).await.problem().is_empty(), "1만원 단위가 아니다");

    // 19세 미만은 등록조차 되지 않는다. 돌려보낸 일만 남긴다
    let form = entry.get("/staff/admission/new?p=ICN").await;
    let young = [
        ("name", "TEST BRAVO"),
        ("country", "JPN"),
        ("birth", "2010-01-01"),
        ("gender", "M"),
        ("document_type", "01"),
        ("document_no", "ZZ9999999"),
        ("expiry", "2032-01-01"),
        ("consent", "Y"),
    ];
    assert!(entry.submit(&form, "/staff/admission/new", &young).await.problem().contains("19세 미만"));
    let page = entry.get("/staff/admission?p=ICN").await;
    let turned = "SELECT count(*) FROM casino.admission WHERE property_code = 'ICN' AND business_date = common.fn_business_date() AND deny_reason = '03' AND customer_id IS NULL";
    let before = number(&site, turned, 0).await;
    assert!(
        entry.submit(&page, "/staff/admission/turn-away", &[("reason", "03"), ("country", "JPN")]).await.flash().contains("거절을 기록")
    );
    assert_eq!(number(&site, turned, 0).await, before + 1);
    // 국내 거주자와 출입제한자는 들어갈 수 없다. 거절도 기록한다
    let local = find(&site, "SELECT customer_id FROM customer.customer WHERE resident_type = '03' ORDER BY 1").await;
    let barred = find(&site, "SELECT e.customer_id FROM customer.exclusion e JOIN customer.customer c USING (customer_id) WHERE e.exclusion_status = '01' AND e.property_code IS NULL AND e.start_date < common.fn_business_date() AND COALESCE(e.end_date, DATE 'infinity') > common.fn_business_date() + 30 AND c.casino_yn = 'Y' ORDER BY 1").await;
    let alerts = "SELECT count(*) FROM surveillance.alert WHERE customer_id = id AND alert_type = '01' AND business_date = common.fn_business_date()";
    for (who, reason, watched) in [(local, "02", 0), (barred, "04", 1)] {
        let page = entry.get(&format!("/staff/admission/{who}?p=ICN")).await;
        assert!(page.body.contains("들어갈 수 없습니다"), "{reason}");
        let before = number(&site, alerts, who).await;
        assert!(entry.submit(&page, &format!("/staff/admission/{who}"), &[]).await.flash().contains("거절을 기록"), "{reason}");
        let last = "SELECT decision || deny_reason FROM casino.admission WHERE customer_id = id ORDER BY admitted_at DESC LIMIT 1";
        assert_eq!(text(&site, last, who).await, format!("02{reason}"));
        assert_eq!(number(&site, alerts, who).await - before, watched, "출입제한자만 서베일런스에 알린다");
    }

    // 하루를 마감하면 하루 합계 1천만원을 채운 고객의 고액현금거래보고가 생긴다
    let day = today(&site).await;
    close_day(&site).await;
    let ctr = format!(
        "SELECT COALESCE(sum(amount), 0) FROM compliance.ctr_report WHERE customer_id = id AND business_date = DATE '{day}' AND flow_type = '01'"
    );
    assert_eq!(number(&site, &ctr, guest).await, 10_000_000);
}

/// 고객이 스스로 출입을 막으면 그 순간부터 들어갈 수 없고, 마음을 바꿔도 6개월 안에는 풀 수 없다
#[tokio::test]
async fn a_guest_can_shut_themselves_out() {
    let Some(site) = site(true).await else { return };
    open_day(&site).await;
    let mut guest = site.browser();
    assert!(guest.post("/login/demo", &fields(&[("persona", "3")])).await.status.is_success());
    assert_eq!(guest.post("/casino/limit", &fields(&[("months", "3")])).await.status, StatusCode::UNPROCESSABLE_ENTITY, "6개월부터 고른다");
    let page = guest.get("/casino").await;
    let done = guest.submit(&page, "/casino/limit", &[("months", "6")]).await;
    assert!(done.flash().contains("출입제한을 등록") && done.body.contains("출입제한 중"), "{}", done.problem());

    let mine = "SELECT max(exclusion_id) FROM customer.exclusion WHERE reason = '홈페이지에서 본인이 신청' AND start_date = common.fn_business_date()";
    let exclusion = number(&site, mine, 0).await;
    let who = number(&site, "SELECT customer_id FROM customer.exclusion WHERE exclusion_id = id", exclusion).await;
    let mut door = staff(&site, "ENTRY").await;
    let page = door.get(&format!("/staff/admission/{who}?p=ICN")).await;
    assert!(page.body.contains("들어갈 수 없습니다"));
    let mut cage = staff(&site, "CAGE").await;
    let chips = fields(&[("p", "ICN"), ("txn_type", "07"), ("amount", "1000000")]);
    assert!(!cage.post(&format!("/staff/cage/customers/{who}/chips"), &chips).await.problem().is_empty(), "칩스도 살 수 없다");
    let mut manager = staff(&site, "CASINO_MANAGER").await;
    let refused = manager.post(&format!("/staff/exclusions/{exclusion}/release"), &Fields::new()).await;
    assert!(refused.problem().contains("6개월 동안"), "{}", refused.problem());
    let page = manager.get(&format!("/staff/guests/{who}")).await;
    assert!(page.body.contains("6개월 동안") && !page.body.contains("/release"), "풀 수 없는 제한에는 단추가 없다");
}

/// 크레딧은 심사받은 한도 안에서, 밀린 금액이 없는 고객에게만 준다. 갚은 만큼 한도가 돌아온다
#[tokio::test]
async fn credit_stays_within_the_limit() {
    let Some(site) = site(true).await else { return };
    open_day(&site).await;
    let (mut cage, mut entry) = (staff(&site, "CAGE").await, staff(&site, "ENTRY").await);
    let owed = "SELECT l.customer_id FROM cage.credit_line l JOIN customer.customer c USING (customer_id) WHERE l.line_status = '01' AND l.limit_amount >= 5000000 AND c.next_kyc_date > common.fn_business_date() \
                  AND NOT EXISTS (SELECT 1 FROM customer.exclusion x WHERE x.customer_id = l.customer_id AND x.exclusion_status = '01') \
                  AND EXISTS (SELECT 1 FROM customer.identity_document d WHERE d.customer_id = l.customer_id AND d.expiry_date > common.fn_business_date())";
    let clean = find(
        &site,
        &format!(
            "{owed} AND NOT EXISTS (SELECT 1 FROM cage.marker m WHERE m.customer_id = l.customer_id AND m.marker_status <> '02') ORDER BY 1"
        ),
    )
    .await;
    entry.post(&format!("/staff/admission/{clean}"), &fields(&[("p", "ICN")])).await;
    let desk = format!("/staff/cage/customers/{clean}");
    let page = cage.get(&format!("{desk}?p=ICN")).await;
    let limit = number(&site, "SELECT limit_amount FROM cage.credit_line WHERE customer_id = id", clean).await;
    let over = (limit + 1_000_000).to_string();
    let marker = format!("{desk}/marker");
    assert!(cage.submit(&page, &marker, &[("amount", &over), ("kyc", "Y")]).await.problem().contains("남은 한도"));
    assert!(cage.submit(&page, &marker, &[("amount", "2,000,000")]).await.problem().contains("고객확인"));
    let given = cage.submit(&page, &marker, &[("amount", "2,000,000"), ("kyc", "Y")]).await;
    assert!(given.flash().contains("크레딧을 발행"), "{}", given.problem());
    let left = "SELECT sum(amount - settled_amount) FROM cage.marker WHERE customer_id = id AND marker_status <> '02'";
    assert_eq!(number(&site, left, clean).await, 2_000_000);
    let page = cage.get(&format!("{desk}?p=ICN")).await;
    let settle = format!("{desk}/settle");
    assert!(cage.submit(&page, &settle, &[("amount", "3,000,000"), ("kyc", "Y")]).await.problem().contains("남은 금액"));
    let paid = cage.submit(&page, &settle, &[("amount", "500,000"), ("kyc", "Y")]).await;
    assert!(paid.flash().contains("상환을 기록"), "{}", paid.problem());
    assert_eq!(number(&site, left, clean).await, 1_500_000);
    // 기한이 지난 금액이 있으면 새로 주지 않는다
    site.db()
        .await
        .execute(
            "UPDATE cage.marker SET due_date = common.fn_business_date() - 1 WHERE customer_id = $1 AND marker_status <> '02'",
            &[&clean],
        )
        .await
        .expect("기한");
    let late = cage.post(&marker, &fields(&[("p", "ICN"), ("amount", "1000000"), ("approver", "U00004"), ("kyc", "Y")])).await;
    assert!(late.problem().contains("상환기한이 지난"), "{}", late.problem());
    assert!(!cage.get(&format!("{desk}?p=ICN")).await.body.contains("발행하고 칩스 지급"));
}

/// 콤프는 한도까지만, 출입제한과 고객확인은 맡은 사람만 한다
#[tokio::test]
async fn guests_are_looked_after_within_limits() {
    let Some(site) = site(true).await else { return };
    open_day(&site).await;
    let guest = find(&site, "SELECT s.customer_id FROM casino.play_session s JOIN customer.customer c USING (customer_id) WHERE s.business_date > common.fn_business_date() - 60 AND NOT EXISTS (SELECT 1 FROM customer.exclusion x WHERE x.customer_id = s.customer_id AND x.exclusion_status = '01') GROUP BY 1 ORDER BY sum(s.theo_win) DESC").await;
    let at = format!("/staff/guests/{guest}");
    let (mut host, mut manager, mut officer) =
        (staff(&site, "HOST").await, staff(&site, "CASINO_MANAGER").await, staff(&site, "COMPLIANCE").await);
    let page = host.get(&at).await;
    let comp = format!("{at}/comp");
    assert!(host.submit(&page, &comp, &[("amount", "600,000")]).await.problem().contains("카지노 총괄에게"));
    let page = manager.get(&at).await;
    let given = manager.submit(&page, &comp, &[("amount", "600,000")]).await;
    assert!(given.flash().contains("콤프를 발급"), "{}", given.problem());
    let page = host.get(&at).await;
    let note = host.submit(&page, &format!("{at}/note"), &[("summary", "도착 공항과 식사 취향을 확인함")]).await;
    assert!(note.flash().contains("응대 기록"), "{}", note.problem());
    // 고객확인은 준법감시만 다시 한다
    let page = officer.get(&at).await;
    let checked =
        officer.submit(&page, &format!("{at}/kyc"), &[("risk_grade", "03"), ("occupation", "사업가"), ("fund_source", "사업 소득")]).await;
    assert!(checked.flash().contains("고객확인 결과"), "{}", checked.problem());
    let next = "SELECT (next_kyc_date > common.fn_business_date() + 300 AND next_kyc_date < common.fn_business_date() + 370)::int FROM customer.customer WHERE customer_id = id";
    assert_eq!(number(&site, next, guest).await, 1, "위험이 높은 고객은 12개월마다");
    // 가족이 신청한 제한을 걸고, 총괄이 푼다
    let page = manager.get(&at).await;
    let barred =
        manager.submit(&page, &format!("{at}/exclude"), &[("exclusion_type", "02"), ("months", "12"), ("reason", "배우자 신청")]).await;
    assert!(barred.flash().contains("출입제한을 등록"), "{}", barred.problem());
    assert!(!barred.body.contains(&comp) && barred.body.contains("콤프를 발급하지 않습니다"), "들어올 수 없는 고객에게 콤프를 주지 않는다");
    let gift = fields(&[("comp_type", "02"), ("property", "ICN"), ("amount", "50,000")]);
    assert!(manager.post(&comp, &gift).await.problem().contains("출입제한 중인 고객"));
    let id =
        number(&site, "SELECT max(exclusion_id) FROM customer.exclusion WHERE customer_id = id AND exclusion_status = '01'", guest).await;
    let page = manager.get(&at).await;
    assert!(manager.submit(&page, &format!("/staff/exclusions/{id}/release"), &[]).await.flash().contains("해제했습니다"));
    // 자금세탁 위험은 준법감시만 막고 푼다. 막은 동안에는 위험등급이 높음으로 남는다
    let danger = [("exclusion_type", "04"), ("months", "12"), ("reason", "다른 사람 명의로 거래")];
    let page = manager.get(&at).await;
    assert!(manager.submit(&page, &format!("{at}/exclude"), &danger).await.problem().contains("준법감시팀만"));
    let page = officer.get(&at).await;
    let calm = page.form(&format!("{at}/kyc"));
    assert!(officer.submit(&page, &format!("{at}/exclude"), &danger).await.flash().contains("출입제한을 등록"));
    let mut lower = calm.clone();
    lower.extend(fields(&[("risk_grade", "01"), ("occupation", "사업가")]));
    assert!(officer.post(&format!("{at}/kyc"), &lower).await.problem().contains("출입제한부터 해제"));
    assert_eq!(text(&site, "SELECT risk_grade FROM customer.customer WHERE customer_id = id", guest).await, "03");
    let id =
        number(&site, "SELECT max(exclusion_id) FROM customer.exclusion WHERE customer_id = id AND exclusion_status = '01'", guest).await;
    let page = manager.get(&at).await;
    assert!(page.body.contains("준법감시팀만 해제") && !page.body.contains("/release"));
    let page = officer.get(&at).await;
    assert!(officer.submit(&page, &format!("/staff/exclusions/{id}/release"), &[]).await.flash().contains("해제했습니다"));
}

/// 무효로 돌린 티켓은 돈으로 바꿀 수 없다
#[tokio::test]
async fn a_voided_ticket_is_worthless() {
    let Some(site) = site(true).await else { return };
    open_day(&site).await;
    let ticket = find(&site, "SELECT ticket_id FROM tito.ticket WHERE property_code = 'ICN' AND ticket_status = '01' AND valid_until > common.fn_business_date() ORDER BY 1").await;
    let no = text(&site, "SELECT validation_no FROM tito.ticket WHERE ticket_id = id", ticket).await;
    let mut manager = staff(&site, "CASINO_MANAGER").await;
    let page = manager.get(&format!("/staff/tito/{no}")).await;
    let path = format!("/staff/tito/{no}/void");
    assert!(!manager.submit(&page, &path, &[]).await.problem().is_empty(), "사유가 있어야 한다");
    let done = manager.submit(&page, &path, &[("reason", "프린터 시험 발권")]).await;
    assert!(done.flash().contains("티켓을 무효"), "{}", done.problem());
    let mut cage = staff(&site, "CAGE").await;
    let refused = cage.post("/staff/cage/ticket", &fields(&[("p", "ICN"), ("no", &no)])).await;
    assert!(refused.problem().contains("무효"), "{}", refused.problem());
}

#[tokio::test]
async fn a_ticket_is_paid_once() {
    let Some(site) = site(true).await else { return };
    open_day(&site).await;
    let ticket = find(&site, "SELECT ticket_id FROM tito.ticket WHERE property_code = 'ICN' AND ticket_status = '01' AND valid_until > common.fn_business_date() ORDER BY 1 DESC").await;
    let no = text(&site, "SELECT validation_no FROM tito.ticket WHERE ticket_id = id", ticket).await;
    let cage = staff(&site, "CAGE").await;
    let form = fields(&[("p", "ICN"), ("no", &no)]);
    let mut windows: Vec<Browser> = (0..4).map(|_| cage.clone()).collect();
    let results = futures_util::future::join_all(windows.iter_mut().map(|w| w.post("/staff/cage/ticket", &form))).await;
    assert_eq!(
        results.iter().filter(|p| p.flash().contains("지급했습니다")).count(),
        1,
        "{:?}",
        results.iter().map(|p| p.problem()).collect::<Vec<_>>()
    );
    assert_eq!(
        number(
            &site,
            "SELECT count(*) FROM cage.cage_transaction WHERE txn_type = '04' AND reference_id = id AND txn_status = '01'",
            ticket
        )
        .await,
        1
    );
    assert_eq!(
        number(&site, "SELECT count(*) FROM tito.ticket_event WHERE ticket_id = id AND event_type = '06'", ticket).await,
        3,
        "거절한 시도도 남긴다"
    );
    assert!(number(&site, "SELECT count(*) FROM surveillance.alert WHERE source_id = id AND alert_type = '08'", ticket).await >= 1);
    // 검사숫자가 틀린 번호는 찾아보지도 않는다
    let last = no.chars().last().and_then(|c| c.to_digit(10)).expect("숫자");
    let forged = format!("{}{}", &no[..17], (last + 1) % 10);
    let mut window = cage.clone();
    assert!(window.post("/staff/cage/ticket", &fields(&[("p", "ICN"), ("no", &forged)])).await.problem().contains("검사숫자"));
}

/// 네 역할이 나눠 카지노 하루를 마감한다
#[tokio::test]
async fn four_roles_close_the_casino_day() {
    let Some(site) = site(true).await else { return };
    open_day(&site).await;
    let (mut manager, mut pit, mut count, mut cage) =
        (staff(&site, "CASINO_MANAGER").await, staff(&site, "PIT").await, staff(&site, "COUNT").await, staff(&site, "CAGE").await);
    let base = "/staff/casino-close/ICN";
    // 전표: 피트 감독이 발행하고 총괄이 무효로 돌린다
    let table = find(&site, "SELECT d.table_id FROM casino.table_day d JOIN casino.gaming_table t USING (table_id) WHERE d.property_code = 'ICN' AND d.business_date = common.fn_business_date() ORDER BY 1").await;
    let slips = format!("/staff/tables/{table}/slips");
    let page = pit.get(&format!("/staff/tables/{table}")).await;
    let slip = |amount: &'static str| [("slip_type", "01"), ("amount", amount), ("dealer", "시험 딜러")];
    assert!(pit.submit(&page, &slips, &slip("1,500,000")).await.problem().contains("1,000,000원 단위"));
    for _ in 0..2 {
        assert!(pit.submit(&page, &slips, &slip("30,000,000")).await.flash().contains("전표를 발행"));
    }
    let last =
        number(&site, "SELECT max(slip_id) FROM casino.chip_slip WHERE table_id = id AND business_date = common.fn_business_date()", table)
            .await;
    let voided = manager.post(&format!("/staff/slips/{last}/void"), &fields(&[("reason", "두 번 발행")])).await;
    assert!(voided.flash().contains("무효"), "{}", voided.problem());
    assert_eq!(pit.post(&format!("/staff/slips/{last}/void"), &fields(&[("reason", "x")])).await.status, StatusCode::FORBIDDEN);

    // 1 영업 종료. 순서를 건너뛸 수 없다
    assert_eq!(pit.post(&format!("{base}/end"), &Fields::new()).await.status, StatusCode::FORBIDDEN);
    assert!(!count.post(&format!("{base}/count/tables"), &Fields::new()).await.problem().is_empty(), "칩스를 세기 전에는 계수할 수 없다");
    let page = manager.get(base).await;
    assert!(manager.submit(&page, &format!("{base}/end"), &[]).await.flash().contains("영업을 마쳤습니다"));

    // 2 테이블 칩스
    let list = pit.get(&format!("{base}/tables")).await;
    let trays: BTreeSet<String> = list.links().into_iter().filter(|l| l.starts_with(&format!("{base}/tables/"))).collect();
    assert!(!trays.is_empty());
    for tray in &trays {
        let page = pit.get(&format!("{tray}?sample=1")).await;
        assert!(!page.body.contains("기록대로라면"), "세기 전에는 예상 금액을 보여 주지 않는다");
        assert!(pit.submit(&page, tray, &[]).await.flash().contains("칩스를 마감"), "{tray}");
    }

    // 3 드롭박스 계수. 네 사람이 달라야 하고, 금액이 다르면 차이가 남는다
    let path = format!("{base}/count/tables");
    let page = count.get(&format!("{path}?sample=1")).await;
    let mut form = page.form(&path);
    let same = form["counter"].clone();
    let mut wrong = form.clone();
    wrong.insert("recorder".into(), same);
    assert!(count.post(&path, &wrong).await.problem().contains("서로 다른 네 사람"));
    let (first, amount) = form
        .iter()
        .find(|(k, v)| k.starts_with("c_") && v.parse::<i64>().is_ok_and(|n| n > 300_000))
        .map(|(k, v)| (k.clone(), v.parse::<i64>().unwrap()))
        .expect("드롭이 있는 테이블");
    form.insert(first, (amount - 200_000).to_string());
    assert!(count.post(&path, &form).await.flash().contains("집계표를 저장"));
    // 4 머신 현금함, 5 케이지 실사
    let path = format!("{base}/count/machines");
    let page = count.get(&format!("{path}?sample=1")).await;
    assert!(count.submit(&page, &path, &[]).await.flash().contains("집계표를 저장"));
    assert_eq!(pit.get(&format!("{base}/cage")).await.status, StatusCode::FORBIDDEN);
    let path = format!("{base}/cage");
    let page = cage.get(&format!("{path}?sample=1")).await;
    assert!(cage.submit(&page, &path, &[]).await.flash().contains("실사를 저장"));

    // 6 사유를 적기 전에는 확정할 수 없다
    let confirm = format!("{base}/confirm");
    assert!(manager.post(&confirm, &Fields::new()).await.problem().contains("사유"));
    let variances: Vec<i64> = site.db().await.query("SELECT variance_id::bigint FROM casino.variance WHERE property_code = 'ICN' AND business_date = common.fn_business_date() AND reason_code IS NULL", &[]).await.expect("차이").iter().map(|r| r.get(0)).collect();
    assert!(!variances.is_empty());
    for v in &variances {
        let done = manager.post(&format!("{base}/variances/{v}"), &fields(&[("reason", "03"), ("note", "다시 세어 확인했습니다")])).await;
        assert!(done.flash().contains("사유"), "{}", done.problem());
    }
    let watched = "SELECT count(*) FROM surveillance.alert WHERE property_code = 'ICN' AND business_date = common.fn_business_date() AND alert_type = '03'";
    assert!(number(&site, watched, 0).await >= 1, "10만원 이상 차이는 서베일런스가 영상을 본다");
    // 7 확정
    let page = manager.get(base).await;
    assert!(manager.submit(&page, &confirm, &[]).await.flash().contains("확정했습니다"));
    let day = today(&site).await;
    let sum = |what: &str| format!("SELECT {what} FROM casino.casino_day WHERE property_code = 'ICN' AND business_date = DATE '{day}'");
    assert_eq!(
        number(&site, &sum("table_win"), 0).await,
        number(
            &site,
            &format!("SELECT sum(win_amount) FROM casino.table_day WHERE property_code = 'ICN' AND business_date = DATE '{day}'"),
            0
        )
        .await
    );
    assert_eq!(number(&site, &sum("(close_status = '03')::int"), 0).await, 1);
    let late = pit.post(&slips, &fields(&[("slip_type", "01"), ("amount", "1000000"), ("dealer", "x"), ("cage_user", "x")])).await;
    assert!(!late.problem().is_empty(), "확정한 뒤에는 전표를 쓸 수 없다");
    assert_eq!(manager.get(&format!("{base}/{day}")).await.status, StatusCode::OK);
}

/// README 가 권하는 순서. 경영진이 모의 값만 눌러 모두 세고, 직접 셌으니 확정은 카지노 총괄이 한다
#[tokio::test]
async fn an_executive_counts_and_a_manager_confirms() {
    let Some(site) = site(true).await else { return };
    open_day(&site).await;
    let mut boss = staff(&site, "EXECUTIVE").await;
    let base = "/staff/casino-close/ICN";
    let page = boss.get(base).await;
    assert!(boss.submit(&page, &format!("{base}/end"), &[]).await.flash().contains("영업을 마쳤습니다"));
    let list = boss.get(&format!("{base}/tables")).await;
    let trays: BTreeSet<String> = list.links().into_iter().filter(|l| l.starts_with(&format!("{base}/tables/"))).collect();
    for tray in &trays {
        let page = boss.get(&format!("{tray}?sample=1")).await;
        assert!(boss.submit(&page, tray, &[]).await.flash().contains("칩스를 마감"), "{tray}");
    }
    for step in ["count/tables", "count/machines", "cage"] {
        let path = format!("{base}/{step}");
        let page = boss.get(&format!("{path}?sample=1")).await;
        let saved = boss.submit(&page, &path, &[]).await;
        assert!(saved.flash().contains("저장했습니다"), "{step}: {}", saved.problem());
    }
    let confirm = format!("{base}/confirm");
    let page = boss.get(base).await;
    assert!(page.body.contains("직접 센 사람은 확정할 수 없습니다") && !page.body.contains(&confirm), "단추 대신 까닭을 알려 준다");
    assert!(boss.post(&confirm, &Fields::new()).await.problem().contains("직접 센 사람"), "주소를 바로 불러도 막는다");
    let mut manager = staff(&site, "CASINO_MANAGER").await;
    let page = manager.get(base).await;
    let done = manager.submit(&page, &confirm, &[]).await;
    assert!(done.flash().contains("확정했습니다"), "{}", done.problem());
}

/// 체험할 때 쓰는 '남은 항목 채우기'. 이미 센 테이블은 그대로 두고 나머지만 채운다
#[tokio::test]
async fn the_rest_of_the_close_can_be_filled_in() {
    let Some(site) = site(true).await else { return };
    open_day(&site).await;
    let mut boss = staff(&site, "EXECUTIVE").await;
    let base = "/staff/casino-close/CJU";
    let page = boss.get(base).await;
    assert!(boss.submit(&page, &format!("{base}/end"), &[]).await.flash().contains("영업을 마쳤습니다"));
    let list = boss.get(&format!("{base}/tables")).await;
    let tray = list.links().into_iter().find(|l| l.starts_with(&format!("{base}/tables/"))).expect("테이블");
    let page = boss.get(&format!("{tray}?sample=1")).await;
    assert!(boss.submit(&page, &tray, &[]).await.flash().contains("칩스를 마감"));
    let table: i64 = tray.rsplit('/').next().and_then(|n| n.split('?').next()).and_then(|n| n.parse().ok()).expect("번호");
    let counted = "SELECT closing_amount FROM casino.table_day WHERE table_id = id AND business_date = common.fn_business_date()";
    let before = number(&site, counted, table).await;
    let page = boss.get(base).await;
    let filled = boss.submit(&page, &format!("{base}/fill"), &[]).await;
    assert!(filled.flash().contains("자동으로 채웠습니다"), "{}", filled.problem());
    assert_eq!(number(&site, counted, table).await, before);
    let page = boss.get(base).await;
    let done = boss.submit(&page, &format!("{base}/confirm"), &[]).await;
    assert!(done.flash().contains("확정했습니다"), "{}", done.problem());
}

// ---------------------------------------------------------------------------
// 통제
// ---------------------------------------------------------------------------

#[tokio::test]
async fn surveillance_turns_an_alert_into_a_case() {
    let Some(site) = site(true).await else { return };
    open_day(&site).await;
    let mut eye = staff(&site, "SURVEILLANCE").await;
    // 모르는 사람이 신분증 없이 왔다가 돌아가는 일은 알림이 아니다. 출입제한자를 들여보내려 하면 알림이 뜬다
    let barred = find(&site, "SELECT e.customer_id FROM customer.exclusion e JOIN customer.customer c USING (customer_id) WHERE e.exclusion_status = '01' AND e.property_code IS NULL AND e.start_date < common.fn_business_date() AND COALESCE(e.end_date, DATE 'infinity') > common.fn_business_date() AND c.casino_yn = 'Y' ORDER BY 1 DESC").await;
    let mut entry = staff(&site, "ENTRY").await;
    entry.post(&format!("/staff/admission/{barred}"), &fields(&[("p", "ICN")])).await;
    let alert = number(
        &site,
        "SELECT max(alert_id) FROM surveillance.alert WHERE customer_id = id AND alert_type = '01' AND alert_status = '01'",
        barred,
    )
    .await;
    let path = format!("/staff/surveillance/alerts/{alert}");
    let page = eye.get(&path).await;
    assert!(eye.submit(&page, &path, &[("decision", "clear")]).await.problem().contains("확인한 내용"));
    let case = eye
        .submit(&page, &path, &[("decision", "incident"), ("incident_type", "07"), ("note", "입구 영상으로 본인 확인"), ("loss", "0")])
        .await;
    assert!(case.flash().contains("사건으로 등록"), "{}", case.problem());
    let id = case.id_after("/staff/surveillance/incidents/");
    assert_eq!(
        number(&site, "SELECT count(*) FROM surveillance.evidence WHERE incident_id = id AND evidence_status = '01'", id).await,
        1,
        "앞뒤 영상을 바로 보존한다"
    );
    assert_eq!(
        eye.post(&path, &fields(&[("decision", "clear"), ("note", "x")])).await.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "처리한 알림이다"
    );
    let actions = format!("/staff/surveillance/incidents/{id}/actions");
    assert!(eye.post(&actions, &fields(&[("action_type", "03"), ("note", "보안요원이 안내해 돌려보냄")])).await.flash().contains("조치"));
    assert!(
        eye.post(&actions, &fields(&[("action_type", "06"), ("note", "재발 방지 안내"), ("loss", "0"), ("recovered", "0")]))
            .await
            .flash()
            .contains("종결")
    );
    assert_eq!(eye.post(&actions, &fields(&[("action_type", "03"), ("note", "x")])).await.status, StatusCode::UNPROCESSABLE_ENTITY);

    // 모니터링에서 직접 찾은 일. 보존한 영상이 없으면 종결할 수 없다
    let page = eye.get("/staff/surveillance/incidents?p=ICN").await;
    let seen = [("incident_type", "02"), ("summary", "바닥에 떨어진 칩스를 주워 감"), ("loss", "100,000")];
    let case = eye.submit(&page, "/staff/surveillance/incidents", &seen).await;
    assert!(case.flash().contains("사건으로 등록"), "{}", case.problem());
    let id = case.id_after("/staff/surveillance/incidents/");
    let actions = format!("/staff/surveillance/incidents/{id}/actions");
    let finish = fields(&[("action_type", "06"), ("note", "칩스를 돌려받음"), ("loss", "100000"), ("recovered", "100000")]);
    assert!(eye.post(&actions, &finish).await.problem().contains("영상을 하나 이상"));
    let page = eye.get(&format!("/staff/surveillance/incidents/{id}")).await;
    let held = eye.submit(&page, &format!("/staff/surveillance/incidents/{id}/evidence"), &[]).await;
    assert!(held.flash().contains("영상을 보존"), "{}", held.problem());
    assert!(eye.post(&actions, &finish).await.flash().contains("종결"));

    // 카메라가 꺼지면 사각지대가 드러나고, 다른 카메라로 비추면 사라진다
    let camera = find(&site, "SELECT x.camera_id FROM surveillance.camera_target x JOIN surveillance.camera c USING (camera_id) WHERE c.property_code = 'ICN' AND x.table_id IS NOT NULL AND c.camera_status = '01' GROUP BY 1 HAVING count(*) = 1 ORDER BY 1").await;
    let at = format!("/staff/surveillance/cameras/{camera}");
    let page = eye.get(&at).await;
    assert!(eye.submit(&page, &at, &[("cause", "02"), ("remark", "전원 어댑터 교체")]).await.flash().contains("카메라"));
    assert_eq!(number(&site, "SELECT count(*) FROM surveillance.camera_outage WHERE camera_id = id AND ended_at IS NULL", camera).await, 1);
    let blind = "SELECT count(*) FROM surveillance.v_blind_spot WHERE property_code = 'ICN' AND kind = '테이블'";
    if number(&site, blind, 0).await > 0 {
        let table = find(&site, "SELECT t.table_id FROM surveillance.v_blind_spot b JOIN casino.gaming_table t ON t.table_no = b.unit_no AND t.property_code = b.property_code WHERE b.property_code = 'ICN' AND b.kind = '테이블'").await;
        let other = find(&site, "SELECT camera_id FROM surveillance.camera WHERE property_code = 'ICN' AND scene_code = '03' AND camera_status = '01' ORDER BY 1").await;
        let before = number(&site, blind, 0).await;
        assert!(
            eye.post(&format!("/staff/surveillance/cameras/{other}/aim"), &fields(&[("table_id", &table.to_string())]))
                .await
                .flash()
                .contains("카메라")
        );
        assert_eq!(number(&site, blind, 0).await, before - 1);
    }
    let page = eye.get(&at).await;
    assert!(eye.submit(&page, &at, &[("remark", "교체 완료")]).await.flash().contains("카메라"));

    // 본인 영상 열람: 다른 사람을 가리고, 접근기록을 남긴다
    let day = today(&site).await - Days::new(1);
    let (from, to) = (format!("{day}T14:00"), format!("{day}T14:20"));
    let page = eye.get("/staff/surveillance/requests?p=ICN").await;
    let asked = eye
        .submit(
            &page,
            "/staff/surveillance/requests",
            &[("requester_type", "01"), ("requester_name", "본인"), ("purpose", "분실물 확인"), ("from", &from), ("to", &to)],
        )
        .await;
    assert!(asked.flash().contains("저장"), "{}", asked.problem());
    let request = find(&site, "SELECT max(request_id) FROM surveillance.footage_request WHERE property_code = 'ICN'").await;
    assert_eq!(
        text(&site, "SELECT masking_yn || (due_date - received_date) FROM surveillance.footage_request WHERE request_id = id", request)
            .await,
        "Y10"
    );
    let seen = "SELECT count(*) FROM audit.personal_data_access_log WHERE access_type = '04' AND accessed_at > now() - interval '1 hour'";
    let before = number(&site, seen, 0).await;
    let given = eye
        .post(
            &format!("/staff/surveillance/requests/{request}"),
            &fields(&[("decision", "provide"), ("provided_type", "01"), ("reason", "안내데스크에서 열람")]),
        )
        .await;
    assert!(given.flash().contains("영상 신청"), "{}", given.problem());
    assert!(number(&site, seen, 0).await > before);
}

#[tokio::test]
async fn reports_go_out_and_receipts_come_back() {
    let Some(site) = site(true).await else { return };
    open_day(&site).await;
    let mut officer = staff(&site, "COMPLIANCE").await;
    integration::drain(&site.state).await.expect("밀린 전문");
    // 직업을 확인한 고객 두 명의 보고를 고른다. 한 명은 직업을 지워 반려되게 한다
    let ready = "SELECT min(r.ctr_id) FROM compliance.ctr_report r JOIN customer.customer c USING (customer_id) WHERE r.report_status = '01' AND c.occupation IS NOT NULL GROUP BY r.customer_id ORDER BY 1";
    while number(&site, &format!("SELECT count(*) FROM ({ready}) x"), 0).await < 2 {
        close_day(&site).await;
    }
    let id = find(&site, ready).await;
    let back = find(&site, &format!("{ready} OFFSET 1")).await;
    let one = |id: i64| fields(&[(&format!("id_{id}"), "Y")]);
    assert!(officer.post("/staff/compliance/ctr", &Fields::new()).await.problem().contains("고"), "고르지 않으면 보내지 않는다");
    assert!(officer.post("/staff/compliance/ctr", &one(id)).await.flash().contains("대기열"));
    let state = "SELECT report_status FROM compliance.ctr_report WHERE ctr_id = id";
    deliver(&site).await;
    assert_eq!(text(&site, state, id).await, "03");
    assert!(text(&site, "SELECT receipt_no FROM compliance.ctr_report WHERE ctr_id = id", id).await.starts_with("KF"));
    assert_eq!(
        officer.post("/staff/compliance/ctr", &one(id)).await.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "접수된 보고는 다시 보낼 수 없다"
    );
    // 고객 직업이 비어 있으면 상대가 돌려보낸다. 직업을 채워야 다시 나가고, 채운 값은 고객 정보에 남는다
    let job =
        "SELECT occupation FROM customer.customer WHERE customer_id = (SELECT customer_id FROM compliance.ctr_report WHERE ctr_id = id)";
    site.db()
        .await
        .execute(
            "UPDATE customer.customer SET occupation = NULL WHERE customer_id = (SELECT customer_id FROM compliance.ctr_report WHERE ctr_id = $1)",
            &[&back],
        )
        .await
        .expect("직업을 지움");
    assert!(officer.post("/staff/compliance/ctr", &one(back)).await.flash().contains("대기열"));
    deliver(&site).await;
    assert_eq!(text(&site, state, back).await, "04", "직업이 없는 보고는 반려된다");
    assert!(officer.get("/staff/compliance/ctr").await.body.contains("필수 항목 누락: 고객 직업"));
    let message = number(&site, "SELECT max(message_id) FROM integration.message WHERE source_type = 'CTR' AND source_id = id", back).await;
    let path = format!("/staff/integration/messages/{message}");
    let mut it = staff(&site, "IT_OPS").await;
    let page = it.get(&path).await;
    assert!(page.body.contains("내용을 거절당함") && !page.body.contains("/retry"), "같은 내용을 다시 보내는 단추는 없다");
    assert!(it.post(&format!("{path}/retry"), &Fields::new()).await.problem().contains("준법감시"));
    assert!(officer.post("/staff/compliance/ctr", &one(back)).await.problem().contains("고객 직업"));
    let mut fixed = one(back);
    fixed.insert("job".into(), "무역업".into());
    assert!(officer.post("/staff/compliance/ctr", &fixed).await.flash().contains("대기열"));
    deliver(&site).await;
    assert_eq!(text(&site, state, back).await, "03");
    assert_eq!(text(&site, job, back).await, "무역업");

    // 의심거래: 결정하면 3영업일 기한의 보고서가 생기고 바로 나간다
    let alert = find(&site, "SELECT alert_id FROM compliance.aml_alert WHERE alert_status = '01' ORDER BY 1").await;
    let path = format!("/staff/compliance/alerts/{alert}");
    let page = officer.get(&path).await;
    assert!(!officer.submit(&page, &path, &[("decision", "report")]).await.problem().is_empty(), "판단 근거가 없다");
    let done = officer.submit(&page, &path, &[("decision", "report"), ("note", "게임 없이 칩스를 반복해 현금으로 바꿈")]).await;
    assert!(done.flash().contains("의심거래보고서"), "{}", done.problem());
    let due = "SELECT (SELECT count(*) FROM common.calendar c WHERE c.calendar_date > s.decided_date AND c.calendar_date <= s.due_date AND c.weekday_no <= 5 AND c.holiday_name IS NULL) FROM compliance.str_report s WHERE s.alert_id = id";
    assert_eq!(number(&site, due, alert).await, 3, "3영업일");
    deliver(&site).await;
    assert_eq!(text(&site, "SELECT report_status FROM compliance.str_report WHERE alert_id = id", alert).await, "03");
    // 같은 전문을 다시 보내도 접수번호가 같다
    assert_eq!(number(&site, "SELECT count(*) FROM integration.message m WHERE m.source_type = 'STR' AND m.source_id = (SELECT str_id FROM compliance.str_report WHERE alert_id = id)", alert).await, 1);
}

#[tokio::test]
async fn a_paused_interface_keeps_its_messages() {
    let Some(site) = site(true).await else { return };
    open_day(&site).await;
    integration::drain(&site.state).await.expect("밀린 전문");
    let (mut it, mut officer) = (staff(&site, "IT_OPS").await, staff(&site, "COMPLIANCE").await);
    assert!(it.post("/staff/integration/interfaces/FIU-CTR/pause", &Fields::new()).await.flash().contains("멈췄습니다"));
    if number(&site, "SELECT count(*) FROM compliance.ctr_report WHERE report_status = '01'", 0).await == 0 {
        close_day(&site).await;
    }
    let id = find(&site, "SELECT ctr_id FROM compliance.ctr_report WHERE report_status = '01' ORDER BY 1").await;
    assert!(officer.post("/staff/compliance/ctr", &fields(&[(&format!("id_{id}"), "Y")])).await.flash().contains("대기열"));
    integration::drain(&site.state).await.expect("전송");
    let message = number(&site, "SELECT max(message_id) FROM integration.message WHERE source_type = 'CTR' AND source_id = id", id).await;
    assert_eq!(
        text(&site, "SELECT message_status || attempt_count FROM integration.message WHERE message_id = id", message).await,
        "010",
        "멈춘 동안에는 쌓이기만 한다"
    );
    assert!(it.post("/staff/integration/interfaces/FIU-CTR/resume", &Fields::new()).await.flash().contains("다시 시작"));
    integration::drain(&site.state).await.expect("전송");
    assert_ne!(text(&site, "SELECT attempt_count FROM integration.message WHERE message_id = id", message).await, "0");
    // 중단된 전문은 사람이 다시 보낸다
    let stopped = site.db().await.query_opt("SELECT message_id FROM integration.message WHERE message_status = '04' AND source_type NOT IN ('CTR','STR') ORDER BY 1 LIMIT 1", &[]).await.expect("중단").map(|r| r.get::<_, i64>(0));
    if let Some(m) = stopped {
        assert!(it.post(&format!("/staff/integration/messages/{m}/retry"), &Fields::new()).await.flash().contains("다시 보냅니다"));
        integration::drain(&site.state).await.expect("전송");
        assert_eq!(text(&site, "SELECT message_status FROM integration.message WHERE message_id = id", m).await, "02");
    }
}

#[tokio::test]
async fn a_price_rise_needs_someone_above() {
    let Some(site) = site(true).await else { return };
    let (mut buyer, mut boss) = (staff(&site, "PURCHASE").await, staff(&site, "EXECUTIVE").await);
    let item = find(&site, "SELECT a.item_id FROM pricing.price_agreement a WHERE a.valid_to IS NULL AND a.valid_from <= common.fn_business_date() AND NOT EXISTS (SELECT 1 FROM pricing.price_change c WHERE c.item_id = a.item_id AND c.change_status = '01') ORDER BY 1").await;
    let path = format!("/staff/pricing/items/{item}");
    let page = buyer.get(&path).await;
    let supplier: i64 = page.form(&path)["supplier"].parse().expect("공급사");
    let now = "SELECT unit_price FROM pricing.price_agreement WHERE item_id = id AND supplier_id = ";
    let current = number(&site, &format!("{now}{supplier} AND valid_to IS NULL"), item).await;
    let apply = today(&site).await + Days::new(5);
    let ask = |price: i64| [("price", price.to_string()), ("apply_from", apply.to_string()), ("reason", "원자재 상승".to_string())];
    let send = |list: [(&'static str, String); 3]| list;
    let raise = send(ask(current * 13 / 10));
    let changes: Vec<(&str, &str)> = raise.iter().map(|(k, v)| (*k, v.as_str())).collect();
    assert!(buyer.submit(&page, &path, &changes).await.flash().contains("신청했습니다"));
    let id = number(&site, "SELECT max(change_id) FROM pricing.price_change WHERE item_id = id AND change_status = '01'", item).await;
    let decide = format!("/staff/pricing/changes/{id}");
    assert!(buyer.post(&decide, &fields(&[("decision", "approve")])).await.problem().contains("자기가 올린"));
    // 다른 사람이 올린 것으로 바꿔도 10% 넘는 인상은 구매팀이 승인할 수 없다
    site.db()
        .await
        .execute("UPDATE pricing.price_change SET requested_by = 'SYSTEM' WHERE change_id::bigint = $1", &[&id])
        .await
        .expect("신청자");
    assert!(buyer.post(&decide, &fields(&[("decision", "approve")])).await.problem().contains("경영진"));
    assert!(boss.post(&decide, &fields(&[("decision", "approve"), ("note", "승인")])).await.flash().contains("승인"));
    assert_eq!(number(&site, &format!("{now}{supplier} AND valid_from = DATE '{apply}'"), item).await, current * 13 / 10);
    let overlap = "SELECT count(*) FROM pricing.price_agreement a JOIN pricing.price_agreement b ON b.item_id = a.item_id AND b.supplier_id = a.supplier_id AND b.agreement_id > a.agreement_id AND a.valid_from <= COALESCE(b.valid_to, DATE 'infinity') AND b.valid_from <= COALESCE(a.valid_to, DATE 'infinity') WHERE a.item_id = id";
    assert_eq!(number(&site, overlap, item).await, 0);
}

/// 휴가, 입고, 예약 취소처럼 한 번에 끝나는 일은 두 번 처리되지 않는다
#[tokio::test]
async fn small_decisions_are_made_once() {
    let Some(site) = site(true).await else { return };
    open_day(&site).await;
    let mut hr = staff(&site, "HR").await;
    let leave = find(&site, "SELECT leave_id FROM hr.leave_request WHERE leave_status = '01' ORDER BY 1").await;
    let path = format!("/staff/hr/leaves/{leave}");
    assert!(hr.post(&path, &fields(&[("decision", "approve")])).await.flash().contains("승인"));
    assert!(hr.post(&path, &fields(&[("decision", "reject")])).await.problem().contains("이미 결재"));
    let mut buyer = staff(&site, "PURCHASE").await;
    let order = find(&site, "SELECT po_id FROM pricing.purchase_order WHERE po_status = '01' ORDER BY 1").await;
    let path = format!("/staff/pricing/orders/{order}/receive");
    assert!(buyer.post(&path, &Fields::new()).await.flash().contains("입고"));
    assert!(buyer.post(&path, &Fields::new()).await.problem().contains("이미 입고"));
    let mut desk = staff(&site, "FRONT").await;
    let booking = find(&site, "SELECT reservation_id FROM hotel.reservation WHERE property_code = 'ICN' AND reservation_status = '01' AND arrival_date > common.fn_business_date() + 3 ORDER BY 1").await;
    let page = desk.get(&format!("/staff/hotel/reservations/{booking}")).await;
    let path = format!("/staff/hotel/reservations/{booking}/cancel");
    let done = desk.submit(&page, &path, &[]).await;
    assert!(done.flash().contains("취소"), "{}", done.problem());
    assert_eq!(desk.post(&path, &Fields::new()).await.status, StatusCode::UNPROCESSABLE_ENTITY);
}

// ---------------------------------------------------------------------------
// 보안
// ---------------------------------------------------------------------------

/// 주소의 번호를 바꿔 남의 예약을 열거나 취소할 수 없다. 있는 번호인지도 알려 주지 않는다
#[tokio::test]
async fn customers_cannot_reach_each_others_records() {
    let Some(site) = site(true).await else { return };
    let (mut b, _, me) = join(&site, "시험남남").await;
    let other = find(&site, &format!("SELECT reservation_id FROM hotel.reservation WHERE reservation_status = '01' AND customer_id <> {me} AND arrival_date > common.fn_business_date() + 5 ORDER BY 1")).await;
    for id in [other, 999_999_999_999] {
        assert_eq!(b.get(&format!("/my/reservations/{id}")).await.status, StatusCode::NOT_FOUND);
        assert_eq!(b.post(&format!("/my/reservations/{id}/cancel"), &Fields::new()).await.status, StatusCode::NOT_FOUND);
    }
    assert_eq!(text(&site, "SELECT reservation_status FROM hotel.reservation WHERE reservation_id = id", other).await, "01");
    // 국내 회원은 카지노 출입제한을 신청할 일이 없다
    assert_eq!(b.post("/casino/limit", &fields(&[("months", "6")])).await.status, StatusCode::UNPROCESSABLE_ENTITY);
    // 로그인하지 않으면 로그인 화면으로, 고객은 직원 화면에 들어갈 수 없다
    let mut stranger = site.browser();
    for path in ["/my", "/my/reservations", "/my/points", "/my/inquiries", "/my/profile"] {
        assert!(stranger.get(path).await.path.starts_with("/login?next="), "{path}");
    }
    for path in ["/staff", "/staff/guests", "/staff/day-close"] {
        assert!(b.get(path).await.path.starts_with("/staff/login"), "{path}");
    }
}

/// 업무마다 맡은 역할만 화면을 열고 저장할 수 있다
#[tokio::test]
async fn staff_only_reach_their_own_duties() {
    let Some(site) = site(true).await else { return };
    let all = [
        "CASINO_MANAGER",
        "PIT",
        "COUNT",
        "CAGE",
        "ENTRY",
        "HOST",
        "FRONT",
        "NIGHT_AUDIT",
        "SURVEILLANCE",
        "COMPLIANCE",
        "PURCHASE",
        "HR",
        "IT_OPS",
    ];
    let screens: &[(&str, &[&str])] = &[
        ("/staff/admission", &["ENTRY", "CASINO_MANAGER"]),
        ("/staff/floor", &["PIT", "CASINO_MANAGER"]),
        ("/staff/casino-close", &["PIT", "COUNT", "CAGE", "CASINO_MANAGER"]),
        ("/staff/cage", &["CAGE"]),
        ("/staff/tito", &["CAGE", "CASINO_MANAGER", "IT_OPS"]),
        ("/staff/hotel", &["FRONT", "NIGHT_AUDIT"]),
        ("/staff/guests", &["HOST", "CASINO_MANAGER", "COMPLIANCE"]),
        ("/staff/inquiries", &["HOST"]),
        ("/staff/hr", &["HR"]),
        ("/staff/pricing", &["PURCHASE"]),
        ("/staff/finance", &["COMPLIANCE"]),
        ("/staff/analysis", &["CASINO_MANAGER"]),
        ("/staff/compliance", &["COMPLIANCE"]),
        ("/staff/surveillance", &["SURVEILLANCE"]),
        ("/staff/integration", &["IT_OPS"]),
        ("/staff/day-close", &["IT_OPS"]),
        ("/staff/access-log", &["COMPLIANCE", "IT_OPS"]),
    ];
    let actions: &[(&str, &[&str])] = &[
        ("/staff/admission/1", &["ENTRY", "CASINO_MANAGER"]),
        ("/staff/tables/1/slips", &["PIT"]),
        ("/staff/casino-close/ICN/end", &["CASINO_MANAGER"]),
        ("/staff/casino-close/ICN/confirm", &["CASINO_MANAGER"]),
        ("/staff/casino-close/ICN/count/tables", &["COUNT"]),
        ("/staff/casino-close/ICN/cage", &["CAGE"]),
        ("/staff/cage/customers/1/chips", &["CAGE"]),
        ("/staff/night-audit/ICN/finish", &["NIGHT_AUDIT"]),
        ("/staff/guests/1/comp", &["HOST", "CASINO_MANAGER"]),
        ("/staff/guests/1/kyc", &["COMPLIANCE"]),
        ("/staff/compliance/ctr", &["COMPLIANCE"]),
        ("/staff/surveillance/incidents", &["SURVEILLANCE"]),
        ("/staff/integration/interfaces/FX-RATE/pause", &["IT_OPS"]),
        ("/staff/day-close", &["IT_OPS"]),
        ("/staff/hr/leaves/1", &["HR"]),
        ("/staff/pricing/changes/1", &["PURCHASE"]),
    ];
    for role in all {
        let mut b = staff(&site, role).await;
        for (path, owners) in screens {
            let expected = if owners.contains(&role) { StatusCode::OK } else { StatusCode::FORBIDDEN };
            assert_eq!(b.get(path).await.status, expected, "{role} {path}");
        }
        for (path, owners) in actions.iter().filter(|(_, o)| !o.contains(&role)) {
            let page = b.post(path, &fields(&[("p", "ICN"), ("amount", "1"), ("decision", "approve")])).await;
            assert_eq!(page.status, StatusCode::FORBIDDEN, "{role} {path} {owners:?}");
        }
        assert!(b.get("/my").await.path.starts_with("/login"), "{role}: 고객 화면은 고객만 쓴다");
    }
    // 인천 직원은 다른 사업장의 기록을 열 수 없다
    let mut b = staff(&site, "PIT").await;
    let elsewhere = find(&site, "SELECT table_id FROM casino.gaming_table WHERE property_code = 'PUS' ORDER BY 1").await;
    assert_eq!(b.get(&format!("/staff/tables/{elsewhere}")).await.status, StatusCode::NOT_FOUND);
    assert_eq!(b.get("/staff/casino-close/PUS").await.status, StatusCode::NOT_FOUND);
    // 고객 정보를 열면 접근기록이 남고, 신분증 번호를 열면 따로 남는다
    let customer = find(&site, "SELECT customer_id FROM customer.customer WHERE casino_yn = 'Y' ORDER BY 1").await;
    let mut officer = staff(&site, "COMPLIANCE").await;
    let seen =
        |kind: &str| format!("SELECT count(*) FROM audit.personal_data_access_log WHERE customer_id = id AND access_type = '{kind}'");
    let before = (number(&site, &seen("01"), customer).await, number(&site, &seen("02"), customer).await);
    let page = officer.get(&format!("/staff/guests/{customer}")).await;
    assert!(!page.body.contains("신분증 번호는"));
    let opened = officer.submit(&page, &format!("/staff/guests/{customer}/document"), &[]).await;
    assert!(opened.body.contains("신분증 번호는 <strong>ZZ"), "{}", opened.problem());
    assert!(number(&site, &seen("01"), customer).await > before.0 && number(&site, &seen("02"), customer).await == before.1 + 1);
}

#[tokio::test]
async fn forged_requests_and_injected_text_do_nothing() {
    let Some(site) = site(true).await else { return };
    let (mut b, _, customer) = join(&site, "시험<b>").await;
    let urlencoded = ("content-type", "application/x-www-form-urlencoded");
    for bad in [("sec-fetch-site", "cross-site"), ("origin", "https://evil.example"), ("origin", "null")] {
        let page = b.send("POST", "/my/inquiries", &[urlencoded, bad], b"category=01&title=x&body=y".to_vec()).await;
        assert_eq!(page.status, StatusCode::FORBIDDEN, "{bad:?}");
    }
    // 고객이 적은 태그는 글자 그대로 보인다. 직원 화면에서도 마찬가지다
    let page = b.get("/my/inquiries").await;
    let asked =
        b.submit(&page, "/my/inquiries", &[("title", "/x <script>alert(1)</script>"), ("body", "\"><img src=x onerror=alert(1)>")]).await;
    let id = number(&site, "SELECT max(inquiry_id) FROM digital.inquiry WHERE customer_id = id", customer).await;
    let mut host = staff(&site, "HOST").await;
    for page in [
        asked,
        host.get("/staff/inquiries").await,
        host.get(&format!("/staff/inquiries/{id}")).await,
        host.get(&format!("/staff/guests/{customer}")).await,
    ] {
        assert_eq!(page.status, StatusCode::OK, "{}", page.path);
        assert!(
            !page.body.contains("<script>alert") && !page.body.contains("<img src=x") && !page.body.contains("시험<b>"),
            "{}",
            page.path
        );
    }
    // 제어 문자나 지나치게 긴 글도 서버 오류로 이어지지 않는다
    for (title, body) in [("\0", "내용"), ("제목", "a\0b"), (&"가".repeat(5_000), "내용")] {
        let page = b.get("/my/inquiries").await;
        assert_eq!(b.submit(&page, "/my/inquiries", &[("title", title), ("body", body)]).await.status, StatusCode::UNPROCESSABLE_ENTITY);
    }
    // SQL 조각을 넣어도 검색어일 뿐이다
    let mut boss = staff(&site, "EXECUTIVE").await;
    for q in ["%27%3B%20DROP%20TABLE%20x%3B--", "%25", "%5C", "%00"] {
        for path in [
            "/staff/guests?q=",
            "/staff/admission?p=ICN&q=",
            "/staff/cage?p=ICN&q=",
            "/staff/hotel/reservations?q=",
            "/staff/tito?no=",
            "/staff/access-log?user=",
        ] {
            let page = boss.get(&format!("{path}{q}")).await;
            assert!(!page.status.is_server_error(), "{path}{q}: {}", page.status);
        }
    }
    // 로그인한 뒤 다른 사이트로 보내지 않는다
    let mut c = site.browser();
    let page = c.post("/login/demo", &fields(&[("persona", "1"), ("next", "https://evil.example/")])).await;
    assert_eq!(page.path, "/my");
}

#[tokio::test]
async fn repeated_wrong_passwords_lock_the_account() {
    let Some(site) = site(true).await else { return };
    let (mut b, login, _) = join(&site, "시험잠금").await;
    b.post("/logout", &Fields::new()).await;
    assert!(b.get("/my").await.path.starts_with("/login"));
    let limit = number(&site, "SELECT common.fn_param('LOGIN_MAX_FAIL')", 0).await;
    let attempt = |password: &'static str| fields(&[("login_id", &login), ("password", password), ("next", "/my")]);
    for _ in 0..limit {
        assert!(b.post("/login", &attempt("wrong-password-1")).await.problem().contains("맞지 않습니다"));
    }
    assert!(b.post("/login", &attempt(PASSWORD)).await.problem().contains("잠긴 계정"));
    site.db()
        .await
        .execute("UPDATE digital.online_account SET locked_until = now() - interval '1 second' WHERE login_id = $1", &[&login])
        .await
        .expect("잠금 해제");
    assert_eq!(b.post("/login", &attempt(PASSWORD)).await.path, "/my");
    // 없는 아이디도 같은 말로 답한다
    let unknown =
        b.browser_without_cookies().post("/login", &fields(&[("login_id", "nobody_here"), ("password", "wrong-password-1")])).await;
    assert!(unknown.problem().contains("맞지 않습니다"));
}

/// 비밀번호를 바꾸면 다른 기기의 로그인이 끊기고, 새 비밀번호로만 들어간다
#[tokio::test]
async fn a_new_password_ends_other_sessions() {
    let Some(site) = site(true).await else { return };
    let (mut b, login, _) = join(&site, "시험비번").await;
    let mut elsewhere = b.clone();
    let page = b.get("/my/profile").await;
    let path = "/my/profile/password";
    let next = "another-cloud-2027";
    let wrong = [("current", "wrong-password-1"), ("password", next), ("password2", next)];
    assert!(b.submit(&page, path, &wrong).await.problem().contains("지금 비밀번호"));
    let right = [("current", PASSWORD), ("password", next), ("password2", next)];
    let done = b.submit(&page, path, &right).await;
    assert!(done.flash().contains("비밀번호"), "{}", done.problem());
    assert!(elsewhere.get("/my").await.path.starts_with("/login"), "다른 기기는 다시 로그인해야 한다");
    assert_eq!(b.get("/my").await.path, "/my");
    let mut fresh = site.browser();
    let enter = |password: &'static str| fields(&[("login_id", &login), ("password", password), ("next", "/my")]);
    assert!(!fresh.post("/login", &enter(PASSWORD)).await.problem().is_empty());
    assert_eq!(fresh.post("/login", &enter(next)).await.path, "/my");
}

#[tokio::test]
async fn session_cookies_are_protected() {
    let Some(site) = site(true).await else { return };
    let mut b = site.browser();
    let page = b
        .send(
            "POST",
            "/staff/login/demo",
            &[("content-type", "application/x-www-form-urlencoded"), ("sec-fetch-site", "same-origin")],
            b"role=PIT".to_vec(),
        )
        .await;
    let cookie = page.headers.get("set-cookie").and_then(|v| v.to_str().ok()).expect("쿠키").to_string();
    assert!(cookie.starts_with("cb_staff=") && cookie.contains("HttpOnly") && cookie.contains("SameSite=Lax"), "{cookie}");
    let token = cookie["cb_staff=".len()..].split(';').next().unwrap().to_string();
    assert_eq!(token.len(), 64);
    // DB 에는 토큰의 해시만 있다
    let c = site.db().await;
    let plain: i64 = c.query_one("SELECT count(*) FROM digital.web_session WHERE token_hash = $1", &[&token]).await.expect("세션").get(0);
    assert_eq!(plain, 0);
    // 로그아웃하면 훔친 쿠키도 쓸 수 없다
    let mut thief = b.clone();
    assert_eq!(b.get("/staff").await.status, StatusCode::OK);
    b.post("/staff/logout", &Fields::new()).await;
    assert!(thief.get("/staff").await.path.starts_with("/staff/login"));
}

#[tokio::test]
async fn demo_login_can_be_switched_off() {
    let Some(site) = site(false).await else { return };
    let mut b = site.browser();
    for path in ["/login", "/staff/login"] {
        let page = b.get(path).await;
        assert!(page.status == StatusCode::OK && !page.body.contains("체험 고객으로") && !page.body.contains("체험 직원으로"), "{path}");
    }
    assert_eq!(b.enter_as("EXECUTIVE").await.status, StatusCode::NOT_FOUND);
    assert_eq!(b.post("/login/demo", &fields(&[("persona", "1")])).await.status, StatusCode::NOT_FOUND);
    // 명령줄에서 비밀번호를 정한 직원은 사번으로 들어온다
    let c = site.db().await;
    let user: String = c
        .query_one("SELECT min(user_id) FROM common.app_user WHERE role_code = 'HR' AND user_status = '01'", &[])
        .await
        .expect("직원")
        .get(0);
    casino_web::pages::staff::set_password(&c, &user, PASSWORD.into()).await.expect("비밀번호");
    assert!(casino_web::pages::staff::set_password(&c, &user, "short".into()).await.is_err());
    let page = b.post("/staff/login", &fields(&[("user_id", &user.to_lowercase()), ("password", PASSWORD)])).await;
    assert_eq!(page.path, "/staff", "{}", page.problem());
}

// ---------------------------------------------------------------------------
// 마감
// ---------------------------------------------------------------------------

/// 여러 날을 마감해도 원장과 전표, 칩스와 티켓이 1원까지 맞는다
#[tokio::test]
async fn the_books_balance_after_a_week_of_work() {
    let Some(site) = site(true).await else { return };
    let start = today(&site).await;
    let mut it = staff(&site, "IT_OPS").await;
    let page = it.get("/staff/day-close").await;
    let done = it.submit(&page, "/staff/day-close", &[("days", "7")]).await;
    assert!(done.flash().contains("마감"), "{} {}", done.status, done.problem());
    let end = today(&site).await;
    assert_eq!(end, start + Days::new(7));
    let c = site.db().await;
    let bad: Vec<String> = casino_build::verify::reconcile(&c)
        .await
        .expect("대사")
        .into_iter()
        .filter(|x| x.ok == Some(false))
        .map(|x| format!("{} {} = {}", x.group, x.item, x.value))
        .collect();
    assert!(bad.is_empty(), "{bad:#?}");
    let quality = format!("SELECT COALESCE(sum(error_count), 0) FROM dw.dq_result WHERE check_date >= DATE '{start}'");
    assert_eq!(number(&site, &quality, 0).await, 0);
    let jobs = format!("SELECT count(*) FROM common.batch_job_log WHERE business_date >= DATE '{start}' AND job_status <> '01'");
    assert_eq!(number(&site, &jobs, 0).await, 0);
    // 달이 바뀌었으니 감독기관에 낼 월별 보고가 생겼다
    let mut officer = staff(&site, "COMPLIANCE").await;
    let page = officer.get("/staff/compliance").await;
    let waiting = number(&site, "SELECT count(*) FROM compliance.regulatory_report WHERE report_status = '01'", 0).await;
    assert!(waiting > 0 || start.month() == end.month());
    if waiting > 0 {
        let sent = officer.submit(&page, "/staff/compliance/reports", &[]).await;
        assert!(sent.flash().contains("대기열"), "{}", sent.problem());
    }
    for _ in 0..3 {
        integration::drain(&site.state).await.expect("전송");
        c.execute("UPDATE integration.message SET next_attempt_at = now() WHERE message_status = '03'", &[]).await.expect("재시도");
    }
    assert_eq!(number(&site, "SELECT count(*) FROM compliance.regulatory_report WHERE report_status = '01'", 0).await, 0);
    assert_eq!(
        number(&site, "SELECT count(*) FROM compliance.regulatory_report WHERE report_status = '03' AND receipt_no IS NULL", 0).await,
        0
    );
    // 마감한 날의 기록은 고칠 수 없다
    let frozen = c.execute("UPDATE casino.table_day SET drop_amount = drop_amount + 1 WHERE business_date = $1", &[&start]).await;
    assert!(frozen.is_err(), "확정한 마감이 바뀌었습니다");
}

/// 두 사람이 동시에 마감 단추를 눌러도 하루씩만 넘어간다
#[tokio::test]
async fn two_people_cannot_close_the_same_day() {
    let Some(site) = site(true).await else { return };
    let before = today(&site).await;
    let mut it = staff(&site, "IT_OPS").await;
    let mut other = it.clone();
    let page = it.get("/staff/day-close").await;
    let (x, y) =
        tokio::join!(it.submit(&page, "/staff/day-close", &[("days", "1")]), other.submit(&page, "/staff/day-close", &[("days", "1")]));
    let closed = [&x, &y].iter().filter(|p| p.flash().contains("마감")).count() as u64;
    assert!(
        closed >= 1 && !x.status.is_server_error() && !y.status.is_server_error(),
        "{} {} / {} {}",
        x.status,
        x.problem(),
        y.status,
        y.problem()
    );
    assert_eq!(today(&site).await, before + Days::new(closed));
    assert_eq!(number(&site, "SELECT count(*) FROM common.business_day WHERE day_status = '01'", 0).await, 1);
}

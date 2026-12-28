//! 카지노 마감: 영업 종료 → 테이블 칩스 → 드롭박스 계수 → 머신 현금함 → 케이지 실사 → 차이 사유 → 확정
//!
//! 세는 사람에게는 예상 금액을 보여 주지 않는다. 저장한 뒤에 차이가 드러나고, 사유를 적어야 확정할 수 있다.

use chrono::{DateTime, NaiveDate, Utc};
use deadpool_postgres::{GenericClient, Transaction};

use super::codes::Codes;
use super::{Input, param, today};
use crate::db::{all, exec, one, opt, value};
use crate::error::{AppError, AppResult, rule};
use crate::row_struct;

row_struct! {
    /// 사업장 하루의 마감 진행 상황
    pub struct Progress {
        pub property_code: String,
        pub property_name: String,
        pub business_date: NaiveDate,
        pub close_status: String,
        pub tables: i64,
        pub trays: i64,
        pub table_count: bool,
        pub machine_count: bool,
        pub cage: bool,
        pub variances: i64,
        pub unexplained: i64,
        pub confirmed_by: Option<String>,
        pub confirmed_at: Option<DateTime<Utc>>,
        pub total_win: i64,
    }
}

impl Progress {
    /// 지금 할 차례인 단계(1~7). 확정까지 끝났으면 8
    pub fn step(&self) -> i32 {
        if self.close_status == "03" {
            8
        } else if self.close_status == "01" {
            1
        } else if self.trays < self.tables {
            2
        } else if !self.table_count {
            3
        } else if !self.machine_count {
            4
        } else if !self.cage {
            5
        } else if self.unexplained > 0 {
            6
        } else {
            7
        }
    }
    /// 화면에서 단계의 모양
    pub fn mark(&self, step: i32) -> &'static str {
        match self.step() {
            now if now > step => "done",
            now if now == step => "now",
            _ => "",
        }
    }
    pub fn now(&self, step: i32) -> bool {
        self.step() == step
    }
    pub fn passed(&self, step: i32) -> bool {
        self.step() > step
    }
    pub fn status_name(&self) -> &'static str {
        match self.step() {
            8 => "확정",
            1 => "영업중",
            2 => "테이블 칩스",
            3 => "드롭박스 계수",
            4 => "머신 현금함",
            5 => "케이지 실사",
            6 => "차이 사유",
            _ => "확정 대기",
        }
    }
    pub fn tone(&self) -> &'static str {
        match self.step() {
            8 => "good",
            1 => "off",
            6 => "bad",
            _ => "warn",
        }
    }
}

const PROGRESS: &str = "SELECT p.property_code::text AS property_code, p.short_name AS property_name, d.business_date, COALESCE(d.close_status, '01') AS close_status, \
    (SELECT count(*) FROM casino.table_day t WHERE t.property_code = p.property_code AND t.business_date = d.business_date) AS tables, \
    (SELECT count(*) FROM casino.table_day t WHERE t.property_code = p.property_code AND t.business_date = d.business_date AND t.day_status <> '01') AS trays, \
    EXISTS (SELECT 1 FROM casino.count_session s WHERE s.property_code = p.property_code AND s.business_date = d.business_date AND s.count_type = '01') AS table_count, \
    EXISTS (SELECT 1 FROM casino.count_session s WHERE s.property_code = p.property_code AND s.business_date = d.business_date AND s.count_type = '02') AS machine_count, \
    EXISTS (SELECT 1 FROM cage.cage_day c WHERE c.property_code = p.property_code AND c.business_date = d.business_date AND c.day_status <> '01') AS cage, \
    (SELECT count(*) FROM casino.variance v WHERE v.property_code = p.property_code AND v.business_date = d.business_date AND v.diff_amount <> 0) AS variances, \
    (SELECT count(*) FROM casino.variance v WHERE v.property_code = p.property_code AND v.business_date = d.business_date AND v.diff_amount <> 0 AND v.reason_code IS NULL) AS unexplained, \
    (SELECT user_name FROM common.app_user u WHERE u.user_id = d.confirmed_by) AS confirmed_by, d.confirmed_at, COALESCE(d.total_win, 0)::bigint AS total_win \
  FROM casino.casino_day d JOIN resort.property p USING (property_code)";

pub async fn progress(c: &impl GenericClient, property: &str, date: NaiveDate) -> anyhow::Result<Option<Progress>> {
    opt(c, &format!("{PROGRESS} WHERE d.property_code = $1 AND d.business_date = $2"), &[&property, &date]).await
}

pub async fn today_progress(c: &impl GenericClient) -> anyhow::Result<Vec<Progress>> {
    all(c, &format!("{PROGRESS} WHERE d.business_date = common.fn_business_date() ORDER BY p.sort_order"), &[]).await
}

/// 오늘의 마감 행을 잠그고 지금 단계를 확인한다. 두 사람이 같은 단계를 동시에 저장하지 못한다
async fn at_step(tx: &Transaction<'_>, property: &str, allowed: std::ops::RangeInclusive<i32>) -> AppResult<Progress> {
    exec(
        tx,
        "SELECT 1 FROM casino.casino_day WHERE property_code = $1 AND business_date = common.fn_business_date() FOR UPDATE",
        &[&property],
    )
    .await?;
    let p = progress(tx, property, today(tx).await?).await?.ok_or(AppError::NotFound)?;
    if p.step() == 8 {
        return rule("이미 확정한 마감입니다.");
    }
    if !allowed.contains(&p.step()) {
        return rule(format!("지금은 '{}' 단계입니다. 앞 단계부터 끝내 주세요.", p.status_name()));
    }
    Ok(p)
}

/// 영업을 마친다. 데모 데이터에서는 아직 지나지 않은 시간의 손님과 게임을 여기서 만든다
pub async fn end_play(tx: &Transaction<'_>, property: &str) -> AppResult<()> {
    at_step(tx, property, 1..=1).await?;
    exec(tx, "CALL sim.casino_play(common.fn_business_date(), common.fn_business_date(), 9, 24, $1::text)", &[&property]).await?;
    exec(tx, "CALL sim.approve_comps(common.fn_business_date(), common.fn_business_date())", &[]).await?;
    super::casino::refresh(tx, property).await?;
    exec(tx, "SELECT casino.fn_receive_meters(common.fn_business_date(), common.fn_business_date(), $1::text)", &[&property]).await?;
    exec(tx, "SELECT casino.fn_summarize_day(common.fn_business_date(), common.fn_business_date(), $1::text)", &[&property]).await?;
    Ok(())
}

row_struct! {
    /// 액면 한 줄. 모의 값은 '모의 값 채우기'를 눌렀을 때만 넣는다
    pub struct Face {
        pub code: String,
        pub face: i64,
        pub label: String,
        pub quantity: Option<i64>,
    }
}

row_struct! {
    pub struct Tray {
        pub table_id: i32,
        pub table_no: String,
        pub game_name: String,
        pub property_code: String,
        pub opening: i64,
        pub fill: i64,
        pub credit: i64,
        pub closing: Option<i64>,
        pub day_status: String,
        /// 기록대로라면 트레이에 있어야 할 칩스. 저장한 뒤에만 보여 준다
        pub theory: i64,
    }
}

pub async fn tray(c: &impl GenericClient, table_id: i32) -> anyhow::Result<Option<Tray>> {
    opt(
        c,
        "SELECT d.table_id, t.table_no, g.game_name, d.property_code::text AS property_code, d.opening_amount::bigint AS opening, d.fill_amount::bigint AS fill, d.credit_amount::bigint AS credit, d.closing_amount::bigint AS closing, d.day_status, \
                (d.opening_amount + d.fill_amount - d.credit_amount - COALESCE(s.cash, 0) + COALESCE(s.win, 0))::bigint AS theory \
           FROM casino.table_day d JOIN casino.gaming_table t USING (table_id) JOIN casino.game g USING (game_code) \
           LEFT JOIN LATERAL (SELECT sum(cash_in) AS cash, sum(casino_win) AS win FROM casino.play_session x WHERE x.table_id = d.table_id AND x.business_date = d.business_date) s ON true \
          WHERE d.table_id = $1 AND d.business_date = common.fn_business_date()",
        &[&table_id],
    )
    .await
}

/// 칩스 액면 목록. `amount` 를 주면 그 금액을 액면별로 나눈 수량을 함께 준다
pub async fn chip_faces(c: &impl GenericClient, amount: Option<i64>) -> anyhow::Result<Vec<Face>> {
    all(
        c,
        "SELECT d.chip_code AS code, d.face_value::bigint AS face, to_char(d.face_value, 'FM999,999,999') || '원 ' || d.color_name AS label, CASE WHEN $1::bigint IS NOT NULL THEN COALESCE(s.quantity, 0)::bigint END AS quantity \
           FROM casino.chip_denomination d LEFT JOIN casino.fn_split_chips(COALESCE($1::bigint, 0)) s ON s.chip_code = d.chip_code ORDER BY d.face_value DESC",
        &[&amount],
    )
    .await
}

pub async fn cash_faces(c: &impl GenericClient, amount: Option<i64>) -> anyhow::Result<Vec<Face>> {
    all(
        c,
        "SELECT v.face::text AS code, v.face, to_char(v.face, 'FM999,999') || '원권' AS label, CASE WHEN $1::bigint IS NOT NULL THEN COALESCE(s.quantity, 0)::bigint END AS quantity \
           FROM (VALUES (50000::bigint), (10000), (5000), (1000)) v(face) LEFT JOIN cage.fn_split_cash(COALESCE($1::bigint, 0)) s ON s.face_value = v.face ORDER BY v.face DESC",
        &[&amount],
    )
    .await
}

/// 테이블 한 대의 칩스를 액면별로 세어 마감한다. 계수 전까지는 다시 세어 고칠 수 있다
pub async fn close_tray(tx: &Transaction<'_>, input: &Input<'_>, table_id: i32, property: &str, user_id: &str) -> AppResult<()> {
    at_step(tx, property, 2..=3).await?;
    let faces = chip_faces(tx, None).await?;
    let mut total = 0;
    exec(tx, "DELETE FROM casino.table_day_chip WHERE table_id = $1 AND business_date = common.fn_business_date()", &[&table_id]).await?;
    for f in &faces {
        let n = input.count(&format!("q_{}", f.code), &format!("{} 수량", f.label))?;
        if n > 1_000_000 {
            return rule(format!("{} 수량이 너무 많습니다.", f.label));
        }
        if n > 0 {
            total += n * f.face;
            exec(
                tx,
                "INSERT INTO casino.table_day_chip (table_id, business_date, chip_code, quantity, amount) VALUES ($1, common.fn_business_date(), $2, $3::bigint::int, $4::bigint)",
                &[&table_id, &f.code, &n, &(n * f.face)],
            )
            .await?;
        }
    }
    if total == 0 {
        return rule("액면별 수량을 적어 주세요. 빈 트레이라면 기준보유액만큼 필을 받은 뒤 마감합니다.");
    }
    let n = exec(
        tx,
        "UPDATE casino.table_day SET closing_amount = $2::bigint, day_status = '02', closed_at = common.fn_after_hours('30 hours'), closed_by = $3 WHERE table_id = $1 AND business_date = common.fn_business_date() AND day_status IN ('01','02')",
        &[&table_id, &total, &user_id],
    )
    .await?;
    if n == 0 {
        return rule("이미 계수까지 끝난 테이블입니다.");
    }
    Ok(())
}

row_struct! {
    /// 계수할 드롭박스나 현금함 하나
    pub struct Box {
        pub id: i32,
        pub unit_no: String,
        pub expected: i64,
        pub counted: Option<i64>,
    }
}

/// `kind` 는 COUNT_TYPE 코드: 01 테이블 드롭박스, 02 머신 현금함
pub async fn boxes(c: &impl GenericClient, property: &str, kind: &str) -> anyhow::Result<Vec<Box>> {
    let sql = if kind == "01" {
        "SELECT d.table_id AS id, t.table_no AS unit_no, d.rated_drop::bigint AS expected, d.drop_amount::bigint AS counted FROM casino.table_day d JOIN casino.gaming_table t USING (table_id) \
          WHERE d.property_code = $1 AND d.business_date = common.fn_business_date() AND d.rated_drop > 0 ORDER BY t.table_no"
    } else {
        "SELECT d.machine_id AS id, m.machine_no AS unit_no, d.bill_in::bigint AS expected, d.counted_cash::bigint AS counted FROM casino.machine_day d JOIN casino.gaming_machine m USING (machine_id) \
          WHERE d.property_code = $1 AND d.business_date = common.fn_business_date() AND d.bill_in > 0 ORDER BY m.machine_no"
    };
    all(c, sql, &[&property]).await
}

/// 드롭박스나 현금함을 계수해 집계표를 남긴다. 계산, 집계표, 감독은 서로 다른 세 사람이고 분리 열쇠는 또 다른 사람이 갖는다(영업준칙)
pub async fn save_count(tx: &Transaction<'_>, input: &Input<'_>, property: &str, kind: &str) -> AppResult<()> {
    let own = if kind == "01" { 3 } else { 4 };
    at_step(tx, property, own..=7).await?;
    let mut staff = Vec::new();
    for (key, label, role) in [
        ("counter", "계산한 사람", "COUNT"),
        ("recorder", "집계표를 적은 사람", "COUNT"),
        ("supervisor", "감독한 사람", "COUNT"),
        ("key", "분리 열쇠를 가진 사람", "CASINO_MANAGER"),
    ] {
        let id = input.text(key, label, 30)?;
        let known = exec(
            tx,
            "SELECT 1 FROM common.app_user WHERE user_id = $1 AND role_code = $2 AND user_status = '01' AND (property_code = $3 OR property_code IS NULL)",
            &[&id, &role, &property],
        )
        .await?;
        if known == 0 {
            return rule(format!("{label}을 목록에서 골라 주세요."));
        }
        if staff.contains(&id) {
            return rule("계산, 집계표, 감독, 분리 열쇠는 서로 다른 네 사람이 맡아야 합니다.");
        }
        staff.push(id);
    }
    let list = boxes(tx, property, kind).await?;
    let mut lines = Vec::new();
    for b in &list {
        lines.push((b, input.count(&format!("c_{}", b.id), &format!("{} 금액", b.unit_no))?));
    }
    let (expected, counted) = lines.iter().fold((0, 0), |(e, c), (b, n)| (e + b.expected, c + n));
    // 다시 세면 앞 집계표를 지우고 새로 쓴다. 확정 전까지만 할 수 있다
    exec(tx, "DELETE FROM casino.count_line WHERE count_id IN (SELECT count_id FROM casino.count_session WHERE property_code = $1 AND business_date = common.fn_business_date() AND count_type = $2)", &[&property, &kind]).await?;
    exec(
        tx,
        "DELETE FROM casino.count_session WHERE property_code = $1 AND business_date = common.fn_business_date() AND count_type = $2",
        &[&property, &kind],
    )
    .await?;
    exec(
        tx,
        "DELETE FROM casino.variance WHERE property_code = $1 AND business_date = common.fn_business_date() AND variance_type = $2",
        &[&property, &kind],
    )
    .await?;
    let id: i64 = value(
        tx,
        "INSERT INTO casino.count_session (property_code, business_date, count_type, started_at, ended_at, counter_user_id, recorder_user_id, supervisor_user_id, removal_key_user_id, expected_amount, counted_amount, count_status) \
         VALUES ($1, common.fn_business_date(), $2::text, common.fn_after_hours(CASE $2::text WHEN '01' THEN interval '30 hours 10 minutes' ELSE interval '31 hours' END), common.fn_after_hours(CASE $2::text WHEN '01' THEN interval '30 hours 50 minutes' ELSE interval '31 hours 40 minutes' END), $3, $4, $5, $6, $7::bigint, $8::bigint, '02') RETURNING count_id",
        &[&property, &kind, &staff[0], &staff[1], &staff[2], &staff[3], &expected, &counted],
    )
    .await?;
    for (i, (b, n)) in lines.iter().enumerate() {
        let (table, machine) = if kind == "01" { (Some(b.id), None) } else { (None, Some(b.id)) };
        exec(
            tx,
            "INSERT INTO casino.count_line (count_id, line_no, table_id, machine_id, expected_amount, counted_amount) VALUES ($1, $2, $3, $4, $5::bigint, $6::bigint)",
            &[&id, &(i as i32 + 1), &table, &machine, &b.expected, n],
        )
        .await?;
        if *n != b.expected {
            exec(
                tx,
                "INSERT INTO casino.variance (property_code, business_date, variance_type, table_id, machine_id, expected_amount, actual_amount) VALUES ($1, common.fn_business_date(), $2, $3, $4, $5::bigint, $6::bigint)",
                &[&property, &kind, &table, &machine, &b.expected, n],
            )
            .await?;
        }
        let sql = if kind == "01" {
            "UPDATE casino.table_day SET drop_amount = $2::bigint, day_status = '03' WHERE table_id = $1 AND business_date = common.fn_business_date()"
        } else {
            "UPDATE casino.machine_day SET counted_cash = $2::bigint, day_status = '03' WHERE machine_id = $1 AND business_date = common.fn_business_date()"
        };
        exec(tx, sql, &[&b.id, n]).await?;
    }
    // 드롭이 없던 테이블과 쓰지 않은 머신은 0 으로 닫는다
    let rest = if kind == "01" {
        "UPDATE casino.table_day SET drop_amount = 0, day_status = '03' WHERE property_code = $1 AND business_date = common.fn_business_date() AND day_status = '02'"
    } else {
        "UPDATE casino.machine_day SET counted_cash = 0, day_status = '03' WHERE property_code = $1 AND business_date = common.fn_business_date() AND day_status = '01'"
    };
    exec(tx, rest, &[&property]).await?;
    // 케이지 실사를 먼저 해 두었다면 계수실에서 넘어온 현금이 달라졌으므로 다시 세게 한다
    exec(tx, "DELETE FROM casino.variance WHERE property_code = $1 AND business_date = common.fn_business_date() AND variance_type IN ('03','04')", &[&property]).await?;
    exec(tx, "DELETE FROM cage.cage_count WHERE property_code = $1 AND business_date = common.fn_business_date()", &[&property]).await?;
    exec(tx, "UPDATE cage.cage_day SET day_status = '01', counted_cash = NULL, counted_chip = NULL, counted_by = NULL, verified_by = NULL, counted_at = NULL WHERE property_code = $1 AND business_date = common.fn_business_date()", &[&property]).await?;
    super::casino::refresh(tx, property).await?;
    Ok(())
}

row_struct! {
    pub struct CagePosition {
        pub opening_cash: i64,
        pub cash_in: i64,
        pub cash_out: i64,
        pub count_in: i64,
        pub bank_in: i64,
        pub bank_out: i64,
        pub expected_cash: i64,
        pub counted_cash: Option<i64>,
        pub expected_chip: i64,
        pub counted_chip: Option<i64>,
        pub day_status: String,
    }
}

pub async fn cage_position(c: &impl GenericClient, property: &str) -> anyhow::Result<CagePosition> {
    one(
        c,
        "SELECT opening_cash::bigint AS opening_cash, cash_in::bigint AS cash_in, cash_out::bigint AS cash_out, count_in::bigint AS count_in, bank_in::bigint AS bank_in, bank_out::bigint AS bank_out, expected_cash::bigint AS expected_cash, \
                counted_cash::bigint AS counted_cash, expected_chip::bigint AS expected_chip, counted_chip::bigint AS counted_chip, day_status FROM cage.cage_day WHERE property_code = $1 AND business_date = common.fn_business_date()",
        &[&property],
    )
    .await
}

/// 케이지 현금과 칩스를 권종별로 실사한다. 센 사람과 확인한 사람이 달라야 한다
pub async fn save_cage(tx: &Transaction<'_>, input: &Input<'_>, property: &str, user_id: &str) -> AppResult<()> {
    at_step(tx, property, 5..=7).await?;
    let verifier = input.text("verifier", "확인한 사람", 30)?;
    if verifier == user_id {
        return rule("센 사람과 확인한 사람이 달라야 합니다.");
    }
    if exec(tx, "SELECT 1 FROM common.app_user WHERE user_id = $1 AND role_code IN ('CAGE','CASINO_MANAGER') AND user_status = '01' AND (property_code = $2 OR property_code IS NULL)", &[&verifier, &property]).await? == 0 {
        return rule("확인한 사람을 목록에서 골라 주세요.");
    }
    exec(tx, "DELETE FROM casino.variance WHERE property_code = $1 AND business_date = common.fn_business_date() AND variance_type IN ('03','04')", &[&property]).await?;
    exec(tx, "DELETE FROM cage.cage_count WHERE property_code = $1 AND business_date = common.fn_business_date()", &[&property]).await?;
    exec(
        tx,
        "UPDATE cage.cage_day SET day_status = '01' WHERE property_code = $1 AND business_date = common.fn_business_date()",
        &[&property],
    )
    .await?;
    super::casino::refresh(tx, property).await?;
    let mut totals = [0i64; 2];
    for (i, faces) in [cash_faces(tx, None).await?, chip_faces(tx, None).await?].iter().enumerate() {
        let item = if i == 0 { "01" } else { "02" };
        for f in faces {
            let n = input.count(&format!("q_{}", f.code), &format!("{} 수량", f.label))?;
            if n > 100_000_000 {
                return rule(format!("{} 수량이 너무 많습니다.", f.label));
            }
            if n > 0 {
                totals[i] += n * f.face;
                exec(
                    tx,
                    "INSERT INTO cage.cage_count (property_code, business_date, item_type, face_value, quantity, amount) VALUES ($1, common.fn_business_date(), $2, $3::bigint, $4::bigint::int, $5::bigint)",
                    &[&property, &item, &f.face, &n, &(n * f.face)],
                )
                .await?;
            }
        }
    }
    if totals[0] == 0 || totals[1] == 0 {
        return rule("현금과 칩스를 모두 세어 적어 주세요.");
    }
    let p = cage_position(tx, property).await?;
    for (kind, expected, actual) in [("03", p.expected_cash, totals[0]), ("04", p.expected_chip, totals[1])] {
        if expected != actual {
            exec(
                tx,
                "INSERT INTO casino.variance (property_code, business_date, variance_type, expected_amount, actual_amount) VALUES ($1, common.fn_business_date(), $2, $3::bigint, $4::bigint)",
                &[&property, &kind, &expected, &actual],
            )
            .await?;
        }
    }
    exec(
        tx,
        "UPDATE cage.cage_day SET counted_cash = $2::bigint, counted_chip = $3::bigint, day_status = '02', counted_by = $4, verified_by = $5, counted_at = common.fn_after_hours('32 hours') WHERE property_code = $1 AND business_date = common.fn_business_date()",
        &[&property, &totals[0], &totals[1], &user_id, &verifier],
    )
    .await?;
    Ok(())
}

/// 차이 사유를 적는다. 기준 금액을 넘으면 서베일런스에 계수 영상 확인을 맡긴다
pub async fn explain(
    tx: &Transaction<'_>,
    codes: &Codes,
    input: &Input<'_>,
    variance_id: i64,
    property: &str,
    user_id: &str,
) -> AppResult<()> {
    at_step(tx, property, 3..=7).await?;
    let reason = input.code(codes, "VARIANCE_REASON", "reason", "차이 사유")?;
    let note = input.text("note", "설명", 500)?;
    let limit = param(tx, "VARIANCE_ALERT").await? as i64;
    let diff: i64 = {
        let found: Option<Diff> = opt(
            tx,
            "UPDATE casino.variance SET reason_code = $3, explanation = $4, explained_by = $5, explained_at = common.fn_after_hours('32 hours 20 minutes'), variance_status = CASE WHEN abs(diff_amount) >= $6::bigint THEN '03' ELSE '02' END \
              WHERE variance_id = $1 AND property_code = $2 AND business_date = common.fn_business_date() RETURNING diff_amount::bigint AS diff",
            &[&variance_id, &property, &reason, &note, &user_id, &limit],
        )
        .await?;
        found.ok_or(AppError::NotFound)?.diff
    };
    if diff.abs() >= limit {
        exec(
            tx,
            "INSERT INTO surveillance.alert (property_code, business_date, alert_at, alert_type, severity, title, table_id, machine_id, camera_id, source_id) \
             SELECT v.property_code, v.business_date, COALESCE((SELECT s.ended_at FROM casino.count_session s WHERE s.property_code = v.property_code AND s.business_date = v.business_date AND s.count_type = v.variance_type), common.fn_after_hours('32 hours')), '03', '03', '마감 차이 ' || to_char(v.diff_amount, 'FM999,999,999,999') || '원', v.table_id, v.machine_id, \
                    (SELECT min(camera_id) FROM surveillance.camera c WHERE c.property_code = v.property_code AND c.scene_code = CASE WHEN v.variance_type IN ('01','02') THEN '04' ELSE '02' END), v.variance_id \
               FROM casino.variance v WHERE v.variance_id = $1 AND NOT EXISTS (SELECT 1 FROM surveillance.alert a WHERE a.alert_type = '03' AND a.source_id = v.variance_id AND a.business_date = v.business_date)",
            &[&variance_id],
        )
        .await?;
    }
    Ok(())
}

row_struct! {
    struct Diff {
        diff: i64,
    }
}

/// 아직 입력하지 않은 항목을 모의 값으로 채운다. 이미 입력한 값은 그대로 둔다
pub async fn fill_rest(tx: &Transaction<'_>, property: &str) -> AppResult<()> {
    let p = at_step(tx, property, 1..=7).await?;
    if p.step() == 1 {
        end_play(tx, property).await?;
    }
    exec(tx, "CALL sim.count_casino(common.fn_business_date(), common.fn_business_date(), $1::text)", &[&property]).await?;
    exec(tx, "SELECT casino.fn_summarize_day(common.fn_business_date(), common.fn_business_date(), $1::text)", &[&property]).await?;
    Ok(())
}

/// 오늘 드롭박스, 현금함, 케이지 가운데 하나라도 직접 센 사람인가
pub async fn counted_by(c: &impl GenericClient, property: &str, user_id: &str) -> anyhow::Result<bool> {
    value(
        c,
        "SELECT EXISTS (SELECT 1 FROM casino.count_session WHERE property_code = $1 AND business_date = common.fn_business_date() AND $2 IN (counter_user_id, recorder_user_id, supervisor_user_id)) \
             OR EXISTS (SELECT 1 FROM cage.cage_day WHERE property_code = $1 AND business_date = common.fn_business_date() AND counted_by = $2)",
        &[&property, &user_id],
    )
    .await
}

/// 마감을 확정한다. 세는 일을 한 사람은 확정할 수 없다
pub async fn confirm(tx: &Transaction<'_>, property: &str, user_id: &str) -> AppResult<()> {
    at_step(tx, property, 7..=7).await?;
    if counted_by(tx, property, user_id).await? {
        return rule("직접 센 사람은 마감을 확정할 수 없습니다. 다른 감독자가 확정해 주세요.");
    }
    exec(
        tx,
        "SELECT casino.fn_confirm_day(common.fn_business_date(), common.fn_business_date(), $1::text, $2::text)",
        &[&property, &user_id],
    )
    .await?;
    exec(
        tx,
        "INSERT INTO audit.audit_log (logged_at, user_id, action_type, target_schema, target_table, target_key, app_name) VALUES (now(), $2, 'APPROVE', 'casino', 'casino_day', $1 || ':' || common.fn_business_date(), 'casino-web')",
        &[&property, &user_id],
    )
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(close: &str, trays: i64, flags: [bool; 3], unexplained: i64) -> Progress {
        Progress {
            property_code: "ICN".into(),
            property_name: "인천".into(),
            business_date: NaiveDate::from_ymd_opt(2026, 12, 27).unwrap(),
            close_status: close.into(),
            tables: 3,
            trays,
            table_count: flags[0],
            machine_count: flags[1],
            cage: flags[2],
            variances: unexplained,
            unexplained,
            confirmed_by: None,
            confirmed_at: None,
            total_win: 0,
        }
    }

    #[test]
    fn steps_follow_the_order_of_the_count_room() {
        assert_eq!(at("01", 0, [false; 3], 0).step(), 1);
        assert_eq!(at("02", 2, [false; 3], 0).step(), 2);
        assert_eq!(at("02", 3, [false; 3], 0).step(), 3);
        assert_eq!(at("02", 3, [true, false, false], 1).step(), 4);
        assert_eq!(at("02", 3, [true, true, false], 1).step(), 5);
        assert_eq!(at("02", 3, [true; 3], 1).step(), 6, "사유를 적기 전에는 확정할 수 없다");
        assert_eq!(at("02", 3, [true; 3], 0).step(), 7);
        assert_eq!(at("03", 3, [true; 3], 0).step(), 8);
        let p = at("02", 3, [true, false, false], 0);
        assert_eq!([1, 3, 4, 5].map(|s| p.mark(s)), ["done", "done", "now", ""]);
    }
}

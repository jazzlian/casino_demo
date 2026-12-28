//! 외부 연동: 보낼 전문을 업무와 같은 트랜잭션에서 대기열에 넣고, 뒤에서 도는 작업자가 하나씩 꺼내 보낸다.
//!
//! 업무가 취소되면 전문도 함께 사라지고, 상대가 받지 못하면 정해진 간격으로 다시 보낸다. 같은 전문이 두 번 갈 수는 있지만
//! 열쇠가 같으므로 상대가 같은 접수번호를 돌려준다. 정해진 횟수를 넘기거나 상대가 내용을 거절하면 멈추고 사람을 기다린다.

use std::time::{Duration, Instant};

use anyhow::Result;
use deadpool_postgres::{GenericClient, Transaction};
use serde_json::Value;

use crate::AppState;
use crate::db::{exec, opt, value};
use crate::error::{AppResult, rule};
use crate::partner::{self, Reply};
use crate::row_struct;

/// 전문을 대기열에 넣는다. 같은 연동의 같은 열쇠는 한 번만 들어간다
pub async fn enqueue(
    tx: &impl GenericClient,
    interface: &str,
    property: Option<&str>,
    key: &str,
    body: &Value,
    source: &str,
    source_id: i64,
) -> Result<i64> {
    value(
        tx,
        "SELECT integration.fn_enqueue($1::text, $2::text, $3::text, $4, $5::text, $6::bigint)",
        &[&interface, &property, &key, body, &source, &source_id],
    )
    .await
}

/// 상대에게 보내는 방법
#[derive(Clone)]
pub enum Link {
    /// 이 프로그램 안의 모의 기관이 바로 답한다
    InProcess,
    /// `casino partner` 로 띄운 모의 기관 서버에 HTTP 로 보낸다
    Http(std::sync::Arc<partner::Caller>),
}

row_struct! {
    struct Due {
        message_id: i64,
        created_at: chrono::DateTime<chrono::Utc>,
        message_key: String,
        payload: Value,
        attempt_count: i32,
        endpoint_path: String,
        timeout_ms: i32,
        max_attempts: i32,
        retry_minutes: i32,
        source_type: Option<String>,
        source_id: Option<i64>,
    }
}

/// 보낼 때가 된 전문 하나를 처리한다. 보낼 것이 없으면 `false`
///
/// 행을 잠근 채로 보내므로 작업자가 여럿이어도 같은 전문을 동시에 보내지 않는다. 도중에 프로그램이 꺼지면 잠금이 풀려 다시 보낸다
pub async fn send_one(state: &AppState) -> Result<bool> {
    let mut c = state.pool.get().await?;
    let tx = crate::db::begin(&mut c, "SYSTEM").await?;
    let due: Option<Due> = opt(
        &tx,
        "SELECT m.message_id, m.created_at, m.message_key, m.payload, m.attempt_count::int AS attempt_count, i.endpoint_path, i.timeout_ms::int AS timeout_ms, i.max_attempts::int AS max_attempts, i.retry_minutes::int AS retry_minutes, m.source_type, m.source_id \
           FROM integration.message m JOIN integration.interface i USING (interface_code) WHERE m.message_status IN ('01','03') AND i.interface_status = '01' AND m.next_attempt_at <= now() ORDER BY m.next_attempt_at, m.message_id LIMIT 1 FOR UPDATE OF m SKIP LOCKED",
        &[],
    )
    .await?;
    let Some(m) = due else { return Ok(false) };
    let started = Instant::now();
    let limit = Duration::from_millis(m.timeout_ms as u64);
    let reply = match &state.link {
        Link::InProcess => partner::answer(&m.endpoint_path, &m.message_key, m.attempt_count + 1, &m.payload),
        Link::Http(caller) => tokio::time::timeout(limit, caller.call(&m.endpoint_path, &m.message_key, m.attempt_count + 1, &m.payload))
            .await
            .unwrap_or_else(|_| Ok(Reply::timeout()))
            .unwrap_or_else(|e| Reply::down(&e.to_string())),
    };
    let elapsed = if reply.code == "TIMEOUT" { m.timeout_ms } else { (started.elapsed().as_millis() as i32).max(1) };
    finish(&tx, &m, &reply, elapsed).await?;
    tx.commit().await?;
    Ok(true)
}

async fn finish(tx: &Transaction<'_>, m: &Due, reply: &Reply, elapsed: i32) -> Result<()> {
    let tries = m.attempt_count + 1;
    exec(
        tx,
        "INSERT INTO integration.message_attempt (attempted_at, message_id, attempt_no, elapsed_ms, result_code, result_message) VALUES (now(), $1, $2::int::smallint, $3, $4, $5)",
        &[&m.message_id, &tries, &elapsed, &reply.code, &reply.message],
    )
    .await?;
    let (status, wait) = if reply.ok() {
        ("02", None)
    } else if reply.retry() && tries < m.max_attempts {
        ("03", Some(m.retry_minutes))
    } else {
        ("04", None)
    };
    exec(
        tx,
        "UPDATE integration.message SET message_status = $3::text, attempt_count = $4::int::smallint, next_attempt_at = CASE WHEN $5::int IS NOT NULL THEN now() + make_interval(mins => $5::int) END, completed_at = CASE WHEN $3::text = '02' THEN now() END, response_code = $6, response_message = $7, receipt_no = $8 \
          WHERE message_id = $1 AND created_at = $2",
        &[&m.message_id, &m.created_at, &status, &tries, &wait, &reply.code, &reply.message, &reply.receipt_no],
    )
    .await?;
    // 결과를 업무 표에 돌려준다. 내용을 거절당한 보고만 반려로 바꾸고, 통신이 안 된 보고는 전송중으로 둔다
    let table = match m.source_type.as_deref() {
        Some("CTR") => ("compliance.ctr_report", "ctr_id"),
        Some("STR") => ("compliance.str_report", "str_id"),
        Some("REPORT") => ("compliance.regulatory_report", "report_id"),
        _ => return Ok(()),
    };
    if reply.ok() {
        let sql = format!(
            "UPDATE {} SET report_status = '03', accepted_at = common.fn_business_now(), receipt_no = $2 WHERE {} = $1",
            table.0, table.1
        );
        exec(tx, &sql, &[&m.source_id, &reply.receipt_no]).await?;
    } else if !reply.retry() {
        let sql = format!("UPDATE {} SET report_status = '04' WHERE {} = $1", table.0, table.1);
        exec(tx, &sql, &[&m.source_id]).await?;
    }
    Ok(())
}

/// 밀린 전문을 모두 보낸다. 시험과 마감 직후에 쓴다
pub async fn drain(state: &AppState) -> Result<usize> {
    let mut n = 0;
    while send_one(state).await? {
        n += 1;
    }
    Ok(n)
}

/// 서버가 떠 있는 동안 대기열을 지켜본다. DB 가 잠시 끊겨도 멈추지 않는다
pub async fn run(state: AppState) {
    loop {
        match drain(&state).await {
            Ok(0) => {}
            Ok(n) => tracing::info!("외부 연동 전문 {n}건을 처리했습니다"),
            Err(e) => tracing::warn!("외부 연동 처리 중 오류: {e:#}"),
        }
        tokio::select! {
            () = tokio::time::sleep(Duration::from_secs(3)) => {}
            () = state.wake.notified() => {}
        }
    }
}

/// 내용을 거절당한 보고인가. 같은 내용을 다시 보내도 소용없어 준법감시가 고쳐 새 전문으로 보낸다
pub fn refused(source_type: Option<&str>, code: Option<&str>) -> bool {
    matches!(source_type, Some("CTR" | "STR")) && code.is_some_and(|c| c.starts_with('E') && c != "E503")
}

/// 멈춘 전문을 한 번 더 보낸다. 시도 이력은 그대로 남고, 또 실패하면 다시 멈춘다
pub async fn retry(tx: &Transaction<'_>, message_id: i64) -> AppResult<()> {
    row_struct! {
        struct Stopped {
            source_type: Option<String>,
            code: Option<String>,
        }
    }
    let m: Option<Stopped> = opt(
        tx,
        "SELECT source_type, response_code AS code FROM integration.message WHERE message_id = $1 AND message_status IN ('01','03','04') FOR UPDATE",
        &[&message_id],
    )
    .await?;
    let Some(m) = m else { return rule("이미 처리한 전문입니다.") };
    if refused(m.source_type.as_deref(), m.code.as_deref()) {
        return rule("내용을 거절당한 보고입니다. 준법감시 화면에서 고친 뒤 다시 보내야 합니다.");
    }
    exec(
        tx,
        "UPDATE integration.message SET next_attempt_at = now(), message_status = CASE message_status WHEN '04' THEN '03' ELSE message_status END WHERE message_id = $1",
        &[&message_id],
    )
    .await?;
    Ok(())
}

/// 연동을 멈추거나 다시 시작한다
pub async fn set_interface(tx: &Transaction<'_>, code: &str, on: bool) -> AppResult<()> {
    let status = if on { "01" } else { "02" };
    if exec(
        tx,
        "UPDATE integration.interface SET interface_status = $2 WHERE interface_code = $1 AND interface_status <> $2",
        &[&code, &status],
    )
    .await?
        == 0
    {
        return rule("이미 그 상태입니다.");
    }
    Ok(())
}

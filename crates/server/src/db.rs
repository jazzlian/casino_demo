//! 마이그레이션, 권한, 시드, ETL
use anyhow::{bail, Context, Result};
use argon2::{password_hash::SaltString, Argon2, PasswordHasher};
use chrono::NaiveDate;
use sqlx::{postgres::{PgConnectOptions, PgPoolOptions}, Executor, PgPool};
use std::str::FromStr;

const MIGRATIONS: [(&str, &str); 3] = [
    ("001_schema", include_str!("../../../migrations/001_schema.sql")),
    ("002_comments", include_str!("../../../migrations/002_comments.sql")),
    ("003_reference", include_str!("../../../migrations/003_reference.sql")),
];
const GRANTS: &str = include_str!("../sql/grants.sql");
pub const AML_SCAN: &str = include_str!("../sql/aml_scan.sql");
const ETL: &str = include_str!("../sql/etl.sql");
const DQ: &str = include_str!("../sql/dq.sql");

pub fn env(key: &str) -> Result<String> {
    std::env::var(key).with_context(|| format!("환경변수 {key} 가 필요합니다 (.env.example 참조)"))
}

/// url_key 의 주소로 접속한다. 비밀번호는 URL 에 넣지 않고 pw_key 로 따로 받아 특수문자 문제를 피한다.
pub async fn connect(url_key: &str, pw_key: &str, max: u32) -> Result<PgPool> {
    let mut opt = PgConnectOptions::from_str(&env(url_key)?)?;
    if let Ok(pw) = std::env::var(pw_key) {
        opt = opt.password(&pw);
    }
    // 컨테이너 기동 직후를 고려해 최대 60초 기다린다
    let mut last = None;
    for _ in 0..30 {
        match pool_options(max).connect_with(opt.clone()).await {
            Ok(p) => return Ok(p),
            Err(e) => last = Some(e),
        }
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    }
    bail!("데이터베이스에 연결할 수 없습니다: {}", last.expect("시도 횟수 > 0"))
}

/// sqlx 는 접속 시 시간대를 UTC 로 바꾸므로 접속 후 한국시간으로 되돌린다
fn pool_options(max: u32) -> PgPoolOptions {
    PgPoolOptions::new().max_connections(max).after_connect(|c, _| {
        Box::pin(async move {
            c.execute("SET TIME ZONE 'Asia/Seoul'").await?;
            Ok(())
        })
    })
}

pub async fn migrate(pool: &PgPool) -> Result<()> {
    sqlx::raw_sql("CREATE TABLE IF NOT EXISTS public.schema_migration (name text PRIMARY KEY, applied_at timestamptz NOT NULL DEFAULT now())").execute(pool).await?;
    for (name, sql) in MIGRATIONS {
        let done: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM public.schema_migration WHERE name = $1)").bind(name).fetch_one(pool).await?;
        if done {
            continue;
        }
        let mut tx = pool.begin().await?;
        sqlx::raw_sql(sql).execute(&mut *tx).await.with_context(|| name.to_string())?;
        sqlx::query("INSERT INTO public.schema_migration (name) VALUES ($1)").bind(name).execute(&mut *tx).await?;
        tx.commit().await?;
        println!("마이그레이션 적용: {name}");
    }
    // 앱 접속 계정은 소유자가 아니므로 감사로그 수정·스키마 변경 권한이 없다
    let pw = env("CBR_APP_DB_PASSWORD")?;
    let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'cbr_app')").fetch_one(pool).await?;
    let stmt: String = sqlx::query_scalar("SELECT format($1, $2::text)")
        .bind(if exists { "ALTER ROLE cbr_app LOGIN PASSWORD %L" } else { "CREATE ROLE cbr_app LOGIN PASSWORD %L" })
        .bind(pw)
        .fetch_one(pool)
        .await?;
    sqlx::raw_sql(&stmt).execute(pool).await?;
    sqlx::raw_sql(GRANTS).execute(pool).await?;
    Ok(())
}

const USERS: [(&str, &str, &str, &str); 9] = [
    ("exec", "그룹 경영진", "EXEC", "사무"),
    ("casino", "카지노 운영", "CASINO", "출납원"),
    ("hotel", "호텔 프런트", "HOTEL", "프런트"),
    ("hr", "인사 담당", "HR", "사무"),
    ("prcstaff", "구매 담당", "PRCSTAFF", "사무"),
    ("prcmgr", "구매 팀장", "PRCMGR", "사무"),
    ("aml", "자금세탁방지 담당", "AML", "사무"),
    ("auditor", "내부감사", "AUDITOR", "사무"),
    ("admin", "시스템 관리자", "ADMIN", "사무"),
];

pub async fn seed(pool: &PgPool) -> Result<()> {
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ir.property").fetch_one(pool).await?;
    if n > 0 {
        println!("이미 데이터가 있어 생성을 건너뜁니다. 다시 만들려면 DB 볼륨을 지우세요.");
        return Ok(());
    }
    let asof = std::env::var("CBR_ASOF").unwrap_or_else(|_| "2026-12-26".into());
    let cfg = cbr_datagen::Config {
        asof: NaiveDate::from_str(&asof).context("CBR_ASOF 는 YYYY-MM-DD 형식이어야 합니다")?,
        days: 360,
        seed: std::env::var("CBR_SEED").ok().map(|s| s.parse()).transpose().context("CBR_SEED 는 정수여야 합니다")?.unwrap_or(20260101),
        id_secret: env("CBR_ID_SECRET")?,
    };
    let t = std::time::Instant::now();
    cbr_datagen::run(pool, &cfg).await?;
    let pw = env("CBR_DEMO_PASSWORD")?;
    for (i, (login, name, role, title)) in USERS.iter().enumerate() {
        let hash = Argon2::default()
            .hash_password(pw.as_bytes(), &SaltString::generate(&mut rand::rngs::OsRng))
            .map_err(|e| anyhow::anyhow!("비밀번호 해시 실패: {e}"))?
            .to_string();
        sqlx::query("INSERT INTO sec.app_user (login_id, user_name, role_code, pw_hash, emp_id)
                     SELECT $1, $2, $3, $4, (SELECT emp_id FROM hr.employee WHERE job_title = $5 AND left_on IS NULL ORDER BY emp_id OFFSET $6 LIMIT 1)")
            .bind(login).bind(name).bind(role).bind(hash).bind(title).bind(i as i64).execute(pool).await?;
    }
    sqlx::raw_sql(AML_SCAN).execute(pool).await?;
    sqlx::raw_sql(include_str!("../sql/seed_status.sql")).execute(pool).await?;
    println!("샘플데이터 생성 완료 ({:.1}초)", t.elapsed().as_secs_f32());
    Ok(())
}

/// DW 재적재 후 정합성 검증. 적재 건수를 돌려준다.
pub async fn etl(pool: &PgPool, by: &str) -> Result<i64, sqlx::Error> {
    let started = chrono::Utc::now();
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(730002)").execute(&mut *tx).await?;
    tx.execute(ETL).await?;
    tx.execute(DQ).await?;
    let rows: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM dw.fact_table_daily) + (SELECT count(*) FROM dw.fact_machine_daily) + (SELECT count(*) FROM dw.fact_tito_daily)
              + (SELECT count(*) FROM dw.fact_admission_daily) + (SELECT count(*) FROM dw.fact_hotel_daily) + (SELECT count(*) FROM dw.fact_facility_daily)
              + (SELECT count(*) FROM dw.fact_player_monthly) + (SELECT count(*) FROM dw.fact_cost_monthly) + (SELECT count(*) FROM dw.mart_ir_daily)",
    ).fetch_one(&mut *tx).await?;
    sqlx::query("INSERT INTO dw.etl_run (started_at, finished_at, fact_rows, run_by) VALUES ($1, clock_timestamp(), $2, $3)")
        .bind(started).bind(rows).bind(by).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(rows)
}

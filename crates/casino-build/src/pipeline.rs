//! 데이터베이스 구축 순서

use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use casino_vault::Vault;
use chrono::Local;
use tokio_postgres::Client;

use crate::connect::Server;
use crate::identity;
use crate::psql::script::{quote_ident, quote_literal};
use crate::psql::table::ResultTable;
use crate::psql::{Runner, Sink};
use crate::repo_sql;

#[derive(Debug, Clone)]
pub struct BuildOptions {
    pub dbname: String,
    /// 데이터 규모 배수. SQL 에 그대로 들어가므로 입력한 문자열을 유지한다.
    pub scale: String,
    /// `false` 면 이미 있는 데이터베이스에 적재한다
    pub create: bool,
    /// 기존 데이터베이스를 지우고 다시 만든다
    pub drop: bool,
}

impl BuildOptions {
    fn validate(&self) -> Result<()> {
        let digits = self.scale.chars().all(|c| c.is_ascii_digit() || c == '.');
        match self.scale.parse::<f64>() {
            // 1 보다 크면 테이블과 객실은 그대로인데 손님만 늘어 자리가 모자란다
            Ok(v) if digits && (0.01..=1.0).contains(&v) => {}
            _ => bail!("규모(-s)는 0.01 ~ 1 사이의 숫자여야 합니다: {}", self.scale),
        }
        Ok(())
    }
}

/// 진행 상황은 화면에, 결과와 소요시간은 로그 파일에 남긴다
struct Progress<'a> {
    log: &'a mut File,
}

impl Sink for Progress<'_> {
    fn echo(&mut self, text: &str) {
        println!("     {}", text.trim_end());
        writeln!(self.log, "{text}").ok();
    }
    fn table(&mut self, table: &ResultTable) {
        writeln!(self.log, "{}", table.render()).ok();
    }
    fn timing(&mut self, elapsed: Duration) {
        writeln!(self.log, "Time: {:.3} ms", elapsed.as_secs_f64() * 1000.0).ok();
    }
}

struct Pipeline {
    log: File,
    log_path: PathBuf,
}

impl Pipeline {
    async fn step(&mut self, client: &Client, title: &str, name: &str, sql: &str, vars: &[(&str, String)]) -> Result<()> {
        println!("-- [{}] {title}", Local::now().format("%H:%M:%S"));
        writeln!(self.log, "\n== {title}").ok();
        let started = Instant::now();
        let mut runner = Runner::new(client, Progress { log: &mut self.log });
        for (k, v) in vars {
            runner = runner.var(k, v);
        }
        if let Err(e) = runner.run(name, sql).await {
            writeln!(self.log, "!! 실패: {e:#}").ok();
            return Err(e.context(format!("{title} 실패 (로그: {})", self.log_path.display())));
        }
        println!("   완료 ({}초)", started.elapsed().as_secs());
        Ok(())
    }
}

async fn exists(client: &Client, dbname: &str) -> Result<bool> {
    Ok(client.query_opt("SELECT 1 FROM pg_database WHERE datname = $1", &[&dbname]).await?.is_some())
}

/// (단계 이름, 로그에 적는 파일, SQL, 변수)
type Step<'a> = (&'a str, &'a str, &'a str, &'a [(&'a str, String)]);

/// 구축 전체를 실행한다. 단계마다 새 세션을 쓴다(난수 시드와 SET 이 다음 단계로 새지 않게).
pub async fn build(server: &Server, opt: &BuildOptions) -> Result<()> {
    opt.validate()?;
    let log_path = PathBuf::from(format!("build_{}.log", Local::now().format("%Y%m%d_%H%M%S")));
    let log = File::create(&log_path).with_context(|| format!("로그 파일을 만들 수 없습니다: {}", log_path.display()))?;
    let started = Instant::now();
    let vault = Vault::from_env()?;
    println!(
        "== {} 구축 시작: {}:{} (사용자 {}), 규모 {}, 로그 {}",
        opt.dbname,
        server.host,
        server.port,
        server.user,
        opt.scale,
        log_path.display()
    );
    let mut p = Pipeline { log, log_path };
    let db = quote_ident(&opt.dbname);

    if opt.create {
        let admin = server.connect("postgres").await?;
        if exists(&admin, &opt.dbname).await? {
            if !opt.drop {
                bail!(
                    "데이터베이스 {} 가 이미 있습니다. 지우고 다시 만들려면 --drop, 비어 있는 DB 에 적재하려면 --no-create 를 붙이세요.",
                    opt.dbname
                );
            }
            p.step(&admin, "기존 데이터베이스 삭제", "drop", &format!("DROP DATABASE {db};"), &[])
                .await
                .context("DataGrip 같은 다른 프로그램이나 사이트(casino serve)가 접속해 있으면 먼저 끊으세요")?;
        }
        if opt.dbname == "casino" {
            p.step(&admin, "00. 데이터베이스 생성", "sql/00_create_database.sql", repo_sql!("sql/00_create_database.sql"), &[]).await?;
        } else {
            let sql = format!(
                "CREATE DATABASE {db} ENCODING 'UTF8' LC_COLLATE 'C' LC_CTYPE 'C' TEMPLATE template0;\nALTER DATABASE {db} SET timezone TO 'Asia/Seoul';"
            );
            p.step(&admin, "00. 데이터베이스 생성", "create", &sql, &[]).await?;
        }
    }

    let sf = [("sf", opt.scale.clone())];
    let load: [Step<'_>; 5] = [
        ("01. 스키마/테이블 생성", "sql/01_schema.sql", repo_sql!("sql/01_schema.sql"), &[]),
        ("02. 파티션 생성", "sql/02_partitions.sql", repo_sql!("sql/02_partitions.sql"), &[]),
        ("03. 업무 배치 함수 생성", "sql/03_routines.sql", repo_sql!("sql/03_routines.sql"), &[]),
        ("04. 기준정보 적재", "sql/04_reference_data.sql", repo_sql!("sql/04_reference_data.sql"), &sf),
        ("05. 대량 업무 데이터 생성", "sql/05_generate_data.sql", repo_sql!("sql/05_generate_data.sql"), &sf),
    ];
    let finish: [Step<'_>; 4] = [
        ("06. 제약조건/인덱스 생성", "sql/06_constraints_indexes.sql", repo_sql!("sql/06_constraints_indexes.sql"), &[]),
        ("07. 뷰/트리거 생성", "sql/07_views_triggers.sql", repo_sql!("sql/07_views_triggers.sql"), &[]),
        ("08. 생성 헬퍼 스키마(gen) 정리", "cleanup", "DROP SCHEMA IF EXISTS gen CASCADE;", &[]),
        // 데이터 파티션은 2027-03 까지다. 실행일 기준 앞으로 3개월분을 미리 만든다.
        ("09. 향후 3개월 파티션 준비", "partitions", "SELECT * FROM common.fn_ensure_future_partitions(3);", &[]),
    ];
    for (title, name, sql, vars) in load {
        let client = server.connect(&opt.dbname).await?;
        p.step(&client, title, name, sql, vars).await?;
    }
    println!("-- [{}] 신분증 번호 암호화", Local::now().format("%H:%M:%S"));
    let mut client = server.connect(&opt.dbname).await?;
    let sealed = identity::seal_all(&mut client, &vault).await.context("신분증 번호 암호화 실패")?;
    writeln!(p.log, "\n== 신분증 번호 암호화\n{sealed}건").ok();
    println!("   완료 ({sealed}건)");
    for (title, name, sql, vars) in finish {
        let client = server.connect(&opt.dbname).await?;
        p.step(&client, title, name, sql, vars).await?;
    }
    if vault.is_demo() {
        println!("   참고: CASINO_ID_KEY 가 없어 체험용 열쇠로 잠갔습니다. 실제 고객 정보를 넣을 DB 라면 열쇠를 정하고 다시 만드세요.");
    }
    let secs = started.elapsed().as_secs();
    println!("== 구축 완료: {}분 {}초", secs / 60, secs % 60);
    Ok(())
}

/// Ctrl+C 를 누르면 서버에서 실행 중인 문장까지 취소하기 위한 도우미
pub async fn cancel_running(server: &Server, dbname: &str) {
    let Ok(admin) = server.connect("postgres").await else { return };
    let sql = format!(
        "SELECT pg_cancel_backend(pid) FROM pg_stat_activity WHERE application_name = 'casino' AND datname = {} AND pid <> pg_backend_pid()",
        quote_literal(dbname)
    );
    admin.simple_query(&sql).await.ok();
}

//! 샘플데이터 생성기. 같은 시드·기준일이면 항상 같은 데이터를 만든다. 실존 인물·기업 정보는 쓰지 않는다.
mod casino;
mod finish;
mod hotel;
mod master;
mod people;
mod price;
pub mod sheet;
mod util;

use anyhow::Result;
use cbr_domain::crypto::IdCipher;
use chrono::{Duration, NaiveDate};
use rand::SeedableRng;
use sqlx::PgPool;
use util::R;

pub struct Config {
    /// 마지막 마감 영업일
    pub asof: NaiveDate,
    pub days: i64,
    pub seed: u64,
    pub id_secret: String,
}

#[derive(Clone)]
pub struct Customer {
    pub id: i64,
    pub foreign: bool,
    /// 1(일반)~5(다이아몬드)
    pub tier: usize,
    pub joined: NaiveDate,
    pub nationality: &'static str,
    /// 카지노 이용 고객이면 주 이용 영업장 번호
    pub casino: Option<usize>,
}
pub struct Emp {
    pub id: i32,
    pub property: &'static str,
    pub title: &'static str,
}

pub struct Ctx {
    pub start: NaiveDate,
    pub asof: NaiveDate,
    pub cipher: IdCipher,
    pub r: R,
    pub pool: PgPool,
    pub customers: Vec<Customer>,
    pub emps: Vec<Emp>,
    pub points: Vec<(i64, &'static str, NaiveDate, &'static str, i32)>,
    pub comps: Vec<(usize, i64, NaiveDate, &'static str, i64, Option<i64>)>,
}

pub const PROPS: [&str; 4] = ["ICN", "SEL", "PUS", "CJU"];

impl Ctx {
    pub fn days(&self) -> impl Iterator<Item = NaiveDate> {
        let (s, e) = (self.start, self.asof);
        (0..=(e - s).num_days()).map(move |i| s + Duration::days(i))
    }
    pub fn staff(&self, property: &str, title: &str) -> Vec<i32> {
        self.emps.iter().filter(|e| e.property == property && e.title == title).map(|e| e.id).collect()
    }
}

pub async fn run(pool: &PgPool, cfg: &Config) -> Result<()> {
    let mut c = Ctx {
        start: cfg.asof - Duration::days(cfg.days - 1),
        asof: cfg.asof,
        cipher: IdCipher::new(&cfg.id_secret),
        r: R::seed_from_u64(cfg.seed),
        pool: pool.clone(),
        customers: vec![],
        emps: vec![],
        points: vec![],
        comps: vec![],
    };
    println!("샘플데이터 생성: {} ~ {} (시드 {})", c.start, c.asof, cfg.seed);
    master::run(&mut c).await?;
    people::employees(&mut c).await?;
    people::customers(&mut c).await?;
    price::run(&mut c).await?;
    hotel::run(&mut c).await?;
    casino::run(&mut c).await?;
    people::labor(&mut c).await?;
    finish::run(&mut c).await?;
    Ok(())
}

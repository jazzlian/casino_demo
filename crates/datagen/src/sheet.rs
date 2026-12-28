//! COPY 적재용 버퍼. 한 테이블의 행을 모아 COPY FROM STDIN 으로 보낸다.
use anyhow::Result;
use chrono::{DateTime, FixedOffset, NaiveDate};
use sqlx::{postgres::PgPoolCopyExt, PgPool};
use std::fmt::Write;

pub trait Cell {
    fn put(&self, out: &mut String);
}
macro_rules! plain {
    ($($t:ty),*) => {$(impl Cell for $t { fn put(&self, out: &mut String) { let _ = write!(out, "{self}"); } })*};
}
plain!(i32, i64, u32, usize, f64, bool, char, NaiveDate);
impl Cell for &str {
    fn put(&self, out: &mut String) {
        for c in self.chars() {
            match c {
                '\\' => out.push_str("\\\\"),
                '\t' => out.push_str("\\t"),
                '\n' => out.push_str("\\n"),
                _ => out.push(c),
            }
        }
    }
}
impl Cell for String {
    fn put(&self, out: &mut String) {
        self.as_str().put(out)
    }
}
impl Cell for DateTime<FixedOffset> {
    fn put(&self, out: &mut String) {
        let _ = write!(out, "{}", self.format("%Y-%m-%d %H:%M:%S%:z"));
    }
}
impl Cell for Vec<u8> {
    fn put(&self, out: &mut String) {
        out.push_str("\\\\x");
        for b in self {
            let _ = write!(out, "{b:02x}");
        }
    }
}
impl<T: Cell> Cell for Option<T> {
    fn put(&self, out: &mut String) {
        match self {
            Some(v) => v.put(out),
            None => out.push_str("\\N"),
        }
    }
}

pub struct Sheet {
    target: &'static str,
    pub buf: String,
    pub rows: usize,
}

impl Sheet {
    /// target 예: "ir.company (company_id, company_name)"
    pub fn new(target: &'static str) -> Self {
        Self { target, buf: String::new(), rows: 0 }
    }
    pub async fn load(self, pool: &PgPool) -> Result<usize> {
        if self.rows > 0 {
            let mut copy = pool.copy_in_raw(&format!("COPY {} FROM STDIN", self.target)).await?;
            for chunk in self.buf.as_bytes().chunks(1 << 20) {
                copy.send(chunk).await?;
            }
            let n = copy.finish().await?;
            anyhow::ensure!(n as usize == self.rows, "{}: 적재 건수 불일치", self.target);
        }
        println!("  {:<32} {:>9}", self.target.split(' ').next().unwrap_or(""), self.rows);
        Ok(self.rows)
    }
}

#[macro_export]
macro_rules! row {
    ($s:expr, $first:expr $(, $rest:expr)* $(,)?) => {{
        $crate::sheet::Cell::put(&$first, &mut $s.buf);
        $( $s.buf.push('\t'); $crate::sheet::Cell::put(&$rest, &mut $s.buf); )*
        $s.buf.push('\n');
        $s.rows += 1;
    }};
}

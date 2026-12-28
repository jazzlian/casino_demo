//! 조회 결과를 표로 옮긴다. 칸 제목과 표시 형식을 SQL 의 컬럼 이름에 함께 적어, 목록 화면이 SQL 한 문장으로 끝난다.
//!
//! | 컬럼 이름 | 값 | 보이는 모양 |
//! |---|---|---|
//! | `"금액\|won"` | 1234567 | 1,234,567원 |
//! | `"건수\|num"` | 1234.5 | 1,234.5 |
//! | `"홀드율\|pct"` | 12.34 | 12.3% |
//! | `"상태\|tag"` | `warn 대기` | 색 점과 글자. 앞 낱말은 good, warn, bad, off |
//! | `"번호\|link"` | `/staff/x/1 IC-1` | 링크. 첫 빈칸 앞이 주소다 |
//! | `"내용\|muted"` | 글자 | 작고 흐린 글자 |
//!
//! 형식을 적지 않으면 자료형을 보고 정한다: 날짜는 2026.12.27, 시각은 12.27 15:04. 첫 칸이 '합계' 인 줄은 굵게 보인다.

use anyhow::Result;
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use deadpool_postgres::GenericClient;
use tokio_postgres::Row;
use tokio_postgres::types::{FromSql, Type};

use crate::db::Params;
use crate::view::{comma, seoul};

/// PostgreSQL numeric 을 f64 로 읽는다. 화면에 보이는 금액과 비율에만 쓰고, 계산은 DB 에서 끝낸다
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default)]
pub struct Num(pub f64);

impl<'a> FromSql<'a> for Num {
    fn from_sql(ty: &Type, raw: &'a [u8]) -> Result<Self, Box<dyn std::error::Error + Sync + Send>> {
        Ok(Num(match *ty {
            Type::INT8 => i64::from_sql(ty, raw)? as f64,
            Type::INT4 => f64::from(i32::from_sql(ty, raw)?),
            Type::INT2 => f64::from(i16::from_sql(ty, raw)?),
            Type::FLOAT4 => f64::from(f32::from_sql(ty, raw)?),
            Type::FLOAT8 => f64::from_sql(ty, raw)?,
            _ => {
                // 자릿수 묶음 수, 첫 묶음의 자리, 부호, 표시 소수 자리, 그리고 1만 진법 숫자들
                let word =
                    |i: usize| raw.get(i * 2..i * 2 + 2).map(|b| i16::from_be_bytes([b[0], b[1]])).ok_or("numeric 형식이 잘못되었습니다");
                let (count, weight, sign) = (word(0)?, i32::from(word(1)?), word(2)? as u16);
                if sign == 0xC000 {
                    return Err("숫자가 아닌 값입니다".into());
                }
                let mut v = 0.0;
                for i in 0..count as usize {
                    v += f64::from(word(4 + i)?) * 10_000f64.powi(weight - i as i32);
                }
                if sign == 0x4000 { -v } else { v }
            }
        }))
    }
    fn accepts(ty: &Type) -> bool {
        matches!(*ty, Type::INT8 | Type::INT4 | Type::INT2 | Type::FLOAT4 | Type::FLOAT8 | Type::NUMERIC)
    }
}

impl Num {
    pub fn int(self) -> i64 {
        self.0.round() as i64
    }
}

#[derive(Debug, Clone, Default)]
pub struct Cell {
    pub text: String,
    pub href: String,
    /// 상태 표시의 색 이름. 비어 있으면 보통 글자
    pub tone: String,
    pub class: &'static str,
}

#[derive(Debug, Clone, Default)]
pub struct Grid {
    pub caption: String,
    pub head: Vec<(String, bool)>,
    pub rows: Vec<Vec<Cell>>,
    /// 줄이 없을 때 보여 주는 말
    pub empty: &'static str,
}

impl Grid {
    pub fn titled(mut self, caption: impl Into<String>) -> Self {
        self.caption = caption.into();
        self
    }
    pub fn or(mut self, empty: &'static str) -> Self {
        self.empty = empty;
        self
    }
    /// 다음 쪽이 있는지 알기 위해 한 줄 더 조회한 결과를 잘라 낸다
    pub fn take_page(&mut self, size: i64) -> bool {
        let more = self.rows.len() as i64 > size;
        self.rows.truncate(size as usize);
        more
    }
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
    pub fn len(&self) -> usize {
        self.rows.len()
    }
}

fn number(v: f64, digits: usize) -> String {
    if digits == 0 {
        return comma(v.round() as i64);
    }
    let text = format!("{:.digits$}", v.abs());
    let (whole, part) = text.split_once('.').unwrap_or((&text, ""));
    let part = part.trim_end_matches('0');
    let whole = comma(whole.parse().unwrap_or(0));
    let sign = if v < 0.0 && (whole != "0" || !part.is_empty()) { "-" } else { "" };
    if part.is_empty() { format!("{sign}{whole}") } else { format!("{sign}{whole}.{part}") }
}

fn is_number(ty: &Type) -> bool {
    <Num as FromSql>::accepts(ty)
}

fn cell(row: &Row, i: usize, format: &str) -> Cell {
    let ty = row.columns()[i].type_().clone();
    let plain = |text: String| Cell { text, ..Cell::default() };
    let none = || Cell { text: "–".into(), class: if is_number(&ty) { "num" } else { "" }, ..Cell::default() };
    if is_number(&ty) {
        let Some(Num(v)) = row.get::<_, Option<Num>>(i) else { return none() };
        let text = match format {
            "won" => format!("{}원", number(v, 0)),
            "pct" => format!("{v:.1}%"),
            "id" => number(v, 0).replace(',', ""),
            _ => number(v, if v.fract() == 0.0 { 0 } else { 2 }),
        };
        return Cell { text, class: "num", ..Cell::default() };
    }
    match ty {
        Type::DATE => {
            row.get::<_, Option<NaiveDate>>(i).map_or_else(none, |d| Cell { class: "nowrap", ..plain(d.format("%Y.%m.%d").to_string()) })
        }
        Type::TIMESTAMPTZ => row.get::<_, Option<DateTime<Utc>>>(i).map_or_else(none, |t| {
            let t = seoul(t);
            let shape = match format {
                "hm" => "%H:%M",
                _ if t.year() < 2026 => "%Y.%m.%d %H:%M",
                _ => "%m.%d %H:%M",
            };
            Cell { class: "nowrap", ..plain(t.format(shape).to_string()) }
        }),
        Type::BOOL => row.get::<_, Option<bool>>(i).map_or_else(none, |b| plain(if b { "예" } else { "아니요" }.into())),
        _ => {
            let Some(text) = row.get::<_, Option<String>>(i).filter(|t| !t.is_empty()) else { return none() };
            match format {
                "tag" => {
                    let (tone, label) = text.split_once(' ').unwrap_or(("off", &text));
                    Cell { text: label.into(), tone: tone.into(), class: "nowrap", ..Cell::default() }
                }
                "link" => {
                    let (href, label) = text.split_once(' ').unwrap_or(("", &text));
                    // 번호는 한 줄로 두고, 빈칸이 있는 긴 제목만 줄을 바꾼다
                    Cell {
                        text: label.into(),
                        href: href.into(),
                        class: if label.contains(' ') { "" } else { "nowrap" },
                        ..Cell::default()
                    }
                }
                "muted" => Cell { class: "muted small", ..plain(text) },
                "nowrap" => Cell { class: "nowrap", ..plain(text) },
                _ => plain(text),
            }
        }
    }
}

/// SQL 한 문장을 표로 만든다. SQL 은 코드에 적힌 것만 쓰고, 화면에서 받은 값은 매개변수로 넘긴다
pub async fn grid(c: &impl GenericClient, sql: &str, params: Params<'_>) -> Result<Grid> {
    let stmt = c.prepare_cached(sql).await?;
    let columns: Vec<(String, String, bool)> = stmt
        .columns()
        .iter()
        .map(|col| {
            let (title, format) = col.name().split_once('|').unwrap_or((col.name(), ""));
            (title.to_string(), format.to_string(), is_number(col.type_()))
        })
        .collect();
    let rows = c.query(&stmt, params).await?;
    Ok(Grid {
        caption: String::new(),
        rows: rows.iter().map(|r| columns.iter().enumerate().map(|(i, (_, format, _))| cell(r, i, format)).collect()).collect(),
        head: columns.into_iter().map(|(title, _, right)| (title, right)).collect(),
        empty: "보여 줄 내용이 없습니다.",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 1만 진법 numeric 을 손으로 만든다
    fn numeric(sign: u16, weight: i16, digits: &[i16]) -> Vec<u8> {
        let mut out = Vec::new();
        for w in [digits.len() as i16, weight, sign as i16, 0].iter().chain(digits) {
            out.extend(w.to_be_bytes());
        }
        out
    }

    #[test]
    fn numeric_wire_format() {
        let read = |raw: &[u8]| Num::from_sql(&Type::NUMERIC, raw).unwrap().0;
        assert_eq!(read(&numeric(0, 0, &[])), 0.0);
        assert_eq!(read(&numeric(0, 2, &[12, 3456, 7890])), 1_234_567_890.0);
        assert_eq!(read(&numeric(0x4000, 0, &[12, 5000])), -12.5);
        assert!(Num::from_sql(&Type::NUMERIC, &numeric(0xC000, 0, &[])).is_err(), "NaN 은 화면에 올리지 않는다");
        assert!(Num::from_sql(&Type::NUMERIC, &[0, 1]).is_err());
    }

    #[test]
    fn numbers_keep_only_needed_decimals() {
        assert_eq!(
            [number(1234.5, 2), number(-0.25, 2), number(1000.0, 0), number(12.0, 2), number(-0.001, 2)],
            ["1,234.5", "-0.25", "1,000", "12", "0"]
        );
    }
}

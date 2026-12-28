//! 리조트 업무 규칙과 거래. 화면(pages)은 여기 있는 함수만 불러 데이터를 바꾼다.

pub mod cage;
pub mod casino;
pub mod casino_close;
pub mod closing;
pub mod codes;
pub mod compliance;
pub mod guest;
pub mod hotel;
pub mod integration;
pub mod surveillance;

use std::collections::HashMap;

use chrono::{DateTime, NaiveDate, NaiveDateTime, TimeZone, Utc};
use deadpool_postgres::GenericClient;

use crate::db::value;
use crate::error::{AppError, AppResult, rule};
use crate::view::josa;
use codes::Codes;

/// 화면에서 받은 값
pub type Params = HashMap<String, String>;

/// 화면에서 받은 값을 읽는다. 비어 있거나 형식이 틀리면 무엇을 고칠지 알려 준다
pub struct Input<'a>(pub &'a Params);

impl Input<'_> {
    pub fn get(&self, key: &str) -> &str {
        self.0.get(key).map_or("", |v| v.trim())
    }
    pub fn opt(&self, key: &str) -> Option<String> {
        Some(self.get(key)).filter(|v| !v.is_empty()).map(Into::into)
    }
    pub fn on(&self, key: &str) -> bool {
        !self.get(key).is_empty()
    }
    pub fn text(&self, key: &str, label: &str, max: usize) -> AppResult<String> {
        let v = self.get(key);
        if v.is_empty() {
            return rule(format!("{} 입력해 주세요.", josa(label, "을", "를")));
        }
        if v.chars().count() > max {
            return rule(format!("{} {max}자까지 적을 수 있습니다.", josa(label, "은", "는")));
        }
        Ok(v.to_string())
    }
    pub fn id(&self, key: &str) -> AppResult<i64> {
        self.get(key).parse().map_err(|_| AppError::Rule("고른 항목을 찾을 수 없습니다. 화면을 새로 고쳐 다시 골라 주세요.".into()))
    }
    pub fn id32(&self, key: &str) -> AppResult<i32> {
        i32::try_from(self.id(key)?).map_err(|_| AppError::NotFound)
    }
    /// 0 이상의 금액이나 수량. 쉼표를 넣어도 된다
    pub fn count(&self, key: &str, label: &str) -> AppResult<i64> {
        let v = self.get(key).replace(',', "");
        if v.is_empty() {
            return Ok(0);
        }
        match v.parse::<i64>() {
            Ok(n) if (0..=1_000_000_000_000).contains(&n) => Ok(n),
            _ => rule(format!("{} 0 이상의 숫자로 적어 주세요.", josa(label, "은", "는"))),
        }
    }
    /// 0 보다 큰 금액. `unit` 의 배수여야 한다
    pub fn won(&self, key: &str, label: &str, unit: i64) -> AppResult<i64> {
        let n = self.count(key, label)?;
        if n == 0 {
            return rule(format!("{} 입력해 주세요.", josa(label, "을", "를")));
        }
        if n % unit != 0 {
            return rule(format!("{} {}원 단위로 적어 주세요.", josa(label, "은", "는"), crate::view::comma(unit)));
        }
        Ok(n)
    }
    pub fn date(&self, key: &str, label: &str) -> AppResult<NaiveDate> {
        NaiveDate::parse_from_str(self.get(key), "%Y-%m-%d")
            .map_err(|_| AppError::Rule(format!("{} 골라 주세요.", josa(label, "을", "를"))))
    }
    /// 한국 시각으로 적은 날짜와 시각
    pub fn time(&self, key: &str, label: &str) -> AppResult<DateTime<Utc>> {
        let naive = NaiveDateTime::parse_from_str(self.get(key), "%Y-%m-%dT%H:%M")
            .or_else(|_| NaiveDateTime::parse_from_str(self.get(key), "%Y-%m-%dT%H:%M:%S"))
            .map_err(|_| AppError::Rule(format!("{} 골라 주세요.", josa(label, "을", "를"))))?;
        let seoul = chrono::FixedOffset::east_opt(9 * 3600).expect("고정 시차");
        Ok(seoul.from_local_datetime(&naive).single().expect("서머타임이 없다").with_timezone(&Utc))
    }
    /// 공통코드 가운데 하나
    pub fn code(&self, codes: &Codes, group: &str, key: &str, label: &str) -> AppResult<String> {
        let v = self.get(key);
        if codes.has(group, v) { Ok(v.to_string()) } else { rule(format!("{} 골라 주세요.", josa(label, "을", "를"))) }
    }
}

/// 같은 일을 두 사람이 동시에 할 때 번호가 겹치지 않게 줄을 세운다. 트랜잭션이 끝나면 풀린다
pub async fn queue_up(c: &impl GenericClient, what: &str) -> anyhow::Result<()> {
    c.execute("SELECT pg_advisory_xact_lock(hashtext('casino'), hashtext($1))", &[&what]).await?;
    Ok(())
}

/// 번호를 먼저 받아 와서 여러 표에 함께 쓴다
pub async fn next_id(c: &impl GenericClient, table: &str, column: &str) -> anyhow::Result<i64> {
    value(c, "SELECT nextval(pg_get_serial_sequence($1, $2))", &[&table, &column]).await
}

pub async fn today(c: &impl GenericClient) -> anyhow::Result<NaiveDate> {
    value(c, "SELECT common.fn_business_date()", &[]).await
}

/// 업무 기준값(법령과 회사 정책). 숫자로만 쓴다
pub async fn param(c: &impl GenericClient, code: &str) -> anyhow::Result<f64> {
    value(c, "SELECT common.fn_param($1)::float8", &[&code]).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inputs_explain_what_is_wrong() {
        let p: Params = [("a", "1,000,000"), ("b", "15000"), ("c", "-3"), ("d", "2026-12-27"), ("t", "2026-12-27T15:04")]
            .map(|(k, v)| (k.into(), v.into()))
            .into();
        let i = Input(&p);
        assert!(matches!(i.won("a", "금액", 10_000), Ok(1_000_000)));
        assert!(matches!(i.won("b", "금액", 10_000), Err(AppError::Rule(m)) if m.contains("10,000원 단위")));
        assert!(i.count("c", "수량").is_err() && matches!(i.count("none", "수량"), Ok(0)));
        assert!(i.won("none", "금액", 1).is_err());
        assert_eq!(i.date("d", "날짜").ok(), NaiveDate::from_ymd_opt(2026, 12, 27));
        assert_eq!(i.time("t", "시각").ok().map(|t| t.to_rfc3339()), Some("2026-12-27T06:04:00+00:00".into()));
        assert!(i.text("none", "사유", 10).is_err());
    }
}

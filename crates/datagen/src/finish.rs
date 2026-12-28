use crate::{row, sheet::Sheet, util::*, Ctx};
use anyhow::Result;
use rand::Rng;
use std::collections::BTreeMap;

const IDENTITY: [(&str, &str); 7] = [
    ("ir.customer", "customer_id"),
    ("tito.ticket", "ticket_id"),
    ("pms.reservation", "reservation_id"),
    ("pms.stay", "stay_id"),
    ("prc.purchase_order", "po_id"),
    ("cms.credit_line", "credit_line_id"),
    ("tito.ticket_event", "event_id"),
];

pub async fn run(c: &mut Ctx) -> Result<()> {
    let p = c.pool.clone();
    let mut s = Sheet::new("ir.loyalty_txn (customer_id, property_id, biz_date, source_type, points)");
    let mut bal: BTreeMap<i64, i64> = BTreeMap::new();
    let mut pts = std::mem::take(&mut c.points);
    pts.sort_by_key(|x| x.2);
    for (cust, prop, day, src, n) in pts {
        if n <= 0 {
            continue;
        }
        row!(s, cust, prop, day, src, n);
        let b = bal.entry(cust).or_default();
        *b += n as i64;
        // 잔액 범위 안에서만 사용한다
        if *b > 5_000 && chance(&mut c.r, 0.2) {
            let used = (*b as f64 * c.r.gen_range(0.2..0.8)) as i64;
            *b -= used;
            row!(s, cust, prop, day, "USE", -(used as i32));
        }
    }
    s.load(&p).await?;
    for (t, col) in IDENTITY {
        sqlx::query(&format!("SELECT setval(pg_get_serial_sequence('{t}','{col}'), (SELECT max({col}) FROM {t}))")).execute(&p).await?;
    }
    sqlx::query("ANALYZE").execute(&p).await?;
    Ok(())
}

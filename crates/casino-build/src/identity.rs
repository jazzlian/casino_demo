//! 신분증 번호 암호화. SQL 이 만든 평문 표(`gen.identity_plain`)를 읽어 잠근 값만 고객 표에 넣는다.
//!
//! 평문 표는 이어지는 '생성 헬퍼 스키마 정리' 단계에서 스키마째 지워진다.

use std::pin::pin;

use anyhow::Result;
use casino_vault::{Vault, mask};
use chrono::{DateTime, NaiveDate, Utc};
use tokio_postgres::Client;
use tokio_postgres::binary_copy::BinaryCopyInWriter;
use tokio_postgres::types::Type;

const COPY: &str = "COPY customer.identity_document (customer_id, document_type, issuing_country_code, document_no_enc, document_no_hash, \
     document_no_masked, expiry_date, verified_at, verified_by) FROM STDIN (FORMAT binary)";
const TYPES: [Type; 9] =
    [Type::INT8, Type::VARCHAR, Type::BPCHAR, Type::BYTEA, Type::BPCHAR, Type::VARCHAR, Type::DATE, Type::TIMESTAMPTZ, Type::VARCHAR];

pub async fn seal_all(client: &mut Client, vault: &Vault) -> Result<u64> {
    let tx = client.transaction().await?;
    let rows = tx
        .query(
            "SELECT customer_id, document_type, issuing_country_code, document_no, expiry_date, verified_at, verified_by FROM gen.identity_plain ORDER BY customer_id",
            &[],
        )
        .await?;
    let sink = tx.copy_in(COPY).await?;
    let mut out = pin!(BinaryCopyInWriter::new(sink, &TYPES));
    for r in &rows {
        let no: &str = r.get("document_no");
        out.as_mut()
            .write(&[
                &r.get::<_, i64>("customer_id"),
                &r.get::<_, &str>("document_type"),
                &r.get::<_, &str>("issuing_country_code"),
                &vault.seal(no)?,
                &vault.lookup(no),
                &mask(no),
                &r.get::<_, NaiveDate>("expiry_date"),
                &r.get::<_, DateTime<Utc>>("verified_at"),
                &r.get::<_, &str>("verified_by"),
            ])
            .await?;
    }
    let n = out.finish().await?;
    tx.commit().await?;
    Ok(n)
}

//! accounting — 회계: 계정과목, 회계분개

use crate::dsl::*;

pub fn tables() -> Vec<Table> {
    vec![
        table("accounting", "gl_account", "계정과목").desc("총계정원장 계정과목").kind(Kind::Reference).rows(30).cols([
            col("account_code", "varchar(10)", "계정코드").pk(),
            col("account_name", "varchar(100)", "계정과목명").nn(),
            col("account_type", "varchar(2)", "계정구분").nn().desc("01 자산, 02 부채, 03 자본, 04 수익, 05 비용"),
            col("use_yn", "char(1)", "사용여부").nn().default("'Y'"),
        ]),
        table("accounting", "journal_entry", "회계분개")
            .desc("영업일 마감이 만드는 전표. 전표번호마다 차변과 대변의 합이 같다")
            .kind(Kind::Transaction)
            .rows(96_400)
            .cols([
                col("entry_id", "bigint", "분개ID").pk().seq(),
                col("entry_date", "date", "전표일자").nn(),
                col("journal_no", "varchar(30)", "전표번호").nn(),
                col("line_no", "smallint", "줄번호").nn(),
                col("property_code", "char(3)", "사업장코드").nn().reference("resort.property.property_code"),
                col("account_code", "varchar(10)", "계정코드").nn().reference("accounting.gl_account.account_code"),
                col("debit_amount", "numeric(18,0)", "차변금액").nn().default("0"),
                col("credit_amount", "numeric(18,0)", "대변금액").nn().default("0"),
                col("source_type", "varchar(20)", "발생업무").nn().desc("CASINO, MACHINE, CAGE, HOTEL, FACILITY, LEVY, PAYROLL"),
                col("description", "varchar(200)", "적요").nn(),
                col("posted_at", "timestamptz", "전기일시").nn().default("now()"),
            ])
            .check("debit_amount >= 0 AND credit_amount >= 0 AND (debit_amount = 0 OR credit_amount = 0)")
            .index(index(["property_code", "entry_date"]))
            .index(index(["account_code", "entry_date"]))
            .index(index(["journal_no"]))
            .partition(monthly("entry_date", WIN)),
    ]
}

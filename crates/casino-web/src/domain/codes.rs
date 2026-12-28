//! 공통코드와 사업장. 실행 중에 바뀌지 않으므로 시작할 때 한 번 읽어 둔다.

use std::collections::HashMap;

use anyhow::Result;
use deadpool_postgres::GenericClient;

use crate::db::all;
use crate::row_struct;
use crate::view::{Opt, options};

row_struct! {
    pub struct Code {
        pub code_group_id: String,
        pub code: String,
        pub code_name: String,
    }
}

row_struct! {
    pub struct Property {
        pub code: String,
        pub name: String,
        pub full_name: String,
        pub hotel: bool,
    }
}

pub struct Codes {
    groups: HashMap<String, Vec<Code>>,
    pub properties: Vec<Property>,
}

impl Codes {
    pub async fn load(c: &impl GenericClient) -> Result<Self> {
        let rows: Vec<Code> = all(
            c,
            "SELECT code_group_id, code, code_name FROM common.code WHERE use_yn = 'Y' ORDER BY code_group_id, sort_order, code",
            &[],
        )
        .await?;
        let mut groups: HashMap<String, Vec<Code>> = HashMap::new();
        for row in rows {
            groups.entry(row.code_group_id.clone()).or_default().push(row);
        }
        let properties = all(
            c,
            "SELECT property_code::text AS code, short_name AS name, property_name AS full_name, hotel_yn = 'Y' AS hotel FROM resort.property ORDER BY sort_order",
            &[],
        )
        .await?;
        Ok(Self { groups, properties })
    }

    pub fn list(&self, group: &str) -> &[Code] {
        self.groups.get(group).map_or(&[], Vec::as_slice)
    }
    pub fn has(&self, group: &str, code: &str) -> bool {
        self.list(group).iter().any(|c| c.code == code)
    }
    pub fn name(&self, group: &str, code: &str) -> &str {
        self.list(group).iter().find(|c| c.code == code).map_or("", |c| &c.code_name)
    }
    pub fn options(&self, group: &str, current: &str) -> Vec<Opt> {
        options(self.list(group).iter().map(|c| (&c.code, &c.code_name)), current)
    }
    pub fn property(&self, code: &str) -> Option<&Property> {
        self.properties.iter().find(|p| p.code == code)
    }
}

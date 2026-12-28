//! 테이블 정의. 업무영역(스키마)마다 파일 하나다. 순서가 곧 생성 순서와 ERD 번호가 된다.

mod accounting;
mod audit;
mod cage;
mod casino;
mod common;
mod compliance;
mod customer;
mod digital;
mod dw;
mod hotel;
mod hr;
mod integration;
mod pricing;
mod resort;
mod surveillance;
mod tito;

use crate::dsl::Table;

pub fn all() -> Vec<Table> {
    [
        common::tables(),
        resort::tables(),
        customer::tables(),
        casino::tables(),
        cage::tables(),
        tito::tables(),
        hotel::tables(),
        pricing::tables(),
        hr::tables(),
        compliance::tables(),
        surveillance::tables(),
        integration::tables(),
        accounting::tables(),
        dw::tables(),
        audit::tables(),
        digital::tables(),
    ]
    .concat()
}

//! 주소와 화면을 잇는다

pub mod account;
pub mod my;
pub mod shop;
pub mod staff;

use axum::Router;
use axum::routing::get;

use crate::AppState;
use crate::error::AppError;
use crate::view;

pub fn routes() -> Router<AppState> {
    Router::new()
        .merge(shop::routes())
        .merge(account::routes())
        .merge(my::routes())
        .merge(staff::routes())
        .route("/static/{name}", get(view::asset))
        .fallback(|| async { AppError::NotFound })
}

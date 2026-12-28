mod actions;
mod auth;
mod db;
mod error;
mod views;

use anyhow::Result;
use axum::{
    extract::DefaultBodyLimit,
    http::{header, HeaderValue},
    middleware,
    response::{IntoResponse, Response},
    routing::{get, post},
    Router,
};
use cbr_domain::crypto::IdCipher;
use sqlx::PgPool;

#[derive(Clone)]
pub struct App {
    pub db: PgPool,
    pub cipher: IdCipher,
    pub demo: bool,
    pub secure_cookie: bool,
}

const USAGE: &str = "사용법: cbr <명령>
  migrate  스키마·기준정보·앱 계정 생성
  seed     샘플데이터 생성(비어 있을 때만)
  etl      DW 재적재와 정합성 검증
  init     migrate + seed + etl
  serve    웹 서버 실행
  health   실행 중인 웹 서버 상태 확인";

#[tokio::main]
async fn main() -> Result<()> {
    let cmd = std::env::args().nth(1).unwrap_or_default();
    match cmd.as_str() {
        "migrate" | "seed" | "etl" | "init" => {
            let pool = db::connect("CBR_ADMIN_DATABASE_URL", "CBR_ADMIN_DB_PASSWORD", 4).await?;
            if matches!(cmd.as_str(), "migrate" | "init") {
                db::migrate(&pool).await?;
            }
            if matches!(cmd.as_str(), "seed" | "init") {
                db::seed(&pool).await?;
            }
            if matches!(cmd.as_str(), "etl" | "init") {
                println!("DW 적재 완료: {}행", db::etl(&pool, "batch").await?);
                sqlx::query("ANALYZE").execute(&pool).await?;
            }
            Ok(())
        }
        "serve" => serve().await,
        "health" => health().await,
        _ => {
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
    }
}

async fn serve() -> Result<()> {
    let app = App {
        db: db::connect("CBR_DATABASE_URL", "CBR_APP_DB_PASSWORD", 12).await?,
        cipher: IdCipher::new(&db::env("CBR_ID_SECRET")?),
        demo: std::env::var("CBR_DEMO_MODE").as_deref() == Ok("true"),
        secure_cookie: std::env::var("CBR_COOKIE_SECURE").as_deref() == Ok("true"),
    };
    let addr = std::env::var("CBR_LISTEN").unwrap_or_else(|_| "0.0.0.0:8080".into());
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    println!("클라우드브로리조트 통합시스템 시작: http://{addr}");
    axum::serve(listener, router(app).into_make_service_with_connect_info::<std::net::SocketAddr>())
        .with_graceful_shutdown(async {
            #[cfg(unix)]
            {
                let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("SIGTERM 핸들러");
                tokio::select! { _ = tokio::signal::ctrl_c() => {}, _ = term.recv() => {} }
            }
            #[cfg(not(unix))]
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}

/// 컨테이너 상태확인용. 이미지에 curl 을 넣지 않기 위해 직접 요청한다.
async fn health() -> Result<()> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut s = tokio::net::TcpStream::connect("127.0.0.1:8080").await?;
    s.write_all(b"GET /healthz HTTP/1.0\r\n\r\n").await?;
    let mut buf = String::new();
    s.read_to_string(&mut buf).await?;
    anyhow::ensure!(buf.starts_with("HTTP/1.0 200"), "비정상 응답");
    Ok(())
}

fn router(app: App) -> Router {
    Router::new()
        .route("/", get(|| async { asset("text/html; charset=utf-8", include_str!("../web/index.html")) }))
        .route("/app.js", get(|| async { asset("text/javascript; charset=utf-8", include_str!("../web/app.js")) }))
        .route("/app.css", get(|| async { asset("text/css; charset=utf-8", include_str!("../web/app.css")) }))
        .route("/healthz", get(|| async { "ok" }))
        .route("/api/login", get(auth::login_info).post(auth::login))
        .route("/api/logout", post(auth::logout))
        .route("/api/me", get(auth::me))
        .route("/api/view/{name}", get(views::view))
        .route("/api/levy", get(views::levy))
        .route("/api/cms/admission", post(actions::admission))
        .route("/api/cms/cage", post(actions::cage))
        .route("/api/cmp/kyc", post(actions::kyc))
        .route("/api/cmp/id-doc", post(actions::reveal_id))
        .route("/api/cmp/ctr-report", post(actions::ctr_report))
        .route("/api/cmp/str-decide", post(actions::str_decide))
        .route("/api/cmp/scan", post(actions::aml_scan))
        .route("/api/tito/issue", post(actions::tito_issue))
        .route("/api/tito/redeem", post(actions::tito_redeem))
        .route("/api/tito/void", post(actions::tito_void))
        .route("/api/pms/reserve", post(actions::reserve))
        .route("/api/pms/checkin", post(actions::checkin))
        .route("/api/pms/checkout", post(actions::checkout))
        .route("/api/pms/clean", post(actions::clean))
        .route("/api/prc/request", post(actions::price_request))
        .route("/api/prc/decide", post(actions::price_decide))
        .route("/api/dw/etl", post(actions::run_etl))
        .layer(DefaultBodyLimit::max(64 * 1024))
        .layer(middleware::map_response(security_headers))
        .with_state(app)
}

fn asset(kind: &'static str, body: &'static str) -> Response {
    ([(header::CONTENT_TYPE, kind)], body).into_response()
}

async fn security_headers(mut res: Response) -> Response {
    let h = res.headers_mut();
    for (k, v) in [
        ("content-security-policy", "default-src 'self'; img-src 'self' data:; style-src 'self' 'unsafe-inline'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'"),
        ("x-content-type-options", "nosniff"),
        ("referrer-policy", "no-referrer"),
        ("cache-control", "no-store"),
    ] {
        h.insert(k, HeaderValue::from_static(v));
    }
    res
}

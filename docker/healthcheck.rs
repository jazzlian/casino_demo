//! 컨테이너 상태 확인. 첫 화면이 200 으로 열리면 정상(0), 아니면 이상(1)으로 끝난다.
//! 사이트의 첫 화면은 데이터베이스에서 객실과 요금을 읽으므로 사이트와 DB 연결을 함께 확인한다.
//! 다른 포트를 보려면 뒤에 적는다: healthcheck 9090

use std::io::{Read, Result, Write};
use std::net::TcpStream;
use std::process::ExitCode;
use std::time::Duration;

fn check(port: u16) -> Result<bool> {
    let mut site = TcpStream::connect(("127.0.0.1", port))?;
    site.set_read_timeout(Some(Duration::from_secs(4)))?;
    site.write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")?;
    let mut status = [0; 12];
    site.read_exact(&mut status)?;
    Ok(&status == b"HTTP/1.1 200")
}

fn main() -> ExitCode {
    let port = std::env::args().nth(1).and_then(|p| p.parse().ok()).unwrap_or(8080);
    match check(port) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => {
            eprintln!("첫 화면이 열리지 않습니다. docker compose logs 로 원인을 확인하세요.");
            ExitCode::FAILURE
        }
        Err(e) => {
            eprintln!("{port} 포트에 연결할 수 없습니다: {e}");
            ExitCode::FAILURE
        }
    }
}

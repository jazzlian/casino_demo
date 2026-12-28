# 컨테이너로 띄우고 시험하기

Rust 와 PostgreSQL 을 설치하지 않고 Docker 만으로 데이터를 만들고, 사이트를 띄우고, 통합 시험까지 돌립니다.

> 이 구성은 Docker Engine 29.10, Compose 5.8 에서 시험했습니다. 다만 시험한 환경에서 Docker Hub 와 gcr.io 에 접속할 수 없어 베이스 이미지는 대체 이미지로 바꿔 돌렸습니다. 공식 이미지로는 아직 돌려 보지 않았습니다. 자세한 내용은 [시험 결과서](../docs/09_시험결과서.md) 8장에 있습니다.

## 1. 띄우기

[Docker Desktop](https://docs.docker.com/desktop/setup/install/windows-install/) 이나 Docker Engine 이 필요합니다. 디스크는 이미지와 빌드 캐시, 데이터(SF 0.1)까지 10GB 쯤 비워 두세요.

```powershell
cd casino_demo
docker compose up -d --build
```

처음에는 이미지를 빌드하고 데이터를 만드느라 몇 분 걸립니다. 진행 상황은 다른 창에서 `docker compose logs -f seed` 로 볼 수 있습니다. 두 번째부터는 데이터가 남아 있어 금방 뜹니다.

- 고객 화면: <http://127.0.0.1:8080/>
- 직원 화면: <http://127.0.0.1:8080/staff>
- 데이터베이스: `127.0.0.1:15432`, 데이터베이스 `casino`, 사용자 `postgres`, 비밀번호 `casino` (DataGrip, DBeaver, psql 에서 접속)

## 2. 구성

| 서비스 | 하는 일 |
|---|---|
| `db` | PostgreSQL 18 공식 이미지. 데이터는 볼륨에 남습니다 |
| `seed` | 데이터가 없을 때만 `casino build` 를 실행하고 끝납니다. 도중에 멈췄으면 지우고 다시 만듭니다 |
| `web` | 사이트. 셸이 없는 distroless 이미지에서 관리자 권한 없이 돌고, 루트 파일시스템은 읽기 전용입니다 |
| `partner` | 금융정보분석원, 감독기관, 카드사, 머신 관제, 환율, 여행사를 흉내 내는 서버. 실제 기관에는 아무것도 보내지 않습니다 |
| `test`, `test-db` | 통합 시험과 일회용 데이터베이스. 시험을 실행할 때만 뜹니다 |

`db` 가 준비되면 `seed` 가, `seed` 가 끝나고 `partner` 가 답하면 `web` 이 시작합니다.

## 3. 자주 쓰는 명령

| 하고 싶은 일 | 명령 |
|---|---|
| 상태와 로그 보기 | `docker compose ps -a`, `docker compose logs -f web` |
| 통합 시험 | `docker compose run --rm test` |
| 원장 대사 | `docker compose exec web casino verify --reconcile-only` |
| 샘플 쿼리 | `docker compose exec web casino query 07-05` |
| 직원 비밀번호 정하기 | `docker compose exec web casino staff-password U00001` |
| 외부기관을 멈췄다 켜기 | `docker compose stop partner`, `docker compose start partner` |
| 끄기(데이터는 남음) | `docker compose down` |
| **데이터까지 지우고 처음 상태로** | `docker compose down -v` 뒤에 `docker compose up -d` |

`down -v` 는 데이터베이스를 지웁니다. 되돌릴 수 없습니다.

## 4. 외부 연동이 끊겼을 때 보기

1. `docker compose stop partner` 로 모의 기관을 끕니다.
2. 준법감시로 들어가 고액현금거래보고를 보냅니다. 보고는 `전송중`에 머물고, 전산 운영의 외부 연동 화면에는 `재시도 대기`가 쌓입니다. 창구 업무는 그대로 됩니다.
3. `docker compose start partner` 로 켠 뒤 기다리거나 `다시 보내기`를 누르면 접수번호를 받습니다.

## 5. 통합 시험

`docker compose run --rm test` 는 메모리에 일회용 데이터베이스(SF 0.02)를 만들고 `cargo test --workspace` 를 돌립니다. 띄워 둔 사이트의 데이터는 건드리지 않습니다. 처음에는 컴파일하느라 몇 분 걸립니다. 뒤에 `cargo test` 옵션을 붙이면 골라서 돌릴 수 있습니다.

```powershell
docker compose run --rm test -p casino-web --test site the_books
docker compose stop test-db      # 다 돌린 뒤 끄면 메모리가 풀립니다
```

## 6. 코드를 고치면서 보기

`.env` 에 `CASINO_PROFILE=dev` 를 적고 실행합니다. 끝낼 때는 Ctrl+C 를 누릅니다.

```powershell
docker compose watch
```

`crates/` 아래 파일을 저장할 때마다 이미지를 다시 빌드해 사이트를 바꿔 끼웁니다. 기본값인 `release` 는 배포용 최적화 때문에 훨씬 오래 걸립니다.

WSL 안에 설치한 Docker Engine 으로 `/mnt/d` 의 소스를 쓰면 저장한 것을 알아채지 못합니다. 그때는 고친 뒤 `docker compose up -d --build` 를 실행하세요.

`sql/` 을 고쳤으면 데이터를 다시 만들어야 합니다. `docker compose down -v` 뒤에 `docker compose up -d --build` 를 실행하세요.

## 7. 설정

`.env` 에 적습니다. `casino` 를 직접 실행할 때 쓰는 `PGHOST`, `PGPASSWORD`, `CASINO_LISTEN` 은 컨테이너에 영향을 주지 않습니다.

| 변수 | 기본값 | 뜻 |
|---|---|---|
| `CASINO_SCALE` | `0.1` | 데이터 규모. 이미 만든 데이터에는 적용되지 않으므로 바꾼 뒤 `down -v` 로 지우고 다시 띄웁니다 |
| `CASINO_PG_VERSION` | `18` | PostgreSQL 주 버전(16~19). 버전마다 볼륨이 따로 있어 오가며 시험할 수 있습니다 |
| `CASINO_WEB_PORT` | `8080` | 사이트 포트 |
| `CASINO_DB_PORT` | `15432` | 데이터베이스 포트 |
| `CASINO_DB_PASSWORD` | `casino` | 데이터베이스를 처음 만들 때 정해집니다. 나중에 바꾸려면 `down -v` 가 필요합니다 |
| `CASINO_ID_KEY` | (체험용 열쇠) | 여권번호를 잠그는 열쇠. 16자 이상이고, 데이터를 만들기 전에 정해야 합니다. 나중에 바꾸려면 `down -v` 가 필요합니다 |
| `CASINO_DEMO_LOGIN` | `true` | 비밀번호 없는 체험 로그인 |
| `CASINO_PROFILE` | `release` | `dev` 로 두면 고친 뒤 다시 빌드하는 시간이 짧아집니다 |

사이트와 데이터베이스 포트는 이 컴퓨터에서만 열립니다. 다른 컴퓨터에서도 열려면 `compose.yaml` 의 `web` 포트에서 `127.0.0.1:` 을 지우고, 체험 로그인을 끄세요. 모의 기관(`partner`)의 포트는 밖으로 열지 않습니다.

## 8. 문제가 생기면

| 증상 | 확인할 것 |
|---|---|
| `port is already allocated` | 그 포트를 다른 프로그램이 쓰고 있습니다. `CASINO_WEB_PORT` 나 `CASINO_DB_PORT` 를 바꾸세요 |
| `seed` 가 실패해 `web` 이 안 뜸 | `docker compose logs seed` 에 원인이 나옵니다. 고친 뒤 `docker compose up -d` 를 다시 실행하면 데이터를 처음부터 다시 만듭니다 |
| 로그인 실패(사용자 postgres) | 데이터베이스를 만든 뒤 `CASINO_DB_PASSWORD` 를 바꾼 경우입니다 |
| 여권번호를 열 때 풀 수 없다고 나옴 | 데이터를 만든 뒤 `CASINO_ID_KEY` 를 바꾼 경우입니다. 원래 값으로 되돌리세요 |
| `web` 에서 셸이 안 열림 | 셸이 없는 이미지입니다. Docker Desktop 이라면 `docker debug casino_demo-web-1` 로 들여다볼 수 있습니다 |

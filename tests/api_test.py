#!/usr/bin/env python3
"""통합시험. 실행 중인 서버에 실제 요청을 보내 업무 규칙과 동시성을 확인한다.
사용법: python tests/api_test.py [http://localhost:8080] [비밀번호]
데모 데이터에 시험 거래가 추가되므로, 처음 상태가 필요하면 DB 볼륨을 지우고 다시 생성한다."""
import json, os, sys, time, urllib.error, urllib.request
from concurrent.futures import ThreadPoolExecutor

BASE = sys.argv[1] if len(sys.argv) > 1 else "http://localhost:8080"
PW = sys.argv[2] if len(sys.argv) > 2 else os.environ.get("CBR_DEMO_PASSWORD", "Demo!2026")
RUN = str(int(time.time()))[-7:]
results = []

class Client:
    def __init__(self, login=None):
        self.cookie = ""
        if login:
            s, _ = self.call("login", {"login": login, "password": PW})
            assert s == 200, f"{login} 로그인 실패"
    def call(self, path, body=None):
        req = urllib.request.Request(f"{BASE}/api/{path}", data=None if body is None else json.dumps(body).encode(),
                                     headers={"content-type": "application/json", "cookie": self.cookie})
        try:
            r = urllib.request.urlopen(req)
        except urllib.error.HTTPError as e:
            r = e
        if r.headers.get("set-cookie"):
            self.cookie = r.headers["set-cookie"].split(";")[0]
        text = r.read().decode()
        try:
            return r.status, json.loads(text)
        except ValueError:
            return r.status, text

def check(tid, name, ok, info=""):
    results.append(bool(ok))
    print(f"[{'통과' if ok else '실패'}] {tid} {name}" + ("" if ok else f"  → {info}"))

casino, hotel, aml = Client("casino"), Client("hotel"), Client("aml")
staff, mgr, execu, admin, audit = Client("prcstaff"), Client("prcmgr"), Client("exec"), Client("admin"), Client("auditor")
BIZ = casino.call("me")[1]["biz_date"]

# 인증·권한
check("T-01", "로그인하지 않으면 조회 불가", Client().call("view/ir.kpi")[0] == 401)
s, r = Client().call("login", {"login": "exec", "password": "wrong"})
check("T-02", "틀린 비밀번호 거절", s == 401, r)
check("T-03", "호텔 담당은 카지노 고객 조회 불가", hotel.call("view/cms.players")[0] == 403)
check("T-04", "경영진은 출납 거래 불가(직무분리)", execu.call("cms/cage", {"casino_id": "ICN", "txn_type": "CHIP_BUY", "pay_method": "CASH", "amount": 10000})[0] == 403)
s, r = hotel.call("view/pms.types?prop=" + urllib.request.quote("' OR 1=1 --"))
check("T-05", "조회조건에 SQL 구문을 넣어도 문자열로만 처리", s == 200, r)

# 입장 판정
def adm(**k):
    return casino.call("cms/admission", {"casino_id": "ICN", "doc_type": "PASSPORT", "nationality": "JPN", "birth_date": "1990-01-01", "name_en": "TEST GUEST", "gender": "F", **k})
s, r = adm(doc_no="ZA" + RUN); cust = r.get("customer_id")
check("T-10", "외국인 여권 입장 허용, 신규고객 등록", s == 200 and r["allowed"] and cust, r)
s, r = adm(doc_no="ZA" + RUN)
check("T-11", "재방문은 같은 고객번호", r.get("customer_id") == cust, r)
s, r = adm(doc_no="ZA" + RUN, birth_date="1991-01-01")
check("T-12", "등록정보와 생년월일이 다르면 판정 중단", s == 409, r)
s, r = adm(doc_no="ZB" + RUN, nationality="KOR")
check("T-13", "내국인 거절", s == 200 and not r["allowed"], r)
s, r = adm(doc_no="ZC" + RUN, nationality="KOR", doc_type="PR_CARD")
check("T-14", "해외이주자(영주권) 허용", s == 200 and r["allowed"], r)
young = f"{int(BIZ[:4]) - 18}-01-01"
s, r = adm(doc_no="ZD" + RUN, birth_date=young)
check("T-15", "19세 미만 거절", s == 200 and not r["allowed"], r)
s, r = adm(doc_type="NONE", nationality="", birth_date=None)
check("T-16", "서류 미제시 거절", s == 200 and not r["allowed"], r)
s, r = adm(doc_no="ZE" + RUN, casino_staff=True)
check("T-17", "카지노 종사원 거절", s == 200 and not r["allowed"], r)

# 출납·자금세탁방지
def cage(amount, typ="CHIP_BUY", c=cust, casino_id="ICN", cur="KRW"):
    return casino.call("cms/cage", {"casino_id": casino_id, "customer_id": c, "txn_type": typ, "pay_method": "CASH", "currency": cur, "amount": amount})
check("T-20", "입장기록 없는 영업장 거래 거절", cage(10000, casino_id="SEL")[0] == 409)
check("T-21", "299만원은 고객확인 없이 가능", cage(2_990_000)[0] == 200)
s, r = cage(3_000_000)
check("T-22", "300만원은 고객확인 없으면 차단", s == 409 and r["code"] == "KYC_REQUIRED", r)
s, r = cage(10_000, "FX_BUY", cur="USD")
check("T-23", "미화 1만달러 환전은 고객확인 없으면 차단", s == 409 and r["code"] == "KYC_REQUIRED", r)
s, r = aml.call("cmp/kyc", {"customer_id": cust, "risk_grade": "HIGH", "fund_source": ""})
check("T-24", "고위험 고객은 자금원천 없이 등록 불가", s == 400, r)
check("T-25", "고객확인 등록", aml.call("cmp/kyc", {"customer_id": cust, "risk_grade": "HIGH", "fund_source": "사업소득"})[0] == 200)
s, r = cage(7_000_000)
check("T-26", "누계 999만원은 보고 대상 아님", s == 200 and not r["ctr"], r)
s, r = cage(10_000)
check("T-27", "누계 1천만원 도달 시 CTR 자동 등록", s == 200 and r["ctr"], r)
s, r = cage(-5)
check("T-28", "음수 금액 거절", s == 400, r)
s, r = aml.call("cmp/id-doc", {"customer_id": cust, "reason": "고객확인 재검증"})
check("T-29", "여권번호 복호화 열람(사유 기록)", s == 200 and "ZA" + RUN in r["message"], r)
check("T-30", "카지노 담당은 여권번호 열람 불가", casino.call("cmp/id-doc", {"customer_id": cust, "reason": "단순 확인용"})[0] == 403)

# TITO
s, r = casino.call("tito/issue", {"machine_id": 1, "amount": 150000}); no = r.get("validation_no", "")
check("T-40", "티켓 발행", s == 200 and len(no) == 18, r)
bad = no[:-1] + str((int(no[-1]) + 1) % 10)
check("T-41", "체크디지트 오류 거절", casino.call("tito/redeem", {"validation_no": bad, "casino_id": "ICN"})[0] == 400)
check("T-42", "다른 영업장 지급 거절", casino.call("tito/redeem", {"validation_no": no, "casino_id": "SEL"})[0] == 409)
with ThreadPoolExecutor(20) as ex:
    codes = list(ex.map(lambda _: casino.call("tito/redeem", {"validation_no": no, "casino_id": "ICN"})[0], range(20)))
check("T-43", "같은 티켓 20건 동시 지급 요청에 1건만 성공", codes.count(200) == 1 and codes.count(409) == 19, codes)
check("T-44", "500만원 초과 티켓 발행 거절", casino.call("tito/issue", {"machine_id": 1, "amount": 5_000_100})[0] == 400)

# PMS
for room in hotel.call("view/pms.rooms")[1]:
    if room["status"] == "VD" and room["type_name"] == "디럭스": hotel.call("pms/clean", {"id": room["room_id"]})
arr = hotel.call("view/pms.arrivals")[1]
ids = [a["reservation_id"] for a in arr if a["type_name"] == "디럭스"][:6]
with ThreadPoolExecutor(6) as ex:
    rs = list(ex.map(lambda i: hotel.call("pms/checkin", {"id": i}), ids))
rooms = [r["message"].split("호")[0] for s, r in rs if s == 200]
check("T-50", f"동시 체크인 {len(ids)}건에 객실 중복 배정 없음", len(rooms) >= 1 and len(rooms) == len(set(rooms)), rs)
done = [i for i, (s, _) in zip(ids, rs) if s == 200]
check("T-51", "같은 예약 재체크인 거절", bool(done) and hotel.call("pms/checkin", {"id": done[0]})[0] == 409)
dep = [d for d in hotel.call("view/pms.departures")[1] if d["depart_on"] == BIZ]
s, r = hotel.call("pms/checkout", {"id": dep[0]["stay_id"]})
check("T-52", "체크아웃 정산", s == 200, r)
check("T-53", "이미 퇴실한 투숙 재정산 거절", hotel.call("pms/checkout", {"id": dep[0]["stay_id"]})[0] == 409)
early = next(d for d in hotel.call("view/pms.departures")[1] if d["plan_code"] == "CMP" and d["depart_on"] > BIZ)
s, r = hotel.call("pms/checkout", {"id": early["stay_id"]})
check("T-55", "콤프 고객 조기 퇴실(금액 대사는 T-71에서 확인)", s == 200 and "일찍" in r["message"], r)
def book(_):
    return hotel.call("pms/reserve", {"room_type_id": 8, "customer_id": 10001, "arrive_on": f"{int(BIZ[:4]) + 1}-02-08", "nights": 1, "guests": 2, "plan_code": "BAR"})[0]
with ThreadPoolExecutor(12) as ex:
    codes = list(ex.map(book, range(12)))
check("T-54", "로열스위트 6실에 12건 동시 예약해도 초과예약 없음", codes.count(200) <= 6 and codes.count(409) >= 6, codes)

# 단가관리
pr = staff.call("view/prc.prices")[1]
item = next(p for p in pr if p["to_on"] is None and p["item_id"] >= 20)
def ask(rate):
    import datetime
    d = (datetime.date.fromisoformat(BIZ) + datetime.timedelta(days=30)).isoformat()
    return staff.call("prc/request", {"item_id": item["item_id"], "supplier_id": item["supplier_id"], "new_price": round(item["unit_price"] * rate), "apply_from": d, "reason": "통합시험 단가 변경"})
def rid(resp):
    return int("".join(c for c in resp[1]["message"].split("번")[1] if c.isdigit()))
a, b = ask(1.05), ask(1.30)
check("T-60", "구매담당은 승인 불가", staff.call("prc/decide", {"id": rid(a), "approve": True})[0] == 403)
s, r = mgr.call("prc/decide", {"id": rid(b), "approve": True})
check("T-61", "10% 초과 인상은 팀장 승인 불가", s == 409, r)
s, r = mgr.call("prc/decide", {"id": rid(a), "approve": True})
check("T-62", "5% 인상 팀장 승인", s == 200, r)
s, r = execu.call("prc/decide", {"id": rid(b), "approve": True})
check("T-63", "요청 후 기존 단가가 바뀌면 승인 거절", s == 409, r)
execu.call("prc/decide", {"id": rid(b), "approve": False})
rows = [p for p in staff.call("view/prc.prices")[1] if (p["item_id"], p["supplier_id"]) == (item["item_id"], item["supplier_id"])]
check("T-64", "승인 후 단가 이력이 끊기지 않고 이어짐", len(rows) >= 2 and rows[0]["to_on"] == rows[1]["from_on"] or len(rows) >= 2 and rows[1]["to_on"] == rows[0]["from_on"], rows)

# DW·감사
s, r = admin.call("dw/etl", {})
check("T-70", "DW 재적재", s == 200, r)
fails = [d["check_code"] for d in execu.call("view/dw.dq")[1] if not d["passed_yn"]]
check("T-71", "정합성 검증: 의도한 카운트 차이(DQ-03)만 불일치", fails == ["DQ-03"], fails)
v = audit.call("view/sec.verify")[1][0]
check("T-72", "감사로그 해시체인 이상 없음", v["broken"] == 0 and v["total"] > 0, v)
check("T-73", "경영진은 감사로그 조회 불가", execu.call("view/sec.audit")[0] == 403)
names = ["ir.kpi", "ir.monthly", "ir.property", "ir.alerts", "cms.daily", "cms.game", "cms.tables", "cms.count_diff", "cms.rtp", "cms.nation", "cms.deny", "cms.admissions", "cms.players",
         "cms.cage", "cms.credit", "cms.agent", "tito.kpi", "tito.channel", "tito.recon", "tito.find", "tito.open", "pms.kpi", "pms.daily", "pms.rooms", "pms.arrivals", "pms.departures", "pms.types",
         "pms.channel", "hr.summary", "hr.week52", "hr.minwage", "hr.training", "hr.payroll", "prc.prices", "prc.requests", "prc.deviation", "prc.menu", "cmp.rules", "cmp.ctr", "cmp.ctr_month",
         "cmp.str", "cmp.kyc_due", "cmp.casino", "dw.dq", "dw.runs", "dw.tables", "dw.nation", "dw.tier", "dw.cost"]
slow, broken = [], []
for n in names:
    for prop in ("", "PUS"):
        t = time.time()
        s, r = execu.call(f"view/{n}?prop={prop}&from={BIZ[:4]}-01-01&to={BIZ}&q=")
        if s != 200: broken.append(n)
        if time.time() - t > 2: slow.append((n, round(time.time() - t, 1)))
check("T-74", f"조회 {len(names)}종 연간 범위 정상 응답", not broken, broken)
check("T-75", "연간 범위 조회 2초 이내", not slow, slow)

print(f"\n{len(results)}건 중 {sum(results)}건 통과")
sys.exit(0 if all(results) else 1)

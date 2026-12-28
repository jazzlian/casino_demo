"""DB 카탈로그와 문서에서 산출물정의서.xlsx 를 만든다. 사용법: PG 환경변수를 설정하고 python tools/make_workbook.py"""
import json, re, subprocess, sys
from openpyxl import Workbook
from openpyxl.styles import Alignment, Border, Font, PatternFill, Side
from openpyxl.utils import get_column_letter

DB = sys.argv[1] if len(sys.argv) > 1 else "cbr"
SCH = "('ir','cms','tito','pms','hr','prc','cmp','sec','dw')"
ORDER = "array_position(ARRAY['ir','cms','tito','pms','hr','prc','cmp','sec','dw']::name[], n.nspname)"

def q(sql):
    out = subprocess.run(["psql", DB, "-Atc", f"SELECT coalesce(json_agg(row_),'[]') FROM ({sql}) row_"], capture_output=True, text=True, check=True).stdout
    return [list(r.values()) for r in json.loads(out)]

def md_rows(path, prefix):
    return [[c.strip() for c in l.strip().strip("|").split("|")] for l in open(path, encoding="utf8") if re.match(rf"\| {prefix}-", l)]

FONT = "맑은 고딕"
HEAD = PatternFill("solid", fgColor="0D4F43")
LINE = Border(bottom=Side(style="thin", color="D5DDDB"))
wb = Workbook()

def sheet(title, note, cols, rows):
    ws = wb.create_sheet(title)
    ws["A1"] = title; ws["A1"].font = Font(name=FONT, size=14, bold=True)
    ws["A2"] = note; ws["A2"].font = Font(name=FONT, size=10, color="55645F")
    for i, (h, w) in enumerate(cols, 1):
        c = ws.cell(4, i, h); c.font = Font(name=FONT, size=10, bold=True, color="FFFFFF"); c.fill = HEAD
        c.alignment = Alignment(vertical="center")
        ws.column_dimensions[get_column_letter(i)].width = w
    for r, row in enumerate(rows, 5):
        for i, v in enumerate(row, 1):
            c = ws.cell(r, i, v); c.font = Font(name=FONT, size=10); c.border = LINE
            c.alignment = Alignment(vertical="top", wrap_text=cols[i - 1][1] >= 30)
            if isinstance(v, (int, float)): c.number_format = "#,##0"
    ws.freeze_panes = "A5"
    ws.auto_filter.ref = f"A4:{get_column_letter(len(cols))}{4 + len(rows)}"
    ws.page_setup.orientation = "landscape"; ws.page_setup.fitToWidth = 1; ws.page_setup.fitToHeight = 0
    ws.sheet_properties.pageSetUpPr.fitToPage = True
    ws.print_title_rows = "4:4"
    return ws

tables = q(f"""SELECT n.nspname s, obj_description(n.oid,'pg_namespace') sn, c.relname t, obj_description(c.oid) tn,
  (SELECT count(*) FROM pg_attribute a WHERE a.attrelid=c.oid AND a.attnum>0 AND NOT a.attisdropped) cols,
  (xpath('/row/c/text()', query_to_xml(format('select count(*) c from %I.%I',n.nspname,c.relname),false,true,'')))[1]::text::bigint AS cnt
  FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace WHERE c.relkind='r' AND n.nspname IN {SCH} ORDER BY {ORDER}, c.relname""")
columns = q(f"""SELECT n.nspname||'.'||c.relname t, obj_description(c.oid) tn, a.attnum no, a.attname col, col_description(c.oid,a.attnum) cn, format_type(a.atttypid,a.atttypmod) ty,
  CASE WHEN a.attnotnull THEN 'N' ELSE 'Y' END nul,
  CASE WHEN EXISTS (SELECT 1 FROM pg_constraint k WHERE k.conrelid=c.oid AND k.contype='p' AND a.attnum=ANY(k.conkey)) THEN 'PK' END pk,
  (SELECT string_agg(k.confrelid::regclass::text, ', ') FROM pg_constraint k WHERE k.conrelid=c.oid AND k.contype='f' AND a.attnum=ANY(k.conkey)) fk,
  CASE WHEN a.attgenerated='s' THEN '생성열: '||pg_get_expr(d.adbin,d.adrelid) WHEN a.attidentity<>'' THEN '자동채번' ELSE pg_get_expr(d.adbin,d.adrelid) END df
  FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace JOIN pg_attribute a ON a.attrelid=c.oid AND a.attnum>0 AND NOT a.attisdropped
  LEFT JOIN pg_attrdef d ON d.adrelid=c.oid AND d.adnum=a.attnum WHERE c.relkind='r' AND n.nspname IN {SCH} ORDER BY {ORDER}, c.relname, a.attnum""")
cons = q(f"""SELECT k.conrelid::regclass::text t, obj_description(k.conrelid) tn, k.conname nm, CASE k.contype WHEN 'c' THEN '검사' WHEN 'u' THEN '유일' WHEN 'x' THEN '기간중복 배제' END kind, pg_get_constraintdef(k.oid) def
  FROM pg_constraint k JOIN pg_class c ON c.oid=k.conrelid JOIN pg_namespace n ON n.oid=c.relnamespace WHERE k.contype IN ('c','u','x') AND n.nspname IN {SCH} ORDER BY {ORDER}, 1, 4, 3""")

wb.remove(wb.active)
sheet("테이블목록", "행 수는 샘플데이터 생성 후 기준", [("스키마", 10), ("주제영역", 26), ("테이블", 24), ("테이블명", 36), ("컬럼 수", 10), ("행 수", 12)], tables)
sheet("컬럼정의", "컬럼명(한글)은 DB 코멘트와 같다", [("테이블", 28), ("테이블명", 28), ("순번", 7), ("컬럼", 22), ("컬럼명", 40), ("자료형", 26), ("NULL", 7), ("키", 6), ("참조", 22), ("기본값·생성식", 44)], columns)
sheet("제약조건", "검사, 유일, 기간중복 배제 제약", [("테이블", 26), ("테이블명", 28), ("제약명", 40), ("구분", 14), ("정의", 90)], cons)
sheet("코드정의", "ir.common_code", [("코드그룹", 14), ("코드", 18), ("코드명", 28), ("순서", 8)], q("SELECT code_group, code, code_name, sort_no FROM ir.common_code ORDER BY 1, 4"))
sheet("요구사항추적", "docs/03_요구사항정의서.md 와 같은 내용", [("ID", 12), ("시스템·구분", 14), ("요구사항", 60), ("근거", 20), ("상태", 9), ("시험", 26)], md_rows("docs/03_요구사항정의서.md", "[FN]"))
sheet("법령규칙", "cmp.legal_rule. 원문확인필요 항목은 실제 사업 전 조문 대조가 필요하다", [("ID", 8), ("법령", 26), ("조항", 24), ("요지", 46), ("시스템 통제", 46), ("상태", 11), ("확인수준", 14), ("출처", 60)], q("SELECT * FROM cmp.legal_rule ORDER BY rule_id"))
sheet("통합시험", "docs/07_시험결과서.md 와 같은 내용", [("번호", 9), ("내용", 64), ("결과", 9)], md_rows("docs/07_시험결과서.md", "T"))
wb.save("docs/산출물정의서.xlsx")
print([(w.title, w.max_row - 4) for w in wb])

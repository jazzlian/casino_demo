import re
# migrations/001_schema.sql 을 고친 뒤 프로젝트 폴더에서 python tools/gen_comments.py 로 실행한다
out=["-- 001_schema.sql 의 인라인 주석에서 생성한 테이블·컬럼 코멘트"]
t=None
for l in open('migrations/001_schema.sql',encoding='utf8'):
    m=re.match(r'CREATE SCHEMA (\w+);\s*-- (.+)',l)
    if m: out.append(f"COMMENT ON SCHEMA {m[1]} IS '{m[2].strip()}';"); continue
    m=re.match(r'CREATE TABLE ([\w.]+) \( -- (.+)',l)
    if m: t=m[1]; out.append(f"COMMENT ON TABLE {t} IS '{m[2].strip()}';"); continue
    if l.startswith(')'): t=None
    if t and '--' in l:
        m=re.match(r'\s+([a-z]\w*)\s+(?:text|int|bigint|date|timestamptz|numeric|char|bytea|boolean|jsonb|daterange)',l)
        if m: pend=m[1]; out.append(f"COMMENT ON COLUMN {t}.{m[1]} IS '{l.split('--',1)[1].strip()}';")
        elif 'STORED' in l and last: out.append(f"COMMENT ON COLUMN {t}.{last} IS '{l.split('--',1)[1].strip()}';")
        last=None
    elif t:
        m=re.match(r'\s+([a-z]\w*)\s+bigint GENERATED',l)
        if m: last=m[1]
open('migrations/002_comments.sql','w',encoding='utf8').write('\n'.join(out)+'\n')

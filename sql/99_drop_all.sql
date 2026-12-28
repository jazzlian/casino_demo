-- ============================================================================
--  casino : 복합리조트 업무 테스트용 데모 데이터베이스
--  99. 전체 삭제 (주의: 모든 데이터 삭제)
--  (자동 생성: casino gen ddl — 수정은 crates/casino-model 에서)
--  대상: PostgreSQL 16 이상
-- ============================================================================
\set ON_ERROR_STOP on
SET client_min_messages = warning;
SET timezone TO 'Asia/Seoul';


DROP SCHEMA IF EXISTS gen CASCADE;
DROP SCHEMA IF EXISTS sim CASCADE;
DROP SCHEMA IF EXISTS digital CASCADE;
DROP SCHEMA IF EXISTS audit CASCADE;
DROP SCHEMA IF EXISTS dw CASCADE;
DROP SCHEMA IF EXISTS accounting CASCADE;
DROP SCHEMA IF EXISTS integration CASCADE;
DROP SCHEMA IF EXISTS surveillance CASCADE;
DROP SCHEMA IF EXISTS compliance CASCADE;
DROP SCHEMA IF EXISTS hr CASCADE;
DROP SCHEMA IF EXISTS pricing CASCADE;
DROP SCHEMA IF EXISTS hotel CASCADE;
DROP SCHEMA IF EXISTS tito CASCADE;
DROP SCHEMA IF EXISTS cage CASCADE;
DROP SCHEMA IF EXISTS casino CASCADE;
DROP SCHEMA IF EXISTS customer CASCADE;
DROP SCHEMA IF EXISTS resort CASCADE;
DROP SCHEMA IF EXISTS common CASCADE;

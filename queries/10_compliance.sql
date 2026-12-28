-- ============================================================================
--  casino 업무 샘플 쿼리 : 10. 준법
-- ============================================================================

-- [10-01] 기한이 다가오는 일
-- 용도: 준법감시 담당자의 아침 점검표. 음수면 이미 지났다
SELECT item AS 구분, COALESCE(property_code, '법인') AS 사업장, count(*) AS 건수, min(due_date) AS 가장빠른기한, min(due_date) - common.fn_business_date() AS 남은일수 FROM compliance.v_deadline GROUP BY 1, 2 ORDER BY 4;

-- [10-02] 고액현금거래보고(CTR) 현황
-- 용도: 법인별 상태. 하루 1천만원 이상, 30일 안에 보고
SELECT c.company_name AS 법인, common.fn_code_name('REPORT_STATUS', r.report_status) AS 상태, count(*) AS 건수, sum(r.amount) AS 금액, min(r.due_date) AS 가장빠른기한
FROM compliance.ctr_report r JOIN resort.company c USING (company_code) WHERE r.business_date > common.fn_business_date() - 60 GROUP BY 1, r.report_status ORDER BY 1, r.report_status;

-- [10-03] 반려된 CTR 과 반려 사유
-- 용도: 고쳐서 다시 보낼 건
SELECT r.report_no AS 보고번호, c.customer_no AS 고객번호, r.business_date AS 거래일, r.amount AS 금액, r.due_date AS 기한, m.response_code AS 응답코드, m.response_message AS 사유
FROM compliance.ctr_report r JOIN customer.customer c USING (customer_id) LEFT JOIN integration.message m ON m.interface_code = 'FIU-CTR' AND m.source_id = r.ctr_id WHERE r.report_status = '04' ORDER BY r.due_date;

-- [10-04] CTR 대상인데 보고서가 없는 거래
-- 용도: 누락 점검. 결과가 비어 있어야 정상이다
SELECT p.company_code AS 법인, v.customer_id AS 고객, v.business_date AS 거래일, common.fn_code_name('CASH_FLOW', v.flow_type) AS 방향, sum(v.amount) AS 금액
FROM compliance.v_customer_cash v JOIN resort.property p USING (property_code) WHERE v.business_date BETWEEN common.fn_business_date() - 30 AND common.fn_business_date() - 1
GROUP BY p.company_code, v.customer_id, v.business_date, v.flow_type HAVING sum(v.amount) >= (SELECT common.fn_param('CTR_AMOUNT'))
   AND NOT EXISTS (SELECT 1 FROM compliance.ctr_report r WHERE r.company_code = p.company_code AND r.customer_id = v.customer_id AND r.business_date = v.business_date AND r.flow_type = v.flow_type);

-- [10-05] 검토를 기다리는 의심거래 탐지
-- 용도: 보고할지 정할 건. 보고하기로 정하면 3영업일 안에 낸다
SELECT a.alert_id AS 번호, common.fn_code_name('AML_RULE', a.rule_code) AS 규칙, c.customer_no AS 고객번호, common.fn_code_name('RISK_GRADE', c.risk_grade) AS 위험등급, a.business_date AS 탐지일, a.amount AS 금액, a.detail AS 내용
FROM compliance.aml_alert a JOIN customer.customer c USING (customer_id) WHERE a.alert_status = '01' ORDER BY a.business_date DESC, a.amount DESC;

-- [10-06] 탐지 규칙별 보고 전환율
-- 용도: 규칙이 너무 느슨하거나 엄격한지
SELECT common.fn_code_name('AML_RULE', rule_code) AS 규칙, count(*) AS 탐지, count(*) FILTER (WHERE alert_status = '02') AS 보고, count(*) FILTER (WHERE alert_status = '03') AS 보고안함, round(100.0 * count(*) FILTER (WHERE alert_status = '02') / nullif(count(*) FILTER (WHERE alert_status <> '01'), 0), 1) AS "전환율(%)"
FROM compliance.aml_alert GROUP BY rule_code ORDER BY rule_code;

-- [10-07] 고객확인 주기가 지난 고객
-- 용도: 다음 방문 때 다시 확인할 고객. 최근 1년에 온 고객만
SELECT c.customer_no AS 고객번호, common.fn_code_name('RISK_GRADE', c.risk_grade) AS 위험등급, c.next_kyc_date AS 확인예정일, v.last_visit_date AS 최근방문 FROM customer.customer c JOIN dw.customer_value v ON v.customer_id = c.customer_id AND v.snapshot_month = (SELECT max(snapshot_month) FROM dw.customer_value)
WHERE c.next_kyc_date < common.fn_business_date() AND c.customer_status = '01' ORDER BY c.risk_grade DESC, c.next_kyc_date LIMIT 20;

-- [10-08] 올해 관광진흥개발기금과 개별소비세
-- 용도: 영업장별 연간 누진. 다음 구간까지 남은 매출
SELECT l.property_code AS 사업장, common.fn_code_name('LEVY_TYPE', l.levy_type) AS 구분, l.year_revenue AS 연누계매출, l.year_amount AS 납부예상, round(100 * l.year_amount / nullif(l.year_revenue, 0), 2) AS "실효율(%)",
       (SELECT min(b.upper_amount) - l.year_revenue FROM compliance.levy_bracket b WHERE b.levy_type = l.levy_type AND b.upper_amount > l.year_revenue) AS 다음구간까지
FROM compliance.levy l WHERE l.base_month = (SELECT max(base_month) FROM compliance.levy) ORDER BY 1, l.levy_type;

-- [10-09] 감독기관 월별 보고
-- 용도: 다음 달 10일까지 낼 보고와 내용
SELECT property_code AS 사업장, to_char(report_month, 'YYYY-MM') AS 월, common.fn_code_name('REG_REPORT_TYPE', report_type) AS 보고, due_date AS 기한, common.fn_code_name('REPORT_STATUS', report_status) AS 상태, content AS 내용 FROM compliance.regulatory_report
WHERE report_month = (SELECT max(report_month) FROM compliance.regulatory_report) ORDER BY 1, report_type;

-- [10-10] 검사 유효기간이 90일 안에 끝나는 시설
-- 용도: 머신, 전산시설, 폐쇄회로, 카운트룸 검사 예약
SELECT x.property_code AS 사업장, common.fn_code_name('INSPECTION_TARGET', x.target_type) AS 대상, x.valid_until AS 유효일, x.valid_until - common.fn_business_date() AS 남은일수
FROM (SELECT DISTINCT ON (property_code, target_type) property_code, target_type, valid_until FROM compliance.inspection WHERE target_type <> '01' ORDER BY property_code, target_type, inspected_date DESC) x WHERE x.valid_until <= common.fn_business_date() + 90 ORDER BY 3;

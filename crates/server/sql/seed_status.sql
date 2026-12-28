-- 샘플데이터 전용: 과거 보고 건을 처리 완료 상태로 만든다(최근 건만 미처리로 남김)
UPDATE cmp.ctr_report SET status = 'REPORTED', reported_at = (biz_date + 1 + (ctr_id % 5)::int) + time '10:00'
WHERE biz_date < (SELECT param_value::date FROM ir.system_param WHERE param_key = 'BIZ_DATE') - 6;
UPDATE cmp.str_case SET status = CASE WHEN case_id % 3 = 0 THEN 'CLOSED' ELSE 'REPORTED' END,
       decided_by = 'aml', decided_at = window_to + 1 + time '14:00',
       decision_note = CASE WHEN case_id % 3 = 0 THEN '사업소득 증빙 확인, 의심 해소' ELSE '자금원천 소명 불충분, 보고' END
WHERE window_to < (SELECT param_value::date FROM ir.system_param WHERE param_key = 'BIZ_DATE') - 30;

-- 앱 계정(cbr_app) 최소권한. 마이그레이션 때마다 다시 적용한다.
GRANT USAGE ON SCHEMA sec, ir, hr, prc, cms, tito, pms, cmp, dw TO cbr_app;
GRANT SELECT ON ALL TABLES IN SCHEMA sec, ir, hr, prc, cms, tito, pms, cmp, dw TO cbr_app;
GRANT USAGE ON ALL SEQUENCES IN SCHEMA ir, prc, cms, tito, pms, cmp, dw TO cbr_app;
GRANT INSERT ON ir.customer, cms.admission, cms.cage_txn, tito.ticket, tito.ticket_event, pms.reservation, pms.stay, pms.folio_item,
                prc.price_request, prc.unit_price, cmp.kyc_record, cmp.ctr_report, cmp.str_case, sec.audit_log, sec.session TO cbr_app;
GRANT UPDATE ON tito.ticket, pms.reservation, pms.stay, pms.room, prc.price_request, prc.unit_price, cmp.ctr_report, cmp.str_case TO cbr_app;
GRANT UPDATE (amount) ON cms.comp TO cbr_app;
GRANT UPDATE (fail_count, locked_until) ON sec.app_user TO cbr_app;
GRANT DELETE ON sec.session TO cbr_app;
GRANT INSERT, DELETE ON ALL TABLES IN SCHEMA dw TO cbr_app;

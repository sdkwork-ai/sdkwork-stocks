-- sdkwork:migration
-- id: 0001_stocks_reference_indexes
-- engine: postgres
-- module: stocks
-- purpose: Revert the reference/tenant supporting indexes.
-- reversible: true
-- rollback: down-migration
-- transactional: false
-- lock: share-update-exclusive (DROP INDEX CONCURRENTLY does not block reads/writes)
-- lock_timeout: 5s
-- statement_timeout: 60min

SET lock_timeout = '5s';
SET statement_timeout = '60min';

DROP INDEX CONCURRENTLY IF EXISTS idx_stock_alert_event_rule_id;
DROP INDEX CONCURRENTLY IF EXISTS idx_stock_instrument_translation_instrument_id;

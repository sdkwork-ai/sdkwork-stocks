//! PostgreSQL regression for the alert evaluation worker.
//!
//! Requires `SDKWORK_DATABASE_TEST_POSTGRES_URL`; skips cleanly when unset.

use sdkwork_stocks_alert_worker::{deliver_once, evaluate_once};
use sqlx::postgres::PgPoolOptions;
use sqlx::Row;

fn test_database_url() -> Option<String> {
    std::env::var("SDKWORK_DATABASE_TEST_POSTGRES_URL").ok()
}

#[tokio::test]
async fn worker_triggers_matching_rules_and_honors_cooldown() {
    let Some(url) = test_database_url() else {
        return;
    };
    let schema = format!("stocks_alert_worker_test_{}", std::process::id());
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await
        .expect("connect test postgres");
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "DROP SCHEMA IF EXISTS {schema} CASCADE"
    )))
    .execute(&admin)
    .await
    .expect("drop stale schema");
    sqlx::query(sqlx::AssertSqlSafe(format!("CREATE SCHEMA {schema}")))
        .execute(&admin)
        .await
        .expect("create schema");
    let connection_schema = schema.clone();
    let pool = PgPoolOptions::new()
        .max_connections(2)
        .after_connect(move |connection, _| {
            let schema = connection_schema.clone();
            Box::pin(async move {
                sqlx::query(sqlx::AssertSqlSafe(format!(
                    "SET search_path TO {schema}, public"
                )))
                .execute(connection)
                .await?;
                Ok(())
            })
        })
        .connect(&url)
        .await
        .expect("connect schema pool");
    let baseline = include_str!("../../../database/ddl/baseline/postgres/0001_stocks_baseline.sql");
    sqlx::raw_sql(sqlx::AssertSqlSafe(baseline.to_string()))
        .execute(&pool)
        .await
        .expect("apply stocks baseline");
    sqlx::raw_sql(sqlx::AssertSqlSafe(
        r#"
        INSERT INTO stock_instrument
            (id, tenant_id, company_id, listing_id, market_code, exchange_code, board_code,
             ticker, isin, security_type, share_class, currency_code, lot_size, listed_at,
             is_tradable, status, source, created_at, updated_at)
        VALUES
            ('instrument-1', '100001', 'company-1', 'listing-1', 'CN_A', 'SSE', 'MAIN',
             '600001', NULL, 'common_stock', 'ordinary', 'CNY', 100, '2020-01-01',
             TRUE, 'active', 'test', '2026-01-01', '2026-01-01');
        INSERT INTO stock_quote_snapshot
            (id, tenant_id, instrument_id, last_price_minor, change_bps, volume,
             amount_minor, as_of, source, created_at, updated_at)
        VALUES
            ('snapshot-1', '100001', 'instrument-1', '1234', 123, '1000000',
             '123400000', '2026-11-25T03:00:00Z', 'test', '2026-11-25T03:00:00Z', '2026-11-25T03:00:00Z');
        INSERT INTO stock_watchlist
            (id, tenant_id, owner_user_id, name, is_default, visibility, sort_order,
             item_count, created_at, updated_at)
        VALUES
            ('watchlist-1', '100001', 'user-a', '核心持仓', TRUE, 'private', 0, 1,
             '2026-01-01', '2026-01-01');
        INSERT INTO stock_watchlist_item
            (id, tenant_id, watchlist_id, instrument_id, sort_order, alert_enabled,
             added_at, created_at, updated_at)
        VALUES
            ('item-1', '100001', 'watchlist-1', 'instrument-1', 0, TRUE,
             '2026-01-01', '2026-01-01', '2026-01-01');
        INSERT INTO stock_alert_rule
            (id, tenant_id, watchlist_item_id, owner_user_id, rule_type, threshold_bps,
             threshold_minor, channel, cooldown_seconds, enabled, created_at, updated_at)
        VALUES
            ('rule-price-up', '100001', 'item-1', 'user-a', 'price_above', NULL,
             '1000', 'inbox', 300, TRUE, '2026-01-01', '2026-01-01'),
            ('rule-price-down', '100001', 'item-1', 'user-a', 'price_below', NULL,
             '1000', 'inbox', 300, TRUE, '2026-01-01', '2026-01-01'),
            ('rule-change-up', '100001', 'item-1', 'user-a', 'change_above', 100,
             NULL, 'inbox', 300, TRUE, '2026-01-01', '2026-01-01'),
            ('rule-change-down', '100001', 'item-1', 'user-a', 'change_below', 500,
             NULL, 'inbox', 300, TRUE, '2026-01-01', '2026-01-01'),
            ('rule-volume', '100001', 'item-1', 'user-a', 'volume_spike', 200,
             NULL, 'inbox', 300, TRUE, '2026-01-01', '2026-01-01');
        "#,
    ))
    .execute(&pool)
    .await
    .expect("seed alert graph");

    let first = evaluate_once(&pool).await.expect("first evaluation");
    assert_eq!(first.evaluated, 5);
    assert_eq!(first.triggered, 2);
    assert_eq!(first.unsupported, 1);
    let events = sqlx::query(
        "SELECT id, rule_type, status, observed_price_minor, observed_change_bps FROM stock_alert_event ORDER BY rule_type",
    )
    .fetch_all(&pool)
    .await
    .expect("list events");
    assert_eq!(events.len(), 2);
    assert!(events
        .iter()
        .all(|row| row.get::<String, _>("status") == "pending"));
    let price_event = events
        .iter()
        .find(|row| row.get::<String, _>("rule_type") == "price_above")
        .expect("price event");
    assert_eq!(
        price_event.get::<Option<String>, _>("observed_price_minor"),
        Some("1234".to_owned())
    );
    let change_event = events
        .iter()
        .find(|row| row.get::<String, _>("rule_type") == "change_above")
        .expect("change event");
    assert_eq!(
        change_event.get::<Option<i32>, _>("observed_change_bps"),
        Some(123)
    );
    let last_triggered = sqlx::query_scalar::<_, Option<String>>(
        "SELECT last_triggered_at FROM stock_alert_rule WHERE id = 'rule-price-up'",
    )
    .fetch_one(&pool)
    .await
    .expect("last triggered");
    assert!(last_triggered.is_some());

    let delivery = deliver_once(&pool).await.expect("first delivery");
    assert_eq!(delivery.delivered, 2);
    assert_eq!(delivery.retried, 0);
    let delivered =
        sqlx::query("SELECT status, delivered_at FROM stock_alert_event ORDER BY rule_type")
            .fetch_all(&pool)
            .await
            .expect("delivered events");
    assert!(delivered
        .iter()
        .all(|row| row.get::<String, _>("status") == "delivered"
            && row.get::<Option<String>, _>("delivered_at").is_some()));
    let second_delivery = deliver_once(&pool).await.expect("second delivery");
    assert_eq!(second_delivery.delivered, 0);

    let second = evaluate_once(&pool).await.expect("second evaluation");
    assert_eq!(second.triggered, 0);
    assert_eq!(second.skipped_cooldown, 2);
    assert_eq!(second.unsupported, 1);
    let event_count = sqlx::query_scalar::<_, i64>("SELECT count(*) FROM stock_alert_event")
        .fetch_one(&pool)
        .await
        .expect("count events");
    assert_eq!(event_count, 2);

    drop(pool);
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "DROP SCHEMA IF EXISTS {schema} CASCADE"
    )))
    .execute(&admin)
    .await
    .expect("drop schema");
}

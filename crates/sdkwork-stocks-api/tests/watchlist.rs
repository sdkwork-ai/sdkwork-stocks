//! Watchlist isolation regression for the stocks store and subject guard.
//!
//! Requires `SDKWORK_DATABASE_TEST_POSTGRES_URL`; skips cleanly when unset.

use axum::http::HeaderMap;
use sdkwork_iam_web_adapter::IamWebRequestContextResolver;
use sdkwork_stocks_api::store::StocksStore;
use sdkwork_stocks_api::subject::subject_from_headers;
use sqlx::postgres::PgPoolOptions;

fn test_database_url() -> Option<String> {
    std::env::var("SDKWORK_DATABASE_TEST_POSTGRES_URL").ok()
}

#[tokio::test]
async fn watchlists_are_owner_and_tenant_scoped() {
    let Some(url) = test_database_url() else {
        return;
    };
    let schema = format!("stocks_watchlist_test_{}", std::process::id());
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
             TRUE, 'active', 'test', '2026-01-01', '2026-01-01'),
            ('instrument-2', '100001', 'company-2', 'listing-2', 'US', 'NASDAQ', 'GLOBAL_SELECT',
             'AAPL', NULL, 'common_stock', 'ordinary', 'USD', 1, '1980-12-12',
             TRUE, 'active', 'test', '2026-01-01', '2026-01-01');
        "#,
    ))
    .execute(&pool)
    .await
    .expect("seed instruments");

    let store = StocksStore::new(pool.clone());
    let created = store
        .create_watchlist(
            "100001",
            "user-a",
            "watchlist-a",
            "核心持仓",
            None,
            "2026-11-25T00:00:00Z",
        )
        .await
        .expect("create watchlist")
        .expect("watchlist exists");
    assert_eq!(created["isDefault"], true);
    assert_eq!(created["itemCount"], 0);
    assert!(store
        .create_watchlist(
            "100001",
            "user-a",
            "watchlist-a2",
            "核心持仓",
            None,
            "2026-11-25T00:00:00Z"
        )
        .await
        .expect("duplicate name")
        .is_none());

    let second = store
        .create_watchlist(
            "100001",
            "user-a",
            "watchlist-b",
            "观察池",
            Some("观察"),
            "2026-11-25T00:00:00Z",
        )
        .await
        .expect("create second watchlist")
        .expect("second exists");
    assert_eq!(second["isDefault"], false);
    assert_eq!(
        store
            .list_watchlists("100001", "user-a")
            .await
            .expect("list user-a")
            .len(),
        2
    );
    assert!(store
        .list_watchlists("100001", "user-b")
        .await
        .expect("list user-b")
        .is_empty());

    let added = store
        .add_watchlist_item(
            "100001",
            "user-a",
            "watchlist-a",
            "watchlist-item-1",
            "instrument-1",
            Some("茅台仓位"),
            "2026-11-25T00:00:00Z",
        )
        .await
        .expect("add item")
        .expect("item exists");
    assert_eq!(added["ticker"], "600001");
    assert_eq!(
        store
            .list_watchlists("100001", "user-a")
            .await
            .expect("list after add")
            .iter()
            .find(|row| row["id"] == "watchlist-a")
            .expect("watchlist")["itemCount"],
        1
    );
    assert_eq!(
        store
            .list_watchlist_items("100001", "user-a", "watchlist-a", None)
            .await
            .expect("list items")
            .expect("owned")
            .len(),
        1
    );
    assert!(store
        .list_watchlist_items("100001", "user-b", "watchlist-a", None)
        .await
        .expect("cross-user list")
        .is_none());
    assert!(store
        .add_watchlist_item(
            "100001",
            "user-b",
            "watchlist-a",
            "watchlist-item-2",
            "instrument-2",
            None,
            "2026-11-25T00:00:00Z",
        )
        .await
        .expect("cross-user add")
        .is_none());
    assert!(!store
        .remove_watchlist_item(
            "100001",
            "user-b",
            "watchlist-a",
            "instrument-1",
            "2026-11-25T00:00:00Z",
        )
        .await
        .expect("cross-user remove"));

    let rule = store
        .create_alert_rule(
            "100001",
            "user-a",
            "alert-rule-1",
            "watchlist-item-1",
            "price_above",
            None,
            Some("150000"),
            "inbox",
            300,
            "2026-11-25T00:00:00Z",
        )
        .await
        .expect("create alert rule")
        .expect("alert rule exists");
    assert_eq!(rule["ruleType"], "price_above");
    assert_eq!(rule["thresholdMinor"], "150000");
    assert_eq!(rule["enabled"], true);
    let rules = store
        .list_alert_rules("100001", "user-a")
        .await
        .expect("list alert rules");
    assert_eq!(rules.len(), 1);
    assert_eq!(rules[0]["ticker"], "600001");
    assert!(store
        .list_alert_rules("100001", "user-b")
        .await
        .expect("cross-user alerts")
        .is_empty());
    assert!(store
        .update_alert_rule(
            "100001",
            "user-b",
            "alert-rule-1",
            Some(false),
            None,
            None,
            Some(600),
            "2026-11-25T00:00:00Z",
        )
        .await
        .expect("cross-user update")
        .is_none());
    let updated = store
        .update_alert_rule(
            "100001",
            "user-a",
            "alert-rule-1",
            Some(false),
            None,
            None,
            Some(600),
            "2026-11-25T00:00:00Z",
        )
        .await
        .expect("update alert rule")
        .expect("owned alert rule");
    assert_eq!(updated["enabled"], false);
    assert_eq!(updated["cooldownSeconds"], 600);
    sqlx::raw_sql(sqlx::AssertSqlSafe(
        r#"
        INSERT INTO stock_alert_event
            (id, tenant_id, rule_id, owner_user_id, instrument_id, rule_type,
             threshold_minor, observed_price_minor, message, channel, status,
             trigger_key, triggered_at, created_at, updated_at)
        VALUES
            ('event-1', '100001', 'alert-rule-1', 'user-a', 'instrument-1', 'price_above',
             '150000', '151000', '600001 price_above threshold=150000 observed=151000',
             'inbox', 'pending', 'price_above:2026-11-25', '2026-11-25T03:00:00Z',
             '2026-11-25T03:00:00Z', '2026-11-25T03:00:00Z');
        "#,
    ))
    .execute(store.pool())
    .await
    .expect("seed alert event");
    let events = store
        .list_alert_events("100001", "user-a", Some("pending"), 50)
        .await
        .expect("list alert events");
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["instrumentId"], "instrument-1");
    assert_eq!(events[0]["observedPriceMinor"], "151000");
    assert!(store
        .list_alert_events("100001", "user-b", Some("pending"), 50)
        .await
        .expect("cross-user events")
        .is_empty());
    assert!(store
        .list_alert_events("100001", "user-a", Some("delivered"), 50)
        .await
        .expect("filtered events")
        .is_empty());

    assert!(!store
        .delete_alert_rule("100001", "user-b", "alert-rule-1")
        .await
        .expect("cross-user delete"));
    assert!(store
        .delete_alert_rule("100001", "user-a", "alert-rule-1")
        .await
        .expect("delete own alert rule"));
    assert!(store
        .list_alert_rules("100001", "user-a")
        .await
        .expect("list after delete")
        .is_empty());

    assert!(store
        .remove_watchlist_item(
            "100001",
            "user-a",
            "watchlist-a",
            "instrument-1",
            "2026-11-25T00:00:00Z",
        )
        .await
        .expect("remove own item"));
    assert_eq!(
        store
            .list_watchlists("100001", "user-a")
            .await
            .expect("list after remove")
            .iter()
            .find(|row| row["id"] == "watchlist-a")
            .expect("watchlist")["itemCount"],
        0
    );

    drop(store);
    drop(pool);
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "DROP SCHEMA IF EXISTS {schema} CASCADE"
    )))
    .execute(&admin)
    .await
    .expect("drop schema");
}

#[tokio::test]
async fn watchlist_subject_requires_dual_token_headers() {
    let resolver = IamWebRequestContextResolver::new(None);
    let error = subject_from_headers(&HeaderMap::new(), &resolver)
        .await
        .expect_err("missing headers must fail");
    assert!(error.to_string().contains("Authorization"));
    let mut headers = HeaderMap::new();
    headers.insert("authorization", "auth".parse().unwrap());
    let error = subject_from_headers(&headers, &resolver)
        .await
        .expect_err("missing access token must fail");
    assert!(error.to_string().contains("Access-Token"));
}

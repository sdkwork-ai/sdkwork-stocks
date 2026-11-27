//! PostgreSQL regression for the public stocks read API.
//!
//! Requires `SDKWORK_DATABASE_TEST_POSTGRES_URL`; skips cleanly when unset. The
//! test applies the authoritative stocks baseline in an isolated schema, seeds
//! instruments and quotes, then exercises the real axum router.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use sdkwork_api_stocks_assembly::{build_router, StocksApiState};
use sdkwork_stocks_api::StocksStore;
use sqlx::postgres::PgPoolOptions;
use sqlx::Row;
use tower::ServiceExt;

fn test_database_url() -> Option<String> {
    std::env::var("SDKWORK_DATABASE_TEST_POSTGRES_URL").ok()
}

#[tokio::test]
async fn public_stocks_api_lists_instruments_and_quotes() {
    let Some(url) = test_database_url() else {
        return;
    };
    let schema = format!("stocks_api_test_{}", std::process::id());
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
             '600001', 'CNE000000001', 'common_stock', 'ordinary', 'CNY', 100, '2020-01-01',
             TRUE, 'active', 'test', '2026-01-01', '2026-01-01'),
            ('instrument-2', '100001', 'company-2', 'listing-2', 'US', 'NASDAQ', 'GLOBAL_SELECT',
             'AAPL', NULL, 'common_stock', 'ordinary', 'USD', 1, '1980-12-12',
             TRUE, 'active', 'test', '2026-01-01', '2026-01-01');
        INSERT INTO stock_quote_snapshot
            (id, tenant_id, instrument_id, last_price_minor, open_minor, high_minor, low_minor,
             prev_close_minor, change_minor, change_bps, volume, amount_minor,
             total_market_cap_minor, as_of, source, created_at, updated_at)
        VALUES
            ('snapshot-1', '100001', 'instrument-1', '1234', '1220', '1250', '1210', '1219',
             '15', 123, '1000000', '123400000', '900000000', '2026-11-25T03:00:00Z', 'test',
             '2026-11-25T03:00:00Z', '2026-11-25T03:00:00Z'),
            ('snapshot-2', '100001', 'instrument-2', '21000', '20800', '21100', '20700', '21500',
             '-500', -233, '2000000', '42000000', '1500000000000', '2026-11-25T03:00:00Z', 'test',
             '2026-11-25T03:00:00Z', '2026-11-25T03:00:00Z');
        INSERT INTO stock_quote_daily
            (id, tenant_id, instrument_id, trade_date, open_minor, high_minor, low_minor,
             close_minor, prev_close_minor, change_minor, change_bps, volume, amount_minor,
             is_adjusted, source, ingested_at, created_at, updated_at)
        VALUES
            ('daily-1', '100001', 'instrument-1', '2026-11-24', '1220', '1250', '1210',
             '1234', '1219', '15', 123, '1000000', '123400000', FALSE, 'test',
             '2026-11-25T03:00:00Z', '2026-11-25T03:00:00Z', '2026-11-25T03:00:00Z');
        "#,
    ))
    .execute(&pool)
    .await
    .expect("seed stocks data");

    let app = build_router(StocksApiState {
        store: StocksStore::new(pool.clone()),
        resolver: sdkwork_iam_web_adapter::IamWebRequestContextResolver::new(None),
    });
    let list = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/open/v3/api/stocks/instruments?market_code=CN_A")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .expect("list response");
    assert_eq!(list.status(), StatusCode::OK);
    let body = axum::body::to_bytes(list.into_body(), usize::MAX)
        .await
        .expect("list body");
    let payload: serde_json::Value = serde_json::from_slice(&body).expect("list json");
    assert_eq!(payload["code"], 0);
    assert_eq!(payload["data"]["items"].as_array().unwrap().len(), 1);
    assert_eq!(payload["data"]["items"][0]["ticker"], "600001");
    assert_eq!(payload["data"]["pageInfo"]["totalItems"], "1");

    let snapshot = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/open/v3/api/stocks/quotes/snapshots?instrument_ids=instrument-1")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .expect("snapshot response");
    let body = axum::body::to_bytes(snapshot.into_body(), usize::MAX)
        .await
        .expect("snapshot body");
    let payload: serde_json::Value = serde_json::from_slice(&body).expect("snapshot json");
    assert_eq!(payload["data"]["items"][0]["lastPriceMinor"], "1234");
    assert_eq!(payload["data"]["items"][0]["changeBps"], 123);

    let bars = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/open/v3/api/stocks/instruments/instrument-1/quotes/daily?page_size=10")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .expect("daily response");
    let body = axum::body::to_bytes(bars.into_body(), usize::MAX)
        .await
        .expect("daily body");
    let payload: serde_json::Value = serde_json::from_slice(&body).expect("daily json");
    assert_eq!(payload["data"]["items"][0]["tradeDate"], "2026-11-24");
    assert_eq!(payload["data"]["items"][0]["closeMinor"], "1234");

    let alert_events_without_auth = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/app/v3/api/stocks/alerts/events")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .expect("alert events route");
    // Static /alerts/events must win over /alerts/{ruleId}; the auth guard runs
    // before the handler, so a missing dual-token pair yields 401 rather than 405.
    assert_eq!(alert_events_without_auth.status(), StatusCode::UNAUTHORIZED);

    let missing = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/open/v3/api/stocks/instruments/missing")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .expect("missing response");
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);

    // Cross-market leaderboard: market cap descending puts the larger company
    // first and stamps an explicit rank.
    let caps = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/open/v3/api/stocks/rankings?metric=market_cap&order=desc")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .expect("market cap ranking");
    assert_eq!(caps.status(), StatusCode::OK);
    let body = axum::body::to_bytes(caps.into_body(), usize::MAX)
        .await
        .expect("ranking body");
    let payload: serde_json::Value = serde_json::from_slice(&body).expect("ranking json");
    assert_eq!(payload["code"], 0);
    let rows = payload["data"]["items"].as_array().expect("ranking items");
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["ticker"], "AAPL", "largest market cap ranks first");
    assert_eq!(rows[0]["rank"], 1);
    assert_eq!(rows[1]["ticker"], "600001");
    assert_eq!(rows[1]["rank"], 2);
    assert_eq!(payload["data"]["pageInfo"]["totalItems"], "2");

    // Ascending change is the top-losers board, and the market filter narrows it.
    let losers = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/open/v3/api/stocks/rankings?metric=change&order=asc&market_code=US")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .expect("change ranking");
    let body = axum::body::to_bytes(losers.into_body(), usize::MAX)
        .await
        .expect("change body");
    let payload: serde_json::Value = serde_json::from_slice(&body).expect("change json");
    let rows = payload["data"]["items"].as_array().expect("change items");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["ticker"], "AAPL");
    assert_eq!(rows[0]["changeBps"], -233);

    // An unsupported metric is rejected before any SQL is built, rather than
    // silently falling back to a default board.
    let rejected = app
        .oneshot(
            Request::builder()
                .uri("/open/v3/api/stocks/rankings?metric=drop_table")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .expect("invalid metric response");
    assert_eq!(rejected.status(), StatusCode::BAD_REQUEST);

    let count = sqlx::query("SELECT count(*) AS n FROM stock_instrument")
        .fetch_one(&pool)
        .await
        .expect("count instruments")
        .get::<i64, _>("n");
    assert_eq!(count, 2);
    drop(pool);
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "DROP SCHEMA IF EXISTS {schema} CASCADE"
    )))
    .execute(&admin)
    .await
    .expect("drop schema");
}

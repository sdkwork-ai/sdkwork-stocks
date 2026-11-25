use serde_json::Value;
use sqlx::postgres::PgPool;
use sqlx::Row;

/// Read-only market-data store over the `stock_*` tables.
///
/// Responses are assembled by PostgreSQL as JSONB so the HTTP layer stays thin
/// and the query plan is explicit. The module owns no cross-database foreign
/// keys; `company_id` / `listing_id` are stable logical references.
#[derive(Clone)]
pub struct StocksStore {
    pool: PgPool,
}

impl StocksStore {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    pub async fn list_instruments(
        &self,
        tenant_id: &str,
        market_code: Option<&str>,
        q: Option<&str>,
        page: i64,
        page_size: i64,
    ) -> Result<(Vec<Value>, i64), sqlx::Error> {
        let offset = (page.max(1) - 1) * page_size;
        let rows = sqlx::query(
            r#"
            SELECT jsonb_build_object(
                'id', id,
                'tenantId', tenant_id,
                'companyId', company_id,
                'listingId', listing_id,
                'marketCode', market_code,
                'exchangeCode', exchange_code,
                'boardCode', board_code,
                'ticker', ticker,
                'isin', isin,
                'securityType', security_type,
                'shareClass', share_class,
                'currencyCode', currency_code,
                'lotSize', lot_size,
                'listedAt', listed_at,
                'delistedAt', delisted_at,
                'isTradable', is_tradable,
                'status', status
            ) AS item,
            count(*) OVER() AS total
            FROM stock_instrument
            WHERE tenant_id = $1
              AND ($2::text IS NULL OR market_code = $2)
              AND ($3::text IS NULL OR ticker ILIKE '%' || $3 || '%' OR isin ILIKE '%' || $3 || '%')
            ORDER BY market_code, ticker
            LIMIT $4 OFFSET $5
            "#,
        )
        .bind(tenant_id)
        .bind(market_code)
        .bind(q)
        .bind(page_size)
        .bind(offset)
        .fetch_all(&self.pool)
        .await?;
        let total = rows
            .first()
            .map(|row| row.get::<i64, _>("total"))
            .unwrap_or(0);
        let items = rows.iter().map(|row| row.get::<Value, _>("item")).collect();
        Ok((items, total))
    }

    pub async fn retrieve_instrument(
        &self,
        tenant_id: &str,
        instrument_id: &str,
    ) -> Result<Option<Value>, sqlx::Error> {
        sqlx::query_scalar::<_, Value>(
            r#"
            SELECT jsonb_build_object(
                'id', id,
                'tenantId', tenant_id,
                'companyId', company_id,
                'listingId', listing_id,
                'marketCode', market_code,
                'exchangeCode', exchange_code,
                'boardCode', board_code,
                'ticker', ticker,
                'isin', isin,
                'securityType', security_type,
                'shareClass', share_class,
                'currencyCode', currency_code,
                'lotSize', lot_size,
                'priceTickMinor', price_tick_minor,
                'listedAt', listed_at,
                'delistedAt', delisted_at,
                'isTradable', is_tradable,
                'status', status,
                'source', source
            )
            FROM stock_instrument
            WHERE tenant_id = $1 AND id = $2
            "#,
        )
        .bind(tenant_id)
        .bind(instrument_id)
        .fetch_optional(&self.pool)
        .await
    }

    pub async fn list_snapshots(
        &self,
        tenant_id: &str,
        instrument_ids: &[String],
    ) -> Result<Vec<Value>, sqlx::Error> {
        if instrument_ids.is_empty() {
            return Ok(Vec::new());
        }
        sqlx::query_scalar::<_, Value>(
            r#"
            SELECT jsonb_build_object(
                'instrumentId', instrument_id,
                'lastPriceMinor', last_price_minor,
                'openMinor', open_minor,
                'highMinor', high_minor,
                'lowMinor', low_minor,
                'prevCloseMinor', prev_close_minor,
                'changeMinor', change_minor,
                'changeBps', change_bps,
                'amplitudeBps', amplitude_bps,
                'volume', volume,
                'amountMinor', amount_minor,
                'turnoverBps', turnover_bps,
                'totalMarketCapMinor', total_market_cap_minor,
                'floatMarketCapMinor', float_market_cap_minor,
                'peTtmBps', pe_ttm_bps,
                'pbBps', pb_bps,
                'dividendYieldBps', dividend_yield_bps,
                'week52HighMinor', week52_high_minor,
                'week52LowMinor', week52_low_minor,
                'asOf', as_of,
                'source', source
            )
            FROM stock_quote_snapshot
            WHERE tenant_id = $1 AND instrument_id = ANY($2)
            ORDER BY instrument_id
            "#,
        )
        .bind(tenant_id)
        .bind(instrument_ids)
        .fetch_all(&self.pool)
        .await
    }

    pub async fn list_daily_bars(
        &self,
        tenant_id: &str,
        instrument_id: &str,
        from: Option<&str>,
        to: Option<&str>,
        limit: i64,
    ) -> Result<Vec<Value>, sqlx::Error> {
        sqlx::query_scalar::<_, Value>(
            r#"
            SELECT jsonb_build_object(
                'instrumentId', instrument_id,
                'tradeDate', trade_date,
                'openMinor', open_minor,
                'highMinor', high_minor,
                'lowMinor', low_minor,
                'closeMinor', close_minor,
                'prevCloseMinor', prev_close_minor,
                'changeMinor', change_minor,
                'changeBps', change_bps,
                'volume', volume,
                'amountMinor', amount_minor,
                'turnoverBps', turnover_bps,
                'vwapMinor', vwap_minor,
                'isAdjusted', is_adjusted,
                'source', source,
                'ingestedAt', ingested_at
            )
            FROM stock_quote_daily
            WHERE tenant_id = $1
              AND instrument_id = $2
              AND ($3::text IS NULL OR trade_date >= $3)
              AND ($4::text IS NULL OR trade_date <= $4)
            ORDER BY trade_date DESC
            LIMIT $5
            "#,
        )
        .bind(tenant_id)
        .bind(instrument_id)
        .bind(from)
        .bind(to)
        .bind(limit)
        .fetch_all(&self.pool)
        .await
    }
}

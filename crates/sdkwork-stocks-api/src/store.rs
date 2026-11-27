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
        locale: Option<&str>,
    ) -> Result<(Vec<Value>, i64), sqlx::Error> {
        let offset = (page.max(1) - 1) * page_size;
        // `locale` is the framework-resolved request locale (I18N_SPEC section 4).
        // A quote list showing only a ticker is unusable, so every instrument
        // carries the company display name; the name resolves from
        // `stock_instrument_translation` with the zh-CN projection as fallback.
        let requested_locale = locale.map(str::trim).filter(|v| !v.is_empty()).unwrap_or("");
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
                'name', COALESCE(
                    (
                        SELECT t.value FROM stock_instrument_translation t
                        WHERE t.tenant_id = stock_instrument.tenant_id
                          AND t.instrument_id = stock_instrument.id
                          AND t.locale = NULLIF($6, '')
                          AND t.field_name = 'name'
                          AND t.status = 'active'
                    ),
                    company_name
                ),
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
              AND (
                    $3::text IS NULL
                    OR ticker ILIKE '%' || $3 || '%'
                    OR isin ILIKE '%' || $3 || '%'
                    -- Searching by company name is the primary way a user finds
                    -- a stock, so the query matches both the projection and the
                    -- requested-locale translation.
                    OR company_name ILIKE '%' || $3 || '%'
                    OR EXISTS (
                        SELECT 1 FROM stock_instrument_translation t
                        WHERE t.tenant_id = stock_instrument.tenant_id
                          AND t.instrument_id = stock_instrument.id
                          AND t.field_name = 'name'
                          AND t.status = 'active'
                          AND t.value ILIKE '%' || $3 || '%'
                    )
                  )
            ORDER BY market_code, ticker
            LIMIT $4 OFFSET $5
            "#,
        )
        .bind(tenant_id)
        .bind(market_code)
        .bind(q)
        .bind(page_size)
        .bind(offset)
        .bind(requested_locale)
        .fetch_all(&self.pool)
        .await?;
        let total = rows
            .first()
            .map(|row| row.get::<i64, _>("total"))
            .unwrap_or(0);
        let items = rows.iter().map(|row| row.get::<Value, _>("item")).collect();
        Ok((items, total))
    }

    /// Cross-market leaderboard: the top movers, market caps or traded value
    /// across every market at once.
    ///
    /// `order_expression` and `presence_expression` are chosen by the caller from
    /// [`crate::ranking::RankingMetric`] — never from request text — so neither the
    /// `ORDER BY` nor the null filter can be injected. The metric columns are
    /// stored as decimal strings because money is exact minor units; ordering casts
    /// them to `numeric`, which is exact where a float would round two different
    /// market caps to the same key.
    ///
    /// An instrument without a quote snapshot, or without the ranked field, is
    /// excluded rather than ranked at zero: a zero would claim the stock did not
    /// move, which is not what "no data" means.
    pub async fn list_rankings(
        &self,
        tenant_id: &str,
        market_code: Option<&str>,
        order_expression: &str,
        presence_expression: &str,
        page: i64,
        page_size: i64,
        locale: Option<&str>,
    ) -> Result<(Vec<Value>, i64), sqlx::Error> {
        let offset = (page.max(1) - 1) * page_size;
        let requested_locale = locale.map(str::trim).filter(|v| !v.is_empty()).unwrap_or("");
        let sql = format!(
            r#"
            SELECT jsonb_build_object(
                'rank', row_number() OVER (ORDER BY {order_expression}),
                'instrumentId', si.id,
                'companyId', si.company_id,
                'marketCode', si.market_code,
                'exchangeCode', si.exchange_code,
                'boardCode', si.board_code,
                'ticker', si.ticker,
                'name', COALESCE(
                    (
                        SELECT t.value FROM stock_instrument_translation t
                        WHERE t.tenant_id = si.tenant_id
                          AND t.instrument_id = si.id
                          AND t.locale = NULLIF($5, '')
                          AND t.field_name = 'name'
                          AND t.status = 'active'
                    ),
                    si.company_name
                ),
                'currencyCode', si.currency_code,
                'lastPriceMinor', s.last_price_minor,
                'changeMinor', s.change_minor,
                'changeBps', s.change_bps,
                'totalMarketCapMinor', s.total_market_cap_minor,
                'amountMinor', s.amount_minor,
                'volume', s.volume,
                'asOf', s.as_of
            ) AS item,
            count(*) OVER() AS total
            FROM stock_quote_snapshot s
            JOIN stock_instrument si
              ON si.tenant_id = s.tenant_id AND si.id = s.instrument_id
            WHERE s.tenant_id = $1
              AND si.status = 'active'
              AND si.is_tradable = TRUE
              AND ($2::text IS NULL OR si.market_code = $2)
              AND {presence_expression} IS NOT NULL
            ORDER BY {order_expression}
            LIMIT $3 OFFSET $4
            "#,
            order_expression = order_expression,
            presence_expression = presence_expression
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(tenant_id)
            .bind(market_code)
            .bind(page_size)
            .bind(offset)
            .bind(requested_locale)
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
        locale: Option<&str>,
    ) -> Result<Option<Value>, sqlx::Error> {
        let requested_locale = locale.map(str::trim).filter(|v| !v.is_empty()).unwrap_or("");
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
                'name', COALESCE(
                    (
                        SELECT t.value FROM stock_instrument_translation t
                        WHERE t.tenant_id = stock_instrument.tenant_id
                          AND t.instrument_id = stock_instrument.id
                          AND t.locale = NULLIF($3, '')
                          AND t.field_name = 'name'
                          AND t.status = 'active'
                    ),
                    company_name
                ),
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
        .bind(requested_locale)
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

    pub async fn list_watchlists(
        &self,
        tenant_id: &str,
        owner_user_id: &str,
    ) -> Result<Vec<Value>, sqlx::Error> {
        sqlx::query_scalar::<_, Value>(
            r#"
            SELECT jsonb_build_object(
                'id', id,
                'name', name,
                'description', description,
                'isDefault', is_default,
                'visibility', visibility,
                'itemCount', item_count,
                'createdAt', created_at,
                'updatedAt', updated_at
            )
            FROM stock_watchlist
            WHERE tenant_id = $1 AND owner_user_id = $2
            ORDER BY is_default DESC, sort_order, created_at
            "#,
        )
        .bind(tenant_id)
        .bind(owner_user_id)
        .fetch_all(&self.pool)
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn create_watchlist(
        &self,
        tenant_id: &str,
        owner_user_id: &str,
        watchlist_id: &str,
        name: &str,
        description: Option<&str>,
        now: &str,
    ) -> Result<Option<Value>, sqlx::Error> {
        sqlx::query_scalar::<_, Value>(
            r#"
            INSERT INTO stock_watchlist
                (id, tenant_id, owner_user_id, name, description, is_default, visibility,
                 sort_order, item_count, created_at, updated_at)
            VALUES
                ($1, $2, $3, $4, $5,
                 NOT EXISTS (SELECT 1 FROM stock_watchlist WHERE tenant_id = $2 AND owner_user_id = $3),
                 'private', 0, 0, $6, $6)
            ON CONFLICT (tenant_id, owner_user_id, name) DO NOTHING
            RETURNING jsonb_build_object(
                'id', id,
                'name', name,
                'description', description,
                'isDefault', is_default,
                'visibility', visibility,
                'itemCount', item_count,
                'createdAt', created_at,
                'updatedAt', updated_at
            )
            "#,
        )
        .bind(watchlist_id)
        .bind(tenant_id)
        .bind(owner_user_id)
        .bind(name)
        .bind(description)
        .bind(now)
        .fetch_optional(&self.pool)
        .await
    }

    pub async fn list_watchlist_items(
        &self,
        tenant_id: &str,
        owner_user_id: &str,
        watchlist_id: &str,
        locale: Option<&str>,
    ) -> Result<Option<Vec<Value>>, sqlx::Error> {
        let requested_locale = locale.map(str::trim).filter(|v| !v.is_empty()).unwrap_or("");
        let items = sqlx::query_scalar::<_, Value>(
            r#"
            SELECT jsonb_build_object(
                'id', wi.id,
                'instrumentId', wi.instrument_id,
                'ticker', si.ticker,
                'name', COALESCE(
                    (
                        SELECT t.value FROM stock_instrument_translation t
                        WHERE t.tenant_id = si.tenant_id
                          AND t.instrument_id = si.id
                          AND t.locale = NULLIF($4, '')
                          AND t.field_name = 'name'
                          AND t.status = 'active'
                    ),
                    si.company_name
                ),
                'marketCode', si.market_code,
                'securityType', si.security_type,
                'note', wi.note,
                'alertEnabled', wi.alert_enabled,
                'sortOrder', wi.sort_order,
                'addedAt', wi.added_at
            )
            FROM stock_watchlist_item wi
            JOIN stock_watchlist w
              ON w.tenant_id = wi.tenant_id AND w.id = wi.watchlist_id
            JOIN stock_instrument si
              ON si.tenant_id = wi.tenant_id AND si.id = wi.instrument_id
            WHERE w.tenant_id = $1 AND w.owner_user_id = $2 AND w.id = $3
            ORDER BY wi.sort_order, wi.added_at, wi.id
            "#,
        )
        .bind(tenant_id)
        .bind(owner_user_id)
        .bind(watchlist_id)
        .bind(requested_locale)
        .fetch_all(&self.pool)
        .await?;
        let owned = sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM stock_watchlist WHERE tenant_id = $1 AND owner_user_id = $2 AND id = $3)",
        )
        .bind(tenant_id)
        .bind(owner_user_id)
        .bind(watchlist_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(if owned { Some(items) } else { None })
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn add_watchlist_item(
        &self,
        tenant_id: &str,
        owner_user_id: &str,
        watchlist_id: &str,
        item_id: &str,
        instrument_id: &str,
        note: Option<&str>,
        now: &str,
    ) -> Result<Option<Value>, sqlx::Error> {
        let inserted = sqlx::query_scalar::<_, Value>(
            r#"
            WITH inserted AS (
                INSERT INTO stock_watchlist_item
                    (id, tenant_id, watchlist_id, instrument_id, sort_order, note,
                     alert_enabled, added_at, created_at, updated_at)
                SELECT $1, w.tenant_id, w.id, si.id,
                       COALESCE((SELECT max(sort_order) + 1 FROM stock_watchlist_item
                                 WHERE tenant_id = w.tenant_id AND watchlist_id = w.id), 0),
                       $2, FALSE, $3, $3, $3
                FROM stock_watchlist w
                JOIN stock_instrument si
                  ON si.tenant_id = w.tenant_id AND si.id = $4
                WHERE w.tenant_id = $5 AND w.owner_user_id = $6 AND w.id = $7
                ON CONFLICT (tenant_id, watchlist_id, instrument_id) DO UPDATE SET
                    note = COALESCE(EXCLUDED.note, stock_watchlist_item.note),
                    updated_at = EXCLUDED.updated_at
                RETURNING *
            )
            SELECT jsonb_build_object(
                'id', i.id,
                'instrumentId', i.instrument_id,
                'ticker', si.ticker,
                'marketCode', si.market_code,
                'note', i.note,
                'alertEnabled', i.alert_enabled,
                'sortOrder', i.sort_order,
                'addedAt', i.added_at
            )
            FROM inserted i
            JOIN stock_instrument si
              ON si.tenant_id = i.tenant_id AND si.id = i.instrument_id
            "#,
        )
        .bind(item_id)
        .bind(note)
        .bind(now)
        .bind(instrument_id)
        .bind(tenant_id)
        .bind(owner_user_id)
        .bind(watchlist_id)
        .fetch_optional(&self.pool)
        .await?;
        if inserted.is_some() {
            self.refresh_watchlist_count(tenant_id, watchlist_id, now)
                .await?;
        }
        Ok(inserted)
    }

    pub async fn remove_watchlist_item(
        &self,
        tenant_id: &str,
        owner_user_id: &str,
        watchlist_id: &str,
        instrument_id: &str,
        now: &str,
    ) -> Result<bool, sqlx::Error> {
        let deleted = sqlx::query(
            r#"
            DELETE FROM stock_watchlist_item wi
            USING stock_watchlist w
            WHERE wi.tenant_id = w.tenant_id
              AND wi.watchlist_id = w.id
              AND w.tenant_id = $1
              AND w.owner_user_id = $2
              AND w.id = $3
              AND wi.instrument_id = $4
            "#,
        )
        .bind(tenant_id)
        .bind(owner_user_id)
        .bind(watchlist_id)
        .bind(instrument_id)
        .execute(&self.pool)
        .await?
        .rows_affected()
            > 0;
        if deleted {
            self.refresh_watchlist_count(tenant_id, watchlist_id, now)
                .await?;
        }
        Ok(deleted)
    }

    async fn refresh_watchlist_count(
        &self,
        tenant_id: &str,
        watchlist_id: &str,
        now: &str,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            r#"
            UPDATE stock_watchlist w
            SET item_count = (SELECT count(*) FROM stock_watchlist_item wi
                              WHERE wi.tenant_id = w.tenant_id AND wi.watchlist_id = w.id),
                updated_at = $3
            WHERE w.tenant_id = $1 AND w.id = $2
            "#,
        )
        .bind(tenant_id)
        .bind(watchlist_id)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn list_alert_rules(
        &self,
        tenant_id: &str,
        owner_user_id: &str,
    ) -> Result<Vec<Value>, sqlx::Error> {
        sqlx::query_scalar::<_, Value>(
            r#"
            SELECT jsonb_build_object(
                'id', ar.id,
                'watchlistItemId', ar.watchlist_item_id,
                'instrumentId', wi.instrument_id,
                'ticker', si.ticker,
                'marketCode', si.market_code,
                'ruleType', ar.rule_type,
                'thresholdBps', ar.threshold_bps,
                'thresholdMinor', ar.threshold_minor,
                'channel', ar.channel,
                'cooldownSeconds', ar.cooldown_seconds,
                'enabled', ar.enabled,
                'lastTriggeredAt', ar.last_triggered_at,
                'createdAt', ar.created_at,
                'updatedAt', ar.updated_at
            )
            FROM stock_alert_rule ar
            JOIN stock_watchlist_item wi
              ON wi.tenant_id = ar.tenant_id AND wi.id = ar.watchlist_item_id
            JOIN stock_watchlist w
              ON w.tenant_id = wi.tenant_id AND w.id = wi.watchlist_id
            JOIN stock_instrument si
              ON si.tenant_id = wi.tenant_id AND si.id = wi.instrument_id
            WHERE ar.tenant_id = $1 AND w.owner_user_id = $2
            ORDER BY ar.enabled DESC, ar.created_at DESC
            "#,
        )
        .bind(tenant_id)
        .bind(owner_user_id)
        .fetch_all(&self.pool)
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn create_alert_rule(
        &self,
        tenant_id: &str,
        owner_user_id: &str,
        rule_id: &str,
        watchlist_item_id: &str,
        rule_type: &str,
        threshold_bps: Option<i32>,
        threshold_minor: Option<&str>,
        channel: &str,
        cooldown_seconds: i32,
        now: &str,
    ) -> Result<Option<Value>, sqlx::Error> {
        sqlx::query_scalar::<_, Value>(
            r#"
            WITH inserted AS (
                INSERT INTO stock_alert_rule
                    (id, tenant_id, watchlist_item_id, owner_user_id, rule_type,
                     threshold_bps, threshold_minor, channel, cooldown_seconds,
                     enabled, created_at, updated_at)
                SELECT $1, w.tenant_id, wi.id, $2, $3, $4, $5, $6, $7, TRUE, $8, $8
                FROM stock_watchlist_item wi
                JOIN stock_watchlist w
                  ON w.tenant_id = wi.tenant_id AND w.id = wi.watchlist_id
                WHERE wi.id = $9 AND w.owner_user_id = $2 AND w.tenant_id = $10
                RETURNING *
            )
            SELECT jsonb_build_object(
                'id', i.id,
                'watchlistItemId', i.watchlist_item_id,
                'ruleType', i.rule_type,
                'thresholdBps', i.threshold_bps,
                'thresholdMinor', i.threshold_minor,
                'channel', i.channel,
                'cooldownSeconds', i.cooldown_seconds,
                'enabled', i.enabled,
                'lastTriggeredAt', i.last_triggered_at,
                'createdAt', i.created_at,
                'updatedAt', i.updated_at
            )
            FROM inserted i
            "#,
        )
        .bind(rule_id)
        .bind(owner_user_id)
        .bind(rule_type)
        .bind(threshold_bps)
        .bind(threshold_minor)
        .bind(channel)
        .bind(cooldown_seconds)
        .bind(now)
        .bind(watchlist_item_id)
        .bind(tenant_id)
        .fetch_optional(&self.pool)
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn update_alert_rule(
        &self,
        tenant_id: &str,
        owner_user_id: &str,
        rule_id: &str,
        enabled: Option<bool>,
        threshold_bps: Option<i32>,
        threshold_minor: Option<&str>,
        cooldown_seconds: Option<i32>,
        now: &str,
    ) -> Result<Option<Value>, sqlx::Error> {
        sqlx::query_scalar::<_, Value>(
            r#"
            WITH updated AS (
                UPDATE stock_alert_rule ar
                SET enabled = COALESCE($3, ar.enabled),
                    threshold_bps = COALESCE($4, ar.threshold_bps),
                    threshold_minor = COALESCE($5, ar.threshold_minor),
                    cooldown_seconds = COALESCE($6, ar.cooldown_seconds),
                    updated_at = $7
                FROM stock_watchlist_item wi
                JOIN stock_watchlist w
                  ON w.tenant_id = wi.tenant_id AND w.id = wi.watchlist_id
                WHERE ar.tenant_id = $1
                  AND ar.id = $2
                  AND wi.tenant_id = ar.tenant_id
                  AND wi.id = ar.watchlist_item_id
                  AND w.owner_user_id = $8
                RETURNING ar.*
            )
            SELECT jsonb_build_object(
                'id', u.id,
                'watchlistItemId', u.watchlist_item_id,
                'ruleType', u.rule_type,
                'thresholdBps', u.threshold_bps,
                'thresholdMinor', u.threshold_minor,
                'channel', u.channel,
                'cooldownSeconds', u.cooldown_seconds,
                'enabled', u.enabled,
                'lastTriggeredAt', u.last_triggered_at,
                'createdAt', u.created_at,
                'updatedAt', u.updated_at
            )
            FROM updated u
            "#,
        )
        .bind(tenant_id)
        .bind(rule_id)
        .bind(enabled)
        .bind(threshold_bps)
        .bind(threshold_minor)
        .bind(cooldown_seconds)
        .bind(now)
        .bind(owner_user_id)
        .fetch_optional(&self.pool)
        .await
    }

    pub async fn delete_alert_rule(
        &self,
        tenant_id: &str,
        owner_user_id: &str,
        rule_id: &str,
    ) -> Result<bool, sqlx::Error> {
        let affected = sqlx::query(
            r#"
            DELETE FROM stock_alert_rule ar
            USING stock_watchlist_item wi, stock_watchlist w
            WHERE ar.tenant_id = $1
              AND ar.id = $2
              AND wi.tenant_id = ar.tenant_id
              AND wi.id = ar.watchlist_item_id
              AND w.tenant_id = wi.tenant_id
              AND w.id = wi.watchlist_id
              AND w.owner_user_id = $3
            "#,
        )
        .bind(tenant_id)
        .bind(rule_id)
        .bind(owner_user_id)
        .execute(&self.pool)
        .await?
        .rows_affected();
        Ok(affected > 0)
    }

    pub async fn list_alert_events(
        &self,
        tenant_id: &str,
        owner_user_id: &str,
        status: Option<&str>,
        limit: i64,
    ) -> Result<Vec<Value>, sqlx::Error> {
        sqlx::query_scalar::<_, Value>(
            r#"
            SELECT jsonb_build_object(
                'id', id,
                'ruleId', rule_id,
                'instrumentId', instrument_id,
                'ruleType', rule_type,
                'thresholdBps', threshold_bps,
                'thresholdMinor', threshold_minor,
                'observedPriceMinor', observed_price_minor,
                'observedChangeBps', observed_change_bps,
                'observedVolume', observed_volume,
                'message', message,
                'channel', channel,
                'status', status,
                'deliveryAttempts', delivery_attempts,
                'lastError', last_error,
                'triggeredAt', triggered_at,
                'deliveredAt', delivered_at
            )
            FROM stock_alert_event
            WHERE tenant_id = $1
              AND owner_user_id = $2
              AND ($3::text IS NULL OR status = $3)
            ORDER BY triggered_at DESC, id
            LIMIT $4
            "#,
        )
        .bind(tenant_id)
        .bind(owner_user_id)
        .bind(status)
        .bind(limit)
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

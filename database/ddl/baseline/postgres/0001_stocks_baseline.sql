-- SDKWork stocks authoritative persistence baseline (postgres)
-- Market-data domain: instrument master, daily bars, live snapshots, market
-- capitalisation history, corporate actions, adjustment factors, indices,
-- watchlists, alert rules, quote-source entitlements, FX rates, and ingest
-- checkpoints.
--
-- Money is stored as a decimal string in the currency minor unit (`*_minor`),
-- ratios and percentages as integer basis points (`*_bps`), quantities and
-- prices as decimal strings, and timestamps as ISO-8601 text. The company
-- module owns `company_id` / `listing_id`; this module stores those stable
-- identifiers only and never depends on company tables at the database level.

CREATE TABLE IF NOT EXISTS stock_instrument (
    id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL,
    company_id TEXT NOT NULL DEFAULT '0',
    listing_id TEXT NOT NULL DEFAULT '0',
    market_code TEXT NOT NULL,
    exchange_code TEXT NOT NULL,
    board_code TEXT,
    ticker TEXT NOT NULL,
    isin TEXT,
    -- Default-locale (zh-CN) projection of the company display name. Every other
    -- locale lives in `stock_instrument_translation`; see the i18n note below.
    company_name TEXT NOT NULL DEFAULT '',
    security_type TEXT NOT NULL DEFAULT 'common_stock',
    share_class TEXT NOT NULL DEFAULT 'ordinary',
    currency_code TEXT NOT NULL DEFAULT 'CNY',
    lot_size INTEGER NOT NULL DEFAULT 100,
    price_tick_minor TEXT,
    listed_at TEXT,
    delisted_at TEXT,
    is_tradable BOOLEAN NOT NULL DEFAULT TRUE,
    status TEXT NOT NULL DEFAULT 'active',
    source TEXT NOT NULL DEFAULT 'directory',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE (tenant_id, market_code, ticker, share_class)
);

CREATE TABLE IF NOT EXISTS stock_quote_daily (
    id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL,
    instrument_id TEXT NOT NULL,
    trade_date TEXT NOT NULL,
    open_minor TEXT NOT NULL,
    high_minor TEXT NOT NULL,
    low_minor TEXT NOT NULL,
    close_minor TEXT NOT NULL,
    prev_close_minor TEXT,
    change_minor TEXT,
    change_bps INTEGER,
    volume TEXT NOT NULL DEFAULT '0',
    amount_minor TEXT NOT NULL DEFAULT '0',
    turnover_bps INTEGER,
    vwap_minor TEXT,
    is_adjusted BOOLEAN NOT NULL DEFAULT FALSE,
    source TEXT NOT NULL,
    ingested_at TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE (tenant_id, instrument_id, trade_date)
);

CREATE TABLE IF NOT EXISTS stock_quote_snapshot (
    id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL,
    instrument_id TEXT NOT NULL,
    last_price_minor TEXT NOT NULL,
    open_minor TEXT,
    high_minor TEXT,
    low_minor TEXT,
    prev_close_minor TEXT,
    change_minor TEXT,
    change_bps INTEGER,
    amplitude_bps INTEGER,
    volume TEXT NOT NULL DEFAULT '0',
    amount_minor TEXT NOT NULL DEFAULT '0',
    turnover_bps INTEGER,
    total_market_cap_minor TEXT,
    float_market_cap_minor TEXT,
    pe_ttm_bps INTEGER,
    pb_bps INTEGER,
    dividend_yield_bps INTEGER,
    week52_high_minor TEXT,
    week52_low_minor TEXT,
    as_of TEXT NOT NULL,
    source TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE (tenant_id, instrument_id)
);

CREATE TABLE IF NOT EXISTS stock_market_cap_daily (
    id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL,
    instrument_id TEXT NOT NULL,
    trade_date TEXT NOT NULL,
    shares_total TEXT NOT NULL DEFAULT '0',
    shares_float TEXT NOT NULL DEFAULT '0',
    total_market_cap_minor TEXT NOT NULL DEFAULT '0',
    float_market_cap_minor TEXT NOT NULL DEFAULT '0',
    currency_code TEXT NOT NULL,
    source TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE (tenant_id, instrument_id, trade_date)
);

CREATE TABLE IF NOT EXISTS stock_corporate_action (
    id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL,
    instrument_id TEXT NOT NULL,
    action_type TEXT NOT NULL,
    ex_date TEXT,
    record_date TEXT,
    pay_date TEXT,
    ratio_bps INTEGER,
    cash_minor TEXT,
    currency_code TEXT,
    status TEXT NOT NULL DEFAULT 'announced',
    source TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS stock_adjustment_factor (
    id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL,
    instrument_id TEXT NOT NULL,
    trade_date TEXT NOT NULL,
    factor TEXT NOT NULL,
    source TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE (tenant_id, instrument_id, trade_date)
);

CREATE TABLE IF NOT EXISTS stock_index (
    id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL,
    market_code TEXT NOT NULL,
    index_code TEXT NOT NULL,
    name TEXT NOT NULL,
    index_type TEXT NOT NULL DEFAULT 'broad',
    publisher TEXT,
    currency_code TEXT NOT NULL DEFAULT 'CNY',
    base_date TEXT,
    base_value TEXT,
    is_tradable BOOLEAN NOT NULL DEFAULT FALSE,
    status TEXT NOT NULL DEFAULT 'active',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE (tenant_id, market_code, index_code)
);

CREATE TABLE IF NOT EXISTS stock_index_member (
    id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL,
    index_id TEXT NOT NULL,
    instrument_id TEXT NOT NULL,
    weight_bps INTEGER,
    effective_from TEXT NOT NULL,
    effective_to TEXT,
    source TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE (tenant_id, index_id, instrument_id, effective_from)
);

CREATE TABLE IF NOT EXISTS stock_watchlist (
    id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL,
    owner_user_id TEXT NOT NULL,
    name TEXT NOT NULL,
    description TEXT,
    is_default BOOLEAN NOT NULL DEFAULT FALSE,
    visibility TEXT NOT NULL DEFAULT 'private',
    sort_order INTEGER NOT NULL DEFAULT 0,
    item_count INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE (tenant_id, owner_user_id, name)
);

CREATE TABLE IF NOT EXISTS stock_watchlist_item (
    id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL,
    watchlist_id TEXT NOT NULL,
    instrument_id TEXT NOT NULL,
    sort_order INTEGER NOT NULL DEFAULT 0,
    note TEXT,
    alert_enabled BOOLEAN NOT NULL DEFAULT FALSE,
    added_at TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE (tenant_id, watchlist_id, instrument_id)
);

CREATE TABLE IF NOT EXISTS stock_alert_rule (
    id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL,
    watchlist_item_id TEXT NOT NULL,
    owner_user_id TEXT NOT NULL,
    rule_type TEXT NOT NULL,
    threshold_bps INTEGER,
    threshold_minor TEXT,
    channel TEXT NOT NULL DEFAULT 'inbox',
    cooldown_seconds INTEGER NOT NULL DEFAULT 300,
    enabled BOOLEAN NOT NULL DEFAULT TRUE,
    last_triggered_at TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS stock_alert_event (
    id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL,
    rule_id TEXT NOT NULL REFERENCES stock_alert_rule(id) ON DELETE CASCADE,
    owner_user_id TEXT NOT NULL,
    instrument_id TEXT NOT NULL,
    rule_type TEXT NOT NULL,
    threshold_bps INTEGER,
    threshold_minor TEXT,
    observed_price_minor TEXT,
    observed_change_bps INTEGER,
    observed_volume TEXT,
    message TEXT NOT NULL,
    channel TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending',
    trigger_key TEXT NOT NULL,
    triggered_at TEXT NOT NULL,
    delivered_at TEXT,
    delivery_attempts INTEGER NOT NULL DEFAULT 0,
    next_attempt_at TEXT,
    last_error TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE (tenant_id, rule_id, trigger_key)
);

CREATE INDEX IF NOT EXISTS idx_stock_alert_event_owner_time
    ON stock_alert_event (tenant_id, owner_user_id, triggered_at DESC);
CREATE INDEX IF NOT EXISTS idx_stock_alert_event_status_time
    ON stock_alert_event (tenant_id, status, triggered_at DESC);

CREATE TABLE IF NOT EXISTS stock_quote_source (
    id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL,
    provider TEXT NOT NULL,
    market_code TEXT NOT NULL,
    feed_type TEXT NOT NULL DEFAULT 'delayed',
    delay_seconds INTEGER NOT NULL DEFAULT 0,
    entitlement_tier TEXT NOT NULL DEFAULT 'public_delayed',
    license_scope TEXT NOT NULL DEFAULT 'internal',
    status TEXT NOT NULL DEFAULT 'active',
    config_json TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE (tenant_id, provider, market_code, feed_type)
);

CREATE TABLE IF NOT EXISTS stock_fx_rate (
    id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL,
    base_currency TEXT NOT NULL,
    quote_currency TEXT NOT NULL,
    rate_date TEXT NOT NULL,
    rate_decimal TEXT NOT NULL,
    source TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE (tenant_id, base_currency, quote_currency, rate_date)
);

CREATE TABLE IF NOT EXISTS stock_ingest_checkpoint (
    id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL,
    source_id TEXT NOT NULL,
    dataset TEXT NOT NULL,
    cursor TEXT,
    last_success_at TEXT,
    status TEXT NOT NULL DEFAULT 'idle',
    error_message TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE (tenant_id, source_id, dataset)
);

-- ---------------------------------------------------------------------------
-- Localized instrument display names
--
-- The stocks module owns market data only and never joins across module
-- schemas, so it cannot read `company_profile` at query time. A quote list that
-- shows a bare ticker is unusable, so the tradable instrument carries the
-- company display name as a denormalized read model, projected from the company
-- directory at seed time.
--
-- Localization follows the company domain standard
-- (sdkwork-company docs/architecture/tech/TECH-company-database-i18n.md):
-- `stock_instrument.company_name` is the default-locale (zh-CN) projection and
-- `stock_instrument_translation` holds every other locale keyed by
-- `(tenant, instrument, locale, field_name)`. Adding a language adds rows, not
-- columns.
-- ---------------------------------------------------------------------------

CREATE TABLE IF NOT EXISTS stock_instrument_translation (
    id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL,
    instrument_id TEXT NOT NULL REFERENCES stock_instrument(id) ON DELETE CASCADE,
    locale TEXT NOT NULL,
    field_name TEXT NOT NULL,
    value TEXT NOT NULL,
    source TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'active',
    version INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE (tenant_id, instrument_id, locale, field_name)
);

CREATE INDEX IF NOT EXISTS idx_stock_instrument_translation_locale
    ON stock_instrument_translation (tenant_id, locale, field_name);

CREATE INDEX IF NOT EXISTS idx_stock_instrument_company
    ON stock_instrument (tenant_id, company_id);

CREATE INDEX IF NOT EXISTS idx_stock_instrument_exchange_board
    ON stock_instrument (tenant_id, exchange_code, board_code);

CREATE INDEX IF NOT EXISTS idx_stock_instrument_tradable
    ON stock_instrument (tenant_id, is_tradable, market_code);

CREATE INDEX IF NOT EXISTS idx_stock_quote_daily_market_date
    ON stock_quote_daily (tenant_id, trade_date);

CREATE INDEX IF NOT EXISTS idx_stock_market_cap_daily_market_date
    ON stock_market_cap_daily (tenant_id, trade_date);

CREATE INDEX IF NOT EXISTS idx_stock_corporate_action_instrument
    ON stock_corporate_action (tenant_id, instrument_id, ex_date);

CREATE INDEX IF NOT EXISTS idx_stock_index_member_index
    ON stock_index_member (tenant_id, index_id, effective_from);

CREATE INDEX IF NOT EXISTS idx_stock_watchlist_owner
    ON stock_watchlist (tenant_id, owner_user_id, sort_order);

CREATE UNIQUE INDEX IF NOT EXISTS stock_watchlist_default_uidx
    ON stock_watchlist (tenant_id, owner_user_id)
    WHERE is_default;

CREATE INDEX IF NOT EXISTS idx_stock_watchlist_item_watchlist
    ON stock_watchlist_item (tenant_id, watchlist_id, sort_order);

CREATE INDEX IF NOT EXISTS idx_stock_watchlist_item_instrument
    ON stock_watchlist_item (tenant_id, instrument_id);

CREATE INDEX IF NOT EXISTS idx_stock_alert_rule_item
    ON stock_alert_rule (tenant_id, watchlist_item_id, enabled);

CREATE INDEX IF NOT EXISTS idx_stock_alert_rule_owner
    ON stock_alert_rule (tenant_id, owner_user_id, enabled);

CREATE INDEX IF NOT EXISTS idx_stock_quote_source_market
    ON stock_quote_source (tenant_id, market_code, status);

CREATE INDEX IF NOT EXISTS idx_stock_ingest_checkpoint_status
    ON stock_ingest_checkpoint (tenant_id, status, dataset);

-- Reference/FK and tenant-scope supporting indexes (DATABASE_SPEC.md section 10.1,
-- DB180; baseline parity with 0001_stocks_reference_indexes).
CREATE INDEX IF NOT EXISTS idx_stock_alert_event_rule_id
    ON stock_alert_event (rule_id);
CREATE INDEX IF NOT EXISTS idx_stock_instrument_translation_instrument_id
    ON stock_instrument_translation (instrument_id);

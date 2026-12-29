-- Quote-source registry initialization.
-- Providers declare market coverage, feed delay, entitlement tier and license
-- scope. Runtime authorization reads this table; unlicensed feeds stay disabled
-- so a commercial deployment cannot surface data it has no right to display.

INSERT INTO stock_quote_source (
    id, tenant_id, provider, market_code, feed_type, delay_seconds,
    entitlement_tier, license_scope, status, config_json, created_at, updated_at
)
VALUES
    ('stock-source-eastmoney-cn-delayed', '100001', 'eastmoney', 'CN_A', 'delayed', 900,
     'public_delayed', 'public_display', 'active', '{"notes":"free delayed A-share quotes"}',
     '2026-11-02T00:00:00Z', '2026-11-02T00:00:00Z'),
    ('stock-source-tencent-cn-delayed', '100001', 'tencent', 'CN_A', 'delayed', 900,
     'public_delayed', 'public_display', 'active', '{"notes":"free delayed A-share quotes"}',
     '2026-11-02T00:00:00Z', '2026-11-02T00:00:00Z'),
    ('stock-source-hkex-hk-delayed', '100001', 'hkex', 'HK', 'delayed', 900,
     'public_delayed', 'public_display', 'active', '{"notes":"HKEX delayed market data"}',
     '2026-11-02T00:00:00Z', '2026-11-02T00:00:00Z'),
    ('stock-source-nasdaq-us-delayed', '100001', 'nasdaq', 'US', 'delayed', 900,
     'public_delayed', 'public_display', 'active', '{"notes":"US consolidated delayed quotes"}',
     '2026-11-02T00:00:00Z', '2026-11-02T00:00:00Z'),
    ('stock-source-demo-synthetic', '100001', 'demo', 'CN_A', 'synthetic', 0,
     'internal_demo', 'internal_only', 'disabled', '{"notes":"synthetic data for local development"}',
     '2026-11-02T00:00:00Z', '2026-11-02T00:00:00Z')
ON CONFLICT (id) DO UPDATE SET
    tenant_id = EXCLUDED.tenant_id,
    provider = EXCLUDED.provider,
    market_code = EXCLUDED.market_code,
    feed_type = EXCLUDED.feed_type,
    delay_seconds = EXCLUDED.delay_seconds,
    entitlement_tier = EXCLUDED.entitlement_tier,
    license_scope = EXCLUDED.license_scope,
    status = EXCLUDED.status,
    config_json = EXCLUDED.config_json,
    updated_at = EXCLUDED.updated_at;

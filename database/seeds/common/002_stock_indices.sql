-- Benchmark index universe used by the market overview and watchlist headers.

INSERT INTO stock_index (
    id, tenant_id, market_code, index_code, name, index_type, publisher,
    currency_code, base_date, base_value, is_tradable, status, created_at, updated_at
)
VALUES
    ('stock-index-cn-000001', '100001', 'CN_A', '000001', '上证综合指数', 'broad', 'SSE', 'CNY', '1990-12-19', '100', FALSE, 'active', '2026-11-02T00:00:00Z', '2026-11-02T00:00:00Z'),
    ('stock-index-cn-399001', '100001', 'CN_A', '399001', '深证成份指数', 'broad', 'SZSE', 'CNY', '1991-04-03', '1000', FALSE, 'active', '2026-11-02T00:00:00Z', '2026-11-02T00:00:00Z'),
    ('stock-index-cn-399006', '100001', 'CN_A', '399006', '创业板指数', 'growth', 'SZSE', 'CNY', '2010-06-01', '1000', FALSE, 'active', '2026-11-02T00:00:00Z', '2026-11-02T00:00:00Z'),
    ('stock-index-cn-000688', '100001', 'CN_A', '000688', '科创50指数', 'growth', 'SSE', 'CNY', '2019-12-31', '1000', FALSE, 'active', '2026-11-02T00:00:00Z', '2026-11-02T00:00:00Z'),
    ('stock-index-cn-000300', '100001', 'CN_A', '000300', '沪深300指数', 'broad', 'CSI', 'CNY', '2004-12-31', '1000', FALSE, 'active', '2026-11-02T00:00:00Z', '2026-11-02T00:00:00Z'),
    ('stock-index-cn-000905', '100001', 'CN_A', '000905', '中证500指数', 'broad', 'CSI', 'CNY', '2004-12-31', '1000', FALSE, 'active', '2026-11-02T00:00:00Z', '2026-11-02T00:00:00Z'),
    ('stock-index-hk-hsi', '100001', 'HK', 'HSI', '恒生指数', 'broad', 'Hang Seng Indexes', 'HKD', '1964-07-31', '100', FALSE, 'active', '2026-11-02T00:00:00Z', '2026-11-02T00:00:00Z'),
    ('stock-index-hk-hscei', '100001', 'HK', 'HSCEI', '恒生中国企业指数', 'broad', 'Hang Seng Indexes', 'HKD', '1994-08-08', '1000', FALSE, 'active', '2026-11-02T00:00:00Z', '2026-11-02T00:00:00Z'),
    ('stock-index-hk-hstech', '100001', 'HK', 'HSTECH', '恒生科技指数', 'sector', 'Hang Seng Indexes', 'HKD', '2020-07-27', '3000', FALSE, 'active', '2026-11-02T00:00:00Z', '2026-11-02T00:00:00Z'),
    ('stock-index-us-ixic', '100001', 'US', 'IXIC', '纳斯达克综合指数', 'broad', 'Nasdaq', 'USD', '1971-02-05', '100', FALSE, 'active', '2026-11-02T00:00:00Z', '2026-11-02T00:00:00Z'),
    ('stock-index-us-spx', '100001', 'US', 'SPX', '标普500指数', 'broad', 'S&P Dow Jones Indices', 'USD', '1957-03-04', '10', FALSE, 'active', '2026-11-02T00:00:00Z', '2026-11-02T00:00:00Z'),
    ('stock-index-us-dji', '100001', 'US', 'DJI', '道琼斯工业平均指数', 'price_weighted', 'S&P Dow Jones Indices', 'USD', '1896-05-26', '40.94', FALSE, 'active', '2026-11-02T00:00:00Z', '2026-11-02T00:00:00Z'),
    ('stock-index-us-rut', '100001', 'US', 'RUT', '罗素2000指数', 'small_cap', 'FTSE Russell', 'USD', '1984-01-01', '1000', FALSE, 'active', '2026-11-02T00:00:00Z', '2026-11-02T00:00:00Z')
ON CONFLICT (id) DO UPDATE SET
    tenant_id = EXCLUDED.tenant_id,
    market_code = EXCLUDED.market_code,
    index_code = EXCLUDED.index_code,
    name = EXCLUDED.name,
    index_type = EXCLUDED.index_type,
    publisher = EXCLUDED.publisher,
    currency_code = EXCLUDED.currency_code,
    base_date = EXCLUDED.base_date,
    base_value = EXCLUDED.base_value,
    is_tradable = EXCLUDED.is_tradable,
    status = EXCLUDED.status,
    updated_at = EXCLUDED.updated_at;

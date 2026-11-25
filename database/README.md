# STOCKS Database Module

Canonical lifecycle assets for `sdkwork-stocks` per `DATABASE_FRAMEWORK_SPEC.md`.

- moduleId: `stocks`
- serviceCode: `STOCKS`
- databaseRole: `authoritative-server`
- engine: `postgres`
- tablePrefix: `stock_`
- contract: `contract/schema.yaml` (15 tables, materialized from the baseline)

## Initialization state

The module is in **initialization state** for greenfield deployments:

1. **Baseline** — `database/ddl/baseline/postgres/0001_stocks_baseline.sql` is the authoritative DDL snapshot (15 tables, indexes, and no cross-module foreign keys).
2. **Migrations** — `database/migrations/postgres/` is reserved for post-GA incremental changes and is intentionally empty.
3. **Seeds** — `003_stock_instruments.sql` is generated from the company listed directory; `001_stock_quote_sources.sql` and `002_stock_indices.sql` are authored. `database/seeds/seed.manifest.json` is the load order authority.
4. **Drift** — run `pnpm db:drift:check` before release.

## Domain boundary

The stocks module owns market data only. Company identity, listings, industries and tags belong
to `sdkwork-company`; this module stores `company_id` / `listing_id` as stable logical
references and never joins across module schemas.

| Table | Responsibility |
| --- | --- |
| `stock_instrument` | tradable security master (market, exchange, board, ticker, share class, lot size) |
| `stock_quote_daily` | daily OHLC, change, volume, amount |
| `stock_quote_snapshot` | latest quote and valuation snapshot used by lists and watchlists |
| `stock_market_cap_daily` | share counts and daily total/float market cap |
| `stock_corporate_action` | dividends, splits, rights, buybacks, mergers, delistings |
| `stock_adjustment_factor` | forward/backward adjustment factors |
| `stock_index` / `stock_index_member` | benchmark indices and constituents |
| `stock_watchlist` / `stock_watchlist_item` | user watchlists and their instruments |
| `stock_alert_rule` | price / change / volume alert rules |
| `stock_alert_event` | triggered alert inbox/outbox rows with threshold, observed value, dedupe key, delivery attempts/backoff/error and delivery status |
| `stock_quote_source` | provider, delay, entitlement tier, license scope |
| `stock_fx_rate` | FX rates used to normalize cross-market market caps |
| `stock_ingest_checkpoint` | per-source ingestion cursor and health |

## Conventions

- Money: decimal string in currency minor units (`*_minor`), never floating point.
- Percentages and weights: integer basis points (`*_bps`, 100 bps = 1%).
- Quantities and prices: decimal strings; `trade_date` / `listed_at` are ISO-8601 text.
- Every table is tenant-scoped (`tenant_id`) and carries `created_at` / `updated_at`.
- Live market cap is authoritative in `stock_quote_snapshot`; `company_listing.market_cap_minor`
  is only the directory snapshot taken at import time.
- Intraday minute bars are intentionally out of the initialization baseline; they arrive as a
  partitioned post-GA migration once the quote feed and retention policy are licensed.

## Commands

```bash
pnpm run db:validate
pnpm run db:quotes:worker:once
pnpm run db:quotes:worker
pnpm run db:materialize:contract
pnpm run db:seed:instruments:check
pnpm run db:quotes:check          # fixture mapping, no network
pnpm run db:quotes:snapshot      # fetch Eastmoney quotes -> .cache/stock-quotes.sql
pnpm run db:quotes:apply         # fetch + upsert snapshots/daily bars/market caps via pg
pnpm run db:plan
pnpm run db:init
pnpm run db:migrate
pnpm run db:seed
pnpm run db:status
pnpm run db:drift:check
```

## Migration status

No legacy SQL was auto-imported. The baseline is the authoritative DDL for the initialization
state; `migrations/` stays reserved for post-GA changes.

Runtime services MUST create pools through `sdkwork-database-sqlx` and register `DefaultDatabaseModule` at bootstrap.


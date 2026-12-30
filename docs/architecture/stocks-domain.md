# Stocks Domain Architecture

- Module: `sdkwork-stocks`
- Database module: `stocks` (`stock_` prefix, PostgreSQL, authoritative server)
- Owner: `stocks-platform`
- Status: initialization schema (16 tables; 3 reserved for planned corporate-action/FX features) + instrument/index/source seeds

## Boundary

`sdkwork-company` owns company identity, exchange listings, industries and tags.
`sdkwork-stocks` owns everything that changes with the market: instruments, quotes,
market capitalisation, corporate actions, indices, watchlists, alerts and data-source
entitlements.

Cross-module linkage is by stable identifier only:

| Stocks column | Company-side origin |
| --- | --- |
| `stock_instrument.company_id` | `company_profile.id` |
| `stock_instrument.listing_id` | `company_listing.id` |

No foreign keys cross module schemas, so each module can be migrated, deployed and
scaled independently. Company-side deletion never cascades into market history.

## Tables

| Table | Key invariants |
| --- | --- |
| `stock_instrument` | unique `(tenant_id, market_code, ticker, share_class)`; deterministic id `stock-instrument-<listing slug>` |
| `stock_quote_daily` | unique `(tenant_id, instrument_id, trade_date)`; original bars never overwritten by adjusted values |
| `stock_quote_snapshot` | one row per `(tenant_id, instrument_id)`; this is the authoritative live price and market cap |
| `stock_market_cap_daily` | unique `(tenant_id, instrument_id, trade_date)`; share counts drive cap history |
| `stock_corporate_action` | reserved for planned corporate-action ingestion; no runtime reader/writer yet |
| `stock_adjustment_factor` | reserved for planned query-time adjustment; unique `(tenant_id, instrument_id, trade_date)` |
| `stock_index` / `stock_index_member` | index membership is effective-dated; a member may enter and leave repeatedly |
| `stock_watchlist` | unique default list per `(tenant_id, owner_user_id)` via partial unique index |
| `stock_watchlist_item` | unique `(tenant_id, watchlist_id, instrument_id)`; tenant and owner are re-checked on write |
| `stock_alert_rule` | rules hang off a watchlist item; `cooldown_seconds` prevents alert storms |
| `stock_quote_source` | unique `(tenant_id, provider, market_code, feed_type)`; entitlement tier and delay drive response metadata |
| `stock_fx_rate` | reserved for planned cross-market cap normalization; unique `(tenant_id, base_currency, quote_currency, rate_date)` |
| `stock_ingest_checkpoint` | unique `(tenant_id, source_id, dataset)`; cursor and health for every feed |

## Units

- Money: decimal string in minor units (`open_minor`, `total_market_cap_minor`), never float.
- Percentage, turnover, weight, PE/PB: integer basis points (`change_bps`, `weight_bps`).
- Quantity and price: decimal strings (`volume`, `rate_decimal`, `factor`).
- Dates and timestamps: ISO-8601 text (`trade_date`, `as_of`, `listed_at`).

Storing money as minor-unit decimals keeps JavaScript and Rust clients exact and avoids
the rounding drift that floating-point market caps suffer at scale.

## Ingestion

```
provider feed -> stock_quote_source (entitlement) -> stock_ingest_checkpoint (cursor)
              -> stock_quote_daily / stock_quote_snapshot / stock_market_cap_daily
              -> (planned) corporate actions -> adjustment factors
```

- Each dataset has its own checkpoint row; a failed feed never blocks another market.
- Snapshots are upserted by `(tenant_id, instrument_id)`; daily bars by
  `(tenant_id, instrument_id, trade_date)`.
- When the planned corporate-action feature is wired, corporate actions will invalidate
  adjustment factors from the ex-date forward; recomputation must stay idempotent and bounded by
  `instrument_id`.

## API surface

Canonical Rust composition:

| Crate | Responsibility |
| --- | --- |
| `sdkwork-stocks-api` | shared store, response envelope, ProblemDetail mapping and IAM subject helper |
| `sdkwork-routes-stocks-open-api` | authored `/open/v3/api/stocks/*` router + gateway mount |
| `sdkwork-routes-stocks-app-api` | authored `/app/v3/api/stocks/*` watchlist/alert router + gateway mount |
| `sdkwork-api-stocks-assembly` | assembly manifest, route ownership, merged router; `assemble_api_router` opens the database, builds the IAM resolver and mounts all 14 authored routes |
| `sdkwork-stocks-http-host` | standalone HTTP binary (`sdkwork-stocks-api`) |
| `sdkwork-stocks-alert-worker` | alert evaluation/delivery worker |

The Assembly validator passes with two served route crates; `api:assembly:validate`
is part of the release gate. App route permissions are registered through
`specs/iam.module.manifest.json` (`stocks.watchlists.read/write`,
`stocks.alerts.read/write`) and federated into the IAM catalog by
`sdkwork-iam/tools/sync-app-module-manifests.mjs`; `pnpm test:contract:iam`
asserts every route permission is declared.

Public read surface is implemented in `crates/sdkwork-routes-stocks-open-api` with the
authored contract at `apis/open-api/stocks/openapi.json`:

| Endpoint | Purpose |
| --- | --- |
| `GET /open/v3/api/stocks/instruments` | instrument search by market/ticker/ISIN with offset pagination |
| `GET /open/v3/api/stocks/instruments/{instrumentId}` | instrument master detail |
| `GET /open/v3/api/stocks/quotes/snapshots?instrument_ids=...` | batch latest quote and market-cap snapshot (max 200 ids) |
| `GET /open/v3/api/stocks/instruments/{instrumentId}/quotes/daily` | daily OHLC/change bars with from/to/limit |

All responses use the SdkWork success envelope; errors are RFC 9457
`application/problem+json`. The read surface is anonymous and license-labelled by the
`stock_quote_source` entitlement record.

Authenticated app surface (`apis/app-api/stocks/openapi.json`, dual-token
`Authorization` + `Access-Token`, tenant/user resolved from IAM):

| Endpoint | Purpose |
| --- | --- |
| `GET /app/v3/api/stocks/watchlists` | list the caller's watchlists |
| `POST /app/v3/api/stocks/watchlists` | create a watchlist (first one is default) |
| `GET /app/v3/api/stocks/watchlists/{watchlistId}/items` | list items with instrument ticker/market |
| `POST /app/v3/api/stocks/watchlists/{watchlistId}/items` | add/upsert an instrument with note |
| `DELETE /app/v3/api/stocks/watchlists/{watchlistId}/items/{instrumentId}` | remove an item (204) |
| `GET /app/v3/api/stocks/alerts` | list the caller's alert rules with instrument ticker |
| `POST /app/v3/api/stocks/alerts` | create a price/change/volume rule (201) |
| `PATCH /app/v3/api/stocks/alerts/{ruleId}` | enable/disable or retune a rule |
| `DELETE /app/v3/api/stocks/alerts/{ruleId}` | delete a rule (204) |
| `GET /app/v3/api/stocks/alerts/events` | triggered alert inbox (`pending`/`delivered`/`failed`, limit 200) |

Alert rule types: `price_above`, `price_below`, `change_above`, `change_below`,
`volume_spike`; price rules require a minor-unit `thresholdMinor`, change rules
require `thresholdBps` (1–100000), cooldown is 60–86400 seconds. Every watchlist
and alert query is scoped by the IAM tenant and owner user; cross-user or
cross-tenant access returns 404. Rule evaluation runs in `crates/sdkwork-stocks-alert-worker`:
`cargo run -p sdkwork-stocks-alert-worker -- --once` evaluates enabled rules
against `stock_quote_snapshot`, writes a deduplicated `pending` row to
`stock_alert_event`, and advances `last_triggered_at`; `--interval-seconds 60`
runs it continuously. Price and change rules are supported; `volume_spike`
needs a rolling-volume baseline and is reported as unsupported rather than
false-firing.

After evaluation, `deliver_once` marks `inbox` events `delivered` (the app reads
them from `/alerts/events`) and sends other channels through the generic
`SDKWORK_STOCKS_ALERT_WEBHOOK_URL`; `email` prefers its dedicated
`SDKWORK_STOCKS_ALERT_EMAIL_WEBHOOK_URL` and falls back to the generic endpoint.
Webhook failures retry with bounded backoff (60/120/300/600/1800s) and become
`failed` after five attempts; when no endpoint is configured events stay
`pending` with a diagnostic `last_error` naming the expected environment key. The
inbox-to-user notification bridge is still pending.

The generated TypeScript families live in
`sdks/sdkwork-stocks-open-sdk` (public) and `sdks/sdkwork-stocks-app-sdk`
(authenticated); regenerate both with `pnpm sdk:generate`, verify with `pnpm sdk:check`,
and run each SDK package's `bin/publish-core.mjs --action check|build`.

Still planned:

- alert-rule CRUD and reminder delivery;
- `/backend/v3/api/stocks` — source registry, ingestion health, entitlement administration.

### PC and H5 market browser

`apps/sdkwork-stocks-pc` and `apps/sdkwork-stocks-h5` now render the same dark
market browser (market filter, ticker/ISIN search, quote table, anonymous local
watchlist with a "only watchlist" filter, selected-instrument daily sparkline). Data flows only through
`sdkwork-stocks-open-sdk` (`services/stocks.ts`); no raw HTTP or auth headers in
components. Both surfaces build the linked SDK workspace package before
typecheck/build and emit `dist/{standalone|cloud}/{dev|test|staging|demo|prod}`.

### Scheduled refresh

`tools/stock_quote_refresh_worker.mjs` wraps the quote importer with a fixed
interval, bounded failure backoff, `SIGINT`/`SIGTERM` cancellation and structured
pass logs:

```bash
pnpm db:quotes:worker:once          # one refresh pass
pnpm db:quotes:worker               # every 60s
node tools/stock_quote_refresh_worker.mjs --interval-seconds 30 --max-backoff-seconds 300
```

The alert evaluator/delivery loop is the separate Rust
`sdkwork-stocks-alert-worker` binary. Both workers currently run as host
processes under the operator's scheduler.

### Deployment topology

`specs/topology.spec.json` + `etc/topology/{standalone,cloud}.{development,test,staging,demo,production}.env`
declare the gateway bind (`SDKWORK_STOCKS_APPLICATION_PUBLIC_INGRESS_BIND`,
default `127.0.0.1:18083`), database, IAM and CORS profiles.
`crates/sdkwork-api-stocks-standalone-gateway` boots `assemble_api_router`,
mounts `/healthz` and serves the 14-route API. `bin/apps-build.sh` builds
server/pc/h5; `bin/docker-image.sh build` builds the Linux release binary and
packages it with `deployments/docker/Dockerfile` into
`registry.sdkwork.com/apps/sdkwork-stocks-standalone:<version>`. App packaging
and host deployment hooks remain fail-fast. Verify with
`pnpm topology:validate` and `node ../sdkwork-specs/tools/check-module-bin.mjs --root .`.

Company pages read quotes from this surface; the company module never proxies market data.

## Quote ingestion (initial)

`tools/stock_quote_import.mjs` refreshes the public Eastmoney quote endpoint into
`stock_quote_snapshot`, `stock_quote_daily`, `stock_market_cap_daily` and
`stock_ingest_checkpoint`. It is deliberately a CLI, not a service:

- The instrument universe is read from the generated `stock_instrument` seed, so quote
  identifiers cannot drift from the company listing directory.
- Money is converted from major units to minor-unit decimals; percent fields become basis
  points; PE/PB are dimensionless ratios stored as `ratio * 10000`.
- `trade_date` is resolved from the quote timestamp in the market timezone (Shanghai,
  Hong Kong, New York), so a US after-hours quote cannot leak into the next day's A-share bar.
- Quotes without a last price (`f2 = "-"`) are skipped and reported; the tool never invents
  a price from the previous close.
- Output SQL is idempotent and is not committed; `--emit-sql` writes it to `.cache/`, and
  `--apply` upserts it through PostgreSQL.

## Commercial guardrails

- Every response that carries prices reports the data source delay and entitlement tier.
- Unlicensed feeds stay `status='disabled'`; enabling one is an audited backend operation.
- Watchlists are tenant- and owner-scoped; cross-tenant reads are rejected at the service layer.
- Market history is retained for 10 years; intraday minute bars are introduced later as a
  partitioned migration once retention and licensing are settled.
- `company_listing.market_cap_minor` is a directory snapshot only; live cap always comes from
  `stock_quote_snapshot` or `stock_market_cap_daily`.

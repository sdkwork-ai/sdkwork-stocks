use axum::extract::{Extension, Path, Query, State};
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::Value;

use sdkwork_stocks_api::api_response::{success_item, success_page};
use sdkwork_stocks_api::error::StocksApiError;
use sdkwork_stocks_api::ranking::RankingMetric;
use sdkwork_stocks_api::store::StocksStore;
use sdkwork_web_core::WebRequestContext;

mod http_route_manifest;
pub use http_route_manifest::gateway_route_manifest;

const TENANT_ID: &str = "100001";
const MAX_BATCH: usize = 200;

/// Request locale for localized instrument names.
///
/// The web framework resolves the locale once per request from `Accept-Language`
/// with JWT and tenant preferences taking precedence (`I18N_SPEC` section 4) and
/// stores it on `WebRequestContext.locale`. `None` means "default locale", which
/// makes the store fall back to the zh-CN projection.
fn request_locale(context: Option<&Extension<WebRequestContext>>) -> Option<&str> {
    context
        .and_then(|Extension(ctx)| ctx.locale.as_deref())
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

/// Route-inventory marker consumed by the API assembly materializer.
pub const HTTP_ROUTES: &[(&str, &str)] = &[
    ("GET", "/open/v3/api/stocks/instruments"),
    ("GET", "/open/v3/api/stocks/instruments/{instrumentId}"),
    ("GET", "/open/v3/api/stocks/quotes/snapshots"),
    ("GET", "/open/v3/api/stocks/rankings"),
    (
        "GET",
        "/open/v3/api/stocks/instruments/{instrumentId}/quotes/daily",
    ),
];

#[derive(Clone)]
pub struct OpenApiState {
    pub store: StocksStore,
}

#[derive(Debug, Deserialize)]
pub struct InstrumentsQuery {
    pub market_code: Option<String>,
    pub q: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct SnapshotsQuery {
    /// Comma-separated instrument ids, maximum 200 per request.
    pub instrument_ids: String,
}

/// Leaderboard request.
///
/// `metric` and `order` are validated against a closed set before any SQL is
/// built, so a caller cannot steer the `ORDER BY`.
#[derive(Debug, Deserialize)]
pub struct RankingsQuery {
    /// `change` (default), `market_cap`, or `amount`.
    pub metric: Option<String>,
    /// `desc` (default) or `asc`; `asc` on `change` is the top-losers board.
    pub order: Option<String>,
    pub market_code: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct DailyBarsQuery {
    pub from: Option<String>,
    pub to: Option<String>,
    /// Bounds the bars returned; a list bound is a page size, not `limit`.
    pub page_size: Option<i64>,
}

/// Public market-data read surface. Prices and bars are licensed by
/// `stock_quote_source`; this read surface carries no watchlist or user state.
pub fn build_router(state: OpenApiState) -> Router {
    Router::new()
        .route("/open/v3/api/stocks/instruments", get(list_instruments))
        .route(
            "/open/v3/api/stocks/instruments/{instrumentId}",
            get(retrieve_instrument),
        )
        .route("/open/v3/api/stocks/quotes/snapshots", get(list_snapshots))
        .route("/open/v3/api/stocks/rankings", get(list_rankings))
        .route(
            "/open/v3/api/stocks/instruments/{instrumentId}/quotes/daily",
            get(list_daily_bars),
        )
        .with_state(state)
}

/// Gateway-facing mount; the host supplies the shared store.
pub fn gateway_mount(state: OpenApiState) -> Router {
    build_router(state)
}

async fn list_instruments(
    State(state): State<OpenApiState>,
    context: Option<Extension<WebRequestContext>>,
    Query(params): Query<InstrumentsQuery>,
) -> Result<Json<Value>, StocksApiError> {
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).clamp(1, 200);
    let (items, total) = state
        .store
        .list_instruments(
            TENANT_ID,
            params.market_code.as_deref(),
            params.q.as_deref(),
            page,
            page_size,
            request_locale(context.as_ref()),
        )
        .await?;
    Ok(success_page(items, page, page_size, total))
}

async fn list_rankings(
    State(state): State<OpenApiState>,
    context: Option<Extension<WebRequestContext>>,
    Query(params): Query<RankingsQuery>,
) -> Result<Json<Value>, StocksApiError> {
    let metric = params
        .metric
        .as_deref()
        .map_or(Ok(RankingMetric::Change), |value| {
            RankingMetric::parse(value).ok_or_else(|| {
                StocksApiError::BadRequest(format!(
                    "unsupported metric {value:?}; expected one of change, market_cap, amount"
                ))
            })
        })?;
    let descending = match params.order.as_deref().map(str::trim) {
        None | Some("") | Some("desc") => true,
        Some("asc") => false,
        Some(other) => {
            return Err(StocksApiError::BadRequest(format!(
                "unsupported order {other:?}; expected asc or desc"
            )));
        }
    };
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).clamp(1, 200);
    let (items, total) = state
        .store
        .list_rankings(
            TENANT_ID,
            params.market_code.as_deref(),
            metric.order_expression(descending),
            metric.presence_expression(),
            page,
            page_size,
            request_locale(context.as_ref()),
        )
        .await?;
    Ok(success_page(items, page, page_size, total))
}

async fn retrieve_instrument(
    State(state): State<OpenApiState>,
    context: Option<Extension<WebRequestContext>>,
    Path(instrument_id): Path<String>,
) -> Result<Json<Value>, StocksApiError> {
    let item = state
        .store
        .retrieve_instrument(TENANT_ID, &instrument_id, request_locale(context.as_ref()))
        .await?
        .ok_or_else(|| StocksApiError::NotFound(format!("instrument {instrument_id} not found")))?;
    Ok(success_item(item))
}

async fn list_snapshots(
    State(state): State<OpenApiState>,
    Query(params): Query<SnapshotsQuery>,
) -> Result<Json<Value>, StocksApiError> {
    let ids: Vec<String> = params
        .instrument_ids
        .split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .collect();
    if ids.len() > MAX_BATCH {
        return Err(StocksApiError::BadRequest(format!(
            "instrument_ids supports at most {MAX_BATCH} ids"
        )));
    }
    let items = state.store.list_snapshots(TENANT_ID, &ids).await?;
    let total = items.len() as i64;
    Ok(success_page(items, 1, total.max(1), total))
}

async fn list_daily_bars(
    State(state): State<OpenApiState>,
    Path(instrument_id): Path<String>,
    Query(params): Query<DailyBarsQuery>,
) -> Result<Json<Value>, StocksApiError> {
    let limit = params.page_size.unwrap_or(120).clamp(1, 200);
    let items = state
        .store
        .list_daily_bars(
            TENANT_ID,
            &instrument_id,
            params.from.as_deref(),
            params.to.as_deref(),
            limit,
        )
        .await?;
    let total = items.len() as i64;
    Ok(success_page(items, 1, limit, total))
}

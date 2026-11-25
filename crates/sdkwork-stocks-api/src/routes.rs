use axum::extract::{Path, Query, State};
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::Value;

use crate::api_response::{success_item, success_page};
use crate::error::StocksApiError;
use crate::store::StocksStore;

const TENANT_ID: &str = "100001";
const MAX_BATCH: usize = 200;

#[derive(Clone)]
pub struct AppState {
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

#[derive(Debug, Deserialize)]
pub struct DailyBarsQuery {
    pub from: Option<String>,
    pub to: Option<String>,
    pub limit: Option<i64>,
}

/// Public market-data read surface. Prices and bars are licensed by
/// `stock_quote_source`; this read surface carries no watchlist or user state.
pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/open/v3/api/stocks/instruments", get(list_instruments))
        .route(
            "/open/v3/api/stocks/instruments/{instrumentId}",
            get(retrieve_instrument),
        )
        .route("/open/v3/api/stocks/quotes/snapshots", get(list_snapshots))
        .route(
            "/open/v3/api/stocks/instruments/{instrumentId}/quotes/daily",
            get(list_daily_bars),
        )
        .with_state(state)
}

async fn list_instruments(
    State(state): State<AppState>,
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
        )
        .await?;
    Ok(success_page(items, page, page_size, total))
}

async fn retrieve_instrument(
    State(state): State<AppState>,
    Path(instrument_id): Path<String>,
) -> Result<Json<Value>, StocksApiError> {
    let item = state
        .store
        .retrieve_instrument(TENANT_ID, &instrument_id)
        .await?
        .ok_or_else(|| StocksApiError::NotFound(format!("instrument {instrument_id} not found")))?;
    Ok(success_item(item))
}

async fn list_snapshots(
    State(state): State<AppState>,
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
    State(state): State<AppState>,
    Path(instrument_id): Path<String>,
    Query(params): Query<DailyBarsQuery>,
) -> Result<Json<Value>, StocksApiError> {
    let limit = params.limit.unwrap_or(120).clamp(1, 500);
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

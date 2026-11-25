use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::routing::{delete, get};
use axum::{Json, Router};
use chrono::{SecondsFormat, Utc};
use sdkwork_iam_web_adapter::IamWebRequestContextResolver;
use serde::Deserialize;
use serde_json::Value;

use crate::api_response::{success_item, success_page};
use crate::error::StocksApiError;
use crate::store::StocksStore;
use crate::subject::{subject_from_headers, RuntimeSubject};

const TENANT_ID: &str = "100001";
const MAX_BATCH: usize = 200;

#[derive(Clone)]
pub struct AppState {
    pub store: StocksStore,
    pub resolver: IamWebRequestContextResolver,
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

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateWatchlistBody {
    pub name: String,
    pub description: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddWatchlistItemBody {
    pub instrument_id: String,
    pub note: Option<String>,
}

fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)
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
        .route(
            "/app/v3/api/stocks/watchlists",
            get(list_watchlists).post(create_watchlist),
        )
        .route(
            "/app/v3/api/stocks/watchlists/{watchlistId}/items",
            get(list_watchlist_items).post(add_watchlist_item),
        )
        .route(
            "/app/v3/api/stocks/watchlists/{watchlistId}/items/{instrumentId}",
            delete(remove_watchlist_item),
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

async fn current_subject(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<RuntimeSubject, StocksApiError> {
    subject_from_headers(headers, &state.resolver).await
}

async fn list_watchlists(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>, StocksApiError> {
    let subject = current_subject(&state, &headers).await?;
    let items = state
        .store
        .list_watchlists(&subject.tenant_id, &subject.user_id)
        .await?;
    let total = items.len() as i64;
    Ok(success_page(items, 1, total.max(1), total))
}

async fn create_watchlist(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<CreateWatchlistBody>,
) -> Result<(axum::http::StatusCode, Json<Value>), StocksApiError> {
    let subject = current_subject(&state, &headers).await?;
    let name = body.name.trim();
    if name.is_empty() || name.chars().count() > 64 {
        return Err(StocksApiError::BadRequest(
            "watchlist name must contain 1-64 characters".to_owned(),
        ));
    }
    let watchlist_id = format!("stock-watchlist-{}", uuid::Uuid::new_v4());
    let item = state
        .store
        .create_watchlist(
            &subject.tenant_id,
            &subject.user_id,
            &watchlist_id,
            name,
            body.description.as_deref(),
            &now(),
        )
        .await?
        .ok_or_else(|| {
            StocksApiError::BadRequest("a watchlist with this name already exists".to_owned())
        })?;
    Ok((axum::http::StatusCode::CREATED, success_item(item)))
}

async fn list_watchlist_items(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(watchlist_id): Path<String>,
) -> Result<Json<Value>, StocksApiError> {
    let subject = current_subject(&state, &headers).await?;
    let items = state
        .store
        .list_watchlist_items(&subject.tenant_id, &subject.user_id, &watchlist_id)
        .await?
        .ok_or_else(|| StocksApiError::NotFound("watchlist not found".to_owned()))?;
    let total = items.len() as i64;
    Ok(success_page(items, 1, total.max(1), total))
}

async fn add_watchlist_item(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(watchlist_id): Path<String>,
    Json(body): Json<AddWatchlistItemBody>,
) -> Result<(axum::http::StatusCode, Json<Value>), StocksApiError> {
    let subject = current_subject(&state, &headers).await?;
    let instrument_id = body.instrument_id.trim();
    if instrument_id.is_empty() {
        return Err(StocksApiError::BadRequest(
            "instrumentId is required".to_owned(),
        ));
    }
    let item_id = format!("stock-watchlist-item-{}", uuid::Uuid::new_v4());
    let item = state
        .store
        .add_watchlist_item(
            &subject.tenant_id,
            &subject.user_id,
            &watchlist_id,
            &item_id,
            instrument_id,
            body.note.as_deref(),
            &now(),
        )
        .await?
        .ok_or_else(|| StocksApiError::NotFound("watchlist or instrument not found".to_owned()))?;
    Ok((axum::http::StatusCode::CREATED, success_item(item)))
}

async fn remove_watchlist_item(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((watchlist_id, instrument_id)): Path<(String, String)>,
) -> Result<axum::http::StatusCode, StocksApiError> {
    let subject = current_subject(&state, &headers).await?;
    let removed = state
        .store
        .remove_watchlist_item(
            &subject.tenant_id,
            &subject.user_id,
            &watchlist_id,
            &instrument_id,
            &now(),
        )
        .await?;
    if !removed {
        return Err(StocksApiError::NotFound(
            "watchlist item not found".to_owned(),
        ));
    }
    Ok(axum::http::StatusCode::NO_CONTENT)
}

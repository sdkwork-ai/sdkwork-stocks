use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::routing::{delete, get, patch};
use axum::{Json, Router};
use chrono::{SecondsFormat, Utc};
use sdkwork_iam_web_adapter::IamWebRequestContextResolver;
use serde::Deserialize;
use serde_json::Value;

use sdkwork_stocks_api::api_response::{success_item, success_page};
use sdkwork_stocks_api::error::StocksApiError;
use sdkwork_stocks_api::store::StocksStore;
use sdkwork_stocks_api::subject::{subject_from_headers, RuntimeSubject};

mod http_route_manifest;
pub use http_route_manifest::gateway_route_manifest;

/// Locales this application declares, matching the company database i18n
/// standard (default locale first).
const SUPPORTED_LOCALES: &[&str] = &["zh-CN", "en-US", "ja-JP", "de-DE", "fr-FR", "ru-RU", "ko-KR"];
const DEFAULT_LOCALE: &str = "zh-CN";

/// Request locale for localized instrument names.
///
/// This router is mounted without the framework request-context middleware, so
/// the locale is resolved here from the standard `Accept-Language` header
/// (`I18N_SPEC` section 4). Only `Accept-Language` is consulted: no
/// SDKWork-specific locale header is introduced, quality values are honoured,
/// an exact tag wins over a language-prefix match, and an unsupported or absent
/// header falls back to the default locale.
fn request_locale_from_headers(headers: &HeaderMap) -> String {
    let raw = headers
        .get(axum::http::header::ACCEPT_LANGUAGE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");

    // `Accept-Language: en-US,en;q=0.9,zh-CN;q=0.8` -> ordered candidate tags.
    let mut candidates: Vec<(String, f32)> = raw
        .split(',')
        .filter_map(|part| {
            let mut pieces = part.split(';');
            let tag = pieces.next()?.trim();
            if tag.is_empty() || tag == "*" {
                return None;
            }
            let quality = pieces
                .find_map(|piece| piece.trim().strip_prefix("q="))
                .and_then(|value| value.parse::<f32>().ok())
                .unwrap_or(1.0);
            if quality <= 0.0 {
                return None;
            }
            Some((tag.to_owned(), quality))
        })
        .collect();
    candidates.sort_by(|left, right| {
        right
            .1
            .partial_cmp(&left.1)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    for (tag, _) in candidates {
        if let Some(supported) = match_supported_locale(&tag) {
            return supported.to_owned();
        }
    }
    DEFAULT_LOCALE.to_owned()
}

/// Match a request tag against the supported set: exact, then language prefix.
fn match_supported_locale(tag: &str) -> Option<&'static str> {
    let normalized = tag.replace('_', "-").to_ascii_lowercase();
    if let Some(exact) = SUPPORTED_LOCALES
        .iter()
        .find(|candidate| candidate.to_ascii_lowercase() == normalized)
    {
        return Some(exact);
    }
    let language = normalized.split('-').next()?;
    SUPPORTED_LOCALES
        .iter()
        .find(|candidate| {
            candidate
                .split('-')
                .next()
                .is_some_and(|value| value.eq_ignore_ascii_case(language))
        })
        .copied()
}

/// Route-inventory marker consumed by the API assembly materializer.
pub const HTTP_ROUTES: &[(&str, &str)] = &[
    ("GET", "/app/v3/api/stocks/watchlists"),
    ("POST", "/app/v3/api/stocks/watchlists"),
    ("GET", "/app/v3/api/stocks/watchlists/{watchlistId}/items"),
    ("POST", "/app/v3/api/stocks/watchlists/{watchlistId}/items"),
    (
        "DELETE",
        "/app/v3/api/stocks/watchlists/{watchlistId}/items/{instrumentId}",
    ),
    ("GET", "/app/v3/api/stocks/alerts"),
    ("POST", "/app/v3/api/stocks/alerts"),
    ("GET", "/app/v3/api/stocks/alerts/events"),
    ("PATCH", "/app/v3/api/stocks/alerts/{ruleId}"),
    ("DELETE", "/app/v3/api/stocks/alerts/{ruleId}"),
];

#[derive(Clone)]
pub struct AppApiState {
    pub store: StocksStore,
    pub resolver: IamWebRequestContextResolver,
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

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateAlertRuleBody {
    pub watchlist_item_id: String,
    pub rule_type: String,
    pub threshold_bps: Option<i32>,
    pub threshold_minor: Option<String>,
    pub channel: Option<String>,
    pub cooldown_seconds: Option<i32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateAlertRuleBody {
    pub enabled: Option<bool>,
    pub threshold_bps: Option<i32>,
    pub threshold_minor: Option<String>,
    pub cooldown_seconds: Option<i32>,
}

#[derive(Debug, Deserialize)]
pub struct AlertEventsQuery {
    pub status: Option<String>,
    /// Bounds the events returned; a list bound is a page size, not `limit`.
    pub page_size: Option<i64>,
}

const ALERT_RULE_TYPES: [&str; 5] = [
    "price_above",
    "price_below",
    "change_above",
    "change_below",
    "volume_spike",
];

fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)
}

/// Authenticated watchlist and alert surface. Every query is scoped by the IAM
/// tenant/user resolved from the dual-token headers.
pub fn build_router(state: AppApiState) -> Router {
    Router::new()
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
        .route(
            "/app/v3/api/stocks/alerts",
            get(list_alert_rules).post(create_alert_rule),
        )
        .route("/app/v3/api/stocks/alerts/events", get(list_alert_events))
        .route(
            "/app/v3/api/stocks/alerts/{ruleId}",
            patch(update_alert_rule).delete(delete_alert_rule),
        )
        .with_state(state)
}

/// Gateway-facing mount; the host supplies the shared store and IAM resolver.
pub fn gateway_mount(state: AppApiState) -> Router {
    build_router(state)
}

async fn current_subject(
    state: &AppApiState,
    headers: &HeaderMap,
) -> Result<RuntimeSubject, StocksApiError> {
    subject_from_headers(headers, &state.resolver).await
}

async fn list_watchlists(
    State(state): State<AppApiState>,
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
    State(state): State<AppApiState>,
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
    State(state): State<AppApiState>,
    headers: HeaderMap,
    Path(watchlist_id): Path<String>,
) -> Result<Json<Value>, StocksApiError> {
    let subject = current_subject(&state, &headers).await?;
    let locale = request_locale_from_headers(&headers);
    let items = state
        .store
        .list_watchlist_items(
            &subject.tenant_id,
            &subject.user_id,
            &watchlist_id,
            Some(locale.as_str()),
        )
        .await?
        .ok_or_else(|| StocksApiError::NotFound("watchlist not found".to_owned()))?;
    let total = items.len() as i64;
    Ok(success_page(items, 1, total.max(1), total))
}

async fn add_watchlist_item(
    State(state): State<AppApiState>,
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
    State(state): State<AppApiState>,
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

fn validate_threshold_minor(value: Option<&str>) -> Result<Option<&str>, StocksApiError> {
    let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    if !value.chars().all(|character| character.is_ascii_digit()) {
        return Err(StocksApiError::BadRequest(
            "thresholdMinor must be a non-negative integer string".to_owned(),
        ));
    }
    Ok(Some(value))
}

fn validate_alert_rule(
    rule_type: &str,
    threshold_bps: Option<i32>,
    threshold_minor: Option<&str>,
) -> Result<(), StocksApiError> {
    if !ALERT_RULE_TYPES.contains(&rule_type) {
        return Err(StocksApiError::BadRequest(format!(
            "unsupported alert ruleType: {rule_type}"
        )));
    }
    match rule_type {
        "price_above" | "price_below" => {
            if threshold_minor.is_none() {
                return Err(StocksApiError::BadRequest(
                    "thresholdMinor is required for price alerts".to_owned(),
                ));
            }
        }
        "change_above" | "change_below" => {
            let Some(bps) = threshold_bps else {
                return Err(StocksApiError::BadRequest(
                    "thresholdBps is required for change alerts".to_owned(),
                ));
            };
            if !(1..=100_000).contains(&bps) {
                return Err(StocksApiError::BadRequest(
                    "thresholdBps must be between 1 and 100000".to_owned(),
                ));
            }
        }
        _ => {}
    }
    Ok(())
}

async fn list_alert_rules(
    State(state): State<AppApiState>,
    headers: HeaderMap,
) -> Result<Json<Value>, StocksApiError> {
    let subject = current_subject(&state, &headers).await?;
    let items = state
        .store
        .list_alert_rules(&subject.tenant_id, &subject.user_id)
        .await?;
    let total = items.len() as i64;
    Ok(success_page(items, 1, total.max(1), total))
}

async fn list_alert_events(
    State(state): State<AppApiState>,
    headers: HeaderMap,
    Query(params): Query<AlertEventsQuery>,
) -> Result<Json<Value>, StocksApiError> {
    let status = params
        .status
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if let Some(status) = status {
        if !["pending", "delivered", "failed"].contains(&status) {
            return Err(StocksApiError::BadRequest(
                "status must be pending, delivered or failed".to_owned(),
            ));
        }
    }
    let limit = params.page_size.unwrap_or(50).clamp(1, 200);
    let subject = current_subject(&state, &headers).await?;
    let items = state
        .store
        .list_alert_events(&subject.tenant_id, &subject.user_id, status, limit)
        .await?;
    let total = items.len() as i64;
    Ok(success_page(items, 1, limit, total))
}

async fn create_alert_rule(
    State(state): State<AppApiState>,
    headers: HeaderMap,
    Json(body): Json<CreateAlertRuleBody>,
) -> Result<(axum::http::StatusCode, Json<Value>), StocksApiError> {
    let subject = current_subject(&state, &headers).await?;
    let rule_type = body.rule_type.trim();
    let threshold_minor = validate_threshold_minor(body.threshold_minor.as_deref())?;
    validate_alert_rule(rule_type, body.threshold_bps, threshold_minor)?;
    let channel = body.channel.as_deref().unwrap_or("inbox").trim();
    if channel != "inbox" && channel != "email" {
        return Err(StocksApiError::BadRequest(
            "channel must be inbox or email".to_owned(),
        ));
    }
    let cooldown_seconds = body.cooldown_seconds.unwrap_or(300);
    if !(60..=86_400).contains(&cooldown_seconds) {
        return Err(StocksApiError::BadRequest(
            "cooldownSeconds must be between 60 and 86400".to_owned(),
        ));
    }
    let rule_id = format!("stock-alert-rule-{}", uuid::Uuid::new_v4());
    let item = state
        .store
        .create_alert_rule(
            &subject.tenant_id,
            &subject.user_id,
            &rule_id,
            body.watchlist_item_id.trim(),
            rule_type,
            body.threshold_bps,
            threshold_minor,
            channel,
            cooldown_seconds,
            &now(),
        )
        .await?
        .ok_or_else(|| StocksApiError::NotFound("watchlist item not found".to_owned()))?;
    Ok((axum::http::StatusCode::CREATED, success_item(item)))
}

async fn update_alert_rule(
    State(state): State<AppApiState>,
    headers: HeaderMap,
    Path(rule_id): Path<String>,
    Json(body): Json<UpdateAlertRuleBody>,
) -> Result<Json<Value>, StocksApiError> {
    let subject = current_subject(&state, &headers).await?;
    if body.enabled.is_none()
        && body.threshold_bps.is_none()
        && body.threshold_minor.is_none()
        && body.cooldown_seconds.is_none()
    {
        return Err(StocksApiError::BadRequest(
            "at least one alert rule field must be provided".to_owned(),
        ));
    }
    if let Some(bps) = body.threshold_bps {
        if !(1..=100_000).contains(&bps) {
            return Err(StocksApiError::BadRequest(
                "thresholdBps must be between 1 and 100000".to_owned(),
            ));
        }
    }
    let threshold_minor = validate_threshold_minor(body.threshold_minor.as_deref())?;
    if let Some(cooldown_seconds) = body.cooldown_seconds {
        if !(60..=86_400).contains(&cooldown_seconds) {
            return Err(StocksApiError::BadRequest(
                "cooldownSeconds must be between 60 and 86400".to_owned(),
            ));
        }
    }
    let item = state
        .store
        .update_alert_rule(
            &subject.tenant_id,
            &subject.user_id,
            &rule_id,
            body.enabled,
            body.threshold_bps,
            threshold_minor,
            body.cooldown_seconds,
            &now(),
        )
        .await?
        .ok_or_else(|| StocksApiError::NotFound("alert rule not found".to_owned()))?;
    Ok(success_item(item))
}

async fn delete_alert_rule(
    State(state): State<AppApiState>,
    headers: HeaderMap,
    Path(rule_id): Path<String>,
) -> Result<axum::http::StatusCode, StocksApiError> {
    let subject = current_subject(&state, &headers).await?;
    let deleted = state
        .store
        .delete_alert_rule(&subject.tenant_id, &subject.user_id, &rule_id)
        .await?;
    if !deleted {
        return Err(StocksApiError::NotFound("alert rule not found".to_owned()));
    }
    Ok(axum::http::StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod alert_validation_tests {
    use super::{validate_alert_rule, validate_threshold_minor};

    #[test]
    fn price_alerts_require_a_minor_unit_threshold() {
        assert!(validate_alert_rule("price_above", None, Some("150000")).is_ok());
        assert!(validate_alert_rule("price_above", None, None).is_err());
        assert!(validate_alert_rule("price_below", None, Some("1")).is_ok());
    }

    #[test]
    fn change_alerts_require_bounded_basis_points() {
        assert!(validate_alert_rule("change_above", Some(300), None).is_ok());
        assert!(validate_alert_rule("change_above", None, None).is_err());
        assert!(validate_alert_rule("change_below", Some(100_001), None).is_err());
    }

    #[test]
    fn unknown_rule_types_and_non_numeric_prices_are_rejected() {
        assert!(validate_alert_rule("moon_phase", None, None).is_err());
        assert!(validate_threshold_minor(Some("12.5")).is_err());
        assert!(validate_threshold_minor(Some("-1")).is_err());
        assert!(validate_threshold_minor(Some("  ")).unwrap().is_none());
    }
}

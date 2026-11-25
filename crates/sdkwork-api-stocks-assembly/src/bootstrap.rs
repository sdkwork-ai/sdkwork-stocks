//! API assembly bootstrap for sdkwork-stocks.

use sdkwork_iam_web_adapter::iam_web_request_context_resolver_from_env;
use sdkwork_stocks_api::store::StocksStore;
use sdkwork_web_bootstrap::{ApiAssemblyContribution, ReadinessCheck};
use sdkwork_web_core::{DomainContextInjector, HttpRouteManifest};
use sqlx::postgres::PgPoolOptions;
use std::env;
use std::sync::Arc;

use crate::host::{build_router, StocksApiState};

pub type ApiAssembly = ApiAssemblyContribution;

pub struct ApiAssemblyContext {
    pub domain_context_injectors: Vec<Arc<dyn DomainContextInjector>>,
    pub readiness_check: Arc<dyn ReadinessCheck>,
}

fn database_url() -> Result<String, String> {
    if let Ok(url) = env::var("SDKWORK_DATABASE_URL") {
        if !url.trim().is_empty() {
            return Ok(url);
        }
    }
    let host = env::var("SDKWORK_DATABASE_HOST")
        .map_err(|_| "SDKWORK_DATABASE_URL or SDKWORK_DATABASE_HOST must be configured".to_owned())?;
    let port = env::var("SDKWORK_DATABASE_PORT").unwrap_or_else(|_| "5432".to_owned());
    let name = env::var("SDKWORK_DATABASE_NAME")
        .map_err(|_| "SDKWORK_DATABASE_NAME must be configured".to_owned())?;
    let user = env::var("SDKWORK_DATABASE_USERNAME")
        .map_err(|_| "SDKWORK_DATABASE_USERNAME must be configured".to_owned())?;
    let password = env::var("SDKWORK_DATABASE_PASSWORD").unwrap_or_default();
    let schema = env::var("SDKWORK_DATABASE_SCHEMA").unwrap_or_else(|_| "public".to_owned());
    Ok(format!(
        "postgresql://{user}:{password}@{host}:{port}/{name}?options=-c%20search_path%3D{schema}%2Cpublic"
    ))
}

fn combined_route_manifest() -> HttpRouteManifest {
    let manifests = [
        sdkwork_routes_stocks_open_api::gateway_route_manifest(),
        sdkwork_routes_stocks_app_api::gateway_route_manifest(),
    ];
    HttpRouteManifest::from_owned_routes(
        manifests
            .into_iter()
            .flat_map(|manifest| manifest.routes().to_vec())
            .collect(),
    )
}

/// Number of routes the assembly mounts (open 4 + app 10).
pub fn mounted_route_count() -> usize {
    combined_route_manifest().routes().len()
}

pub async fn assemble_api_router(context: ApiAssemblyContext) -> Result<ApiAssembly, String> {
    let pool = PgPoolOptions::new()
        .max_connections(
            env::var("SDKWORK_DATABASE_MAX_CONNECTIONS")
                .ok()
                .and_then(|value| value.parse().ok())
                .unwrap_or(10),
        )
        .connect(&database_url()?)
        .await
        .map_err(|error| format!("connect stocks database failed: {error}"))?;
    let resolver = iam_web_request_context_resolver_from_env().await;
    let router = build_router(StocksApiState {
        store: StocksStore::new(pool),
        resolver,
    });
    ApiAssemblyContribution::from_manifest(
        "sdkwork-stocks",
        "SDKWork stocks API",
        router,
        combined_route_manifest(),
        context.domain_context_injectors,
        context.readiness_check,
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn assembly_mounts_both_authored_surfaces() {
        assert_eq!(super::mounted_route_count(), 14);
    }
}

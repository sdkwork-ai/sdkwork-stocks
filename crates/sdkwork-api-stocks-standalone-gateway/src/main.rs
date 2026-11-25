//! Standalone HTTP gateway for sdkwork-stocks.

use std::sync::Arc;

use axum::routing::get;
use axum::Router;
use sdkwork_api_stocks_assembly::{assemble_api_router, ApiAssemblyContext};
use sdkwork_web_bootstrap::AlwaysReady;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")))
        .init();
    let bind = std::env::var("SDKWORK_STOCKS_APPLICATION_PUBLIC_INGRESS_BIND")
        .or_else(|_| std::env::var("SDKWORK_STOCKS_BIND"))
        .unwrap_or_else(|_| "127.0.0.1:18083".to_owned());
    let contribution = assemble_api_router(ApiAssemblyContext {
        domain_context_injectors: Vec::new(),
        readiness_check: Arc::new(AlwaysReady),
    })
    .await
    .expect("stocks standalone-gateway bootstrap failed");
    let app = Router::new()
        .route("/healthz", get(|| async { "ok" }))
        .merge(contribution.router);
    let listener = tokio::net::TcpListener::bind(&bind)
        .await
        .expect("bind stocks standalone-gateway listener failed");
    tracing::info!("sdkwork-api-stocks-standalone-gateway listening on {bind}");
    axum::serve(listener, app)
        .await
        .expect("serve stocks standalone-gateway failed");
}

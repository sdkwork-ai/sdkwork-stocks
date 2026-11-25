use std::env;
use std::net::SocketAddr;

use sdkwork_api_stocks_assembly::{build_router, StocksApiState};
use sdkwork_stocks_api::StocksStore;
use sqlx::postgres::PgPoolOptions;
use tracing_subscriber::EnvFilter;

fn database_url() -> Result<String, String> {
    if let Ok(url) = env::var("SDKWORK_DATABASE_URL") {
        if !url.trim().is_empty() {
            return Ok(url);
        }
    }
    let host = env::var("SDKWORK_DATABASE_HOST").map_err(|_| {
        "SDKWORK_DATABASE_URL or SDKWORK_DATABASE_HOST must be configured".to_owned()
    })?;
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

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let url = database_url().map_err(std::io::Error::other)?;
    let pool = PgPoolOptions::new()
        .max_connections(
            env::var("SDKWORK_DATABASE_MAX_CONNECTIONS")
                .ok()
                .and_then(|value| value.parse().ok())
                .unwrap_or(10),
        )
        .connect(&url)
        .await?;
    let bind = env::var("SDKWORK_STOCKS_BIND").unwrap_or_else(|_| "127.0.0.1:18083".to_owned());
    let address: SocketAddr = bind.parse()?;
    let resolver = sdkwork_iam_web_adapter::iam_web_request_context_resolver_from_env().await;
    let app = build_router(StocksApiState {
        store: StocksStore::new(pool),
        resolver,
    });
    let listener = tokio::net::TcpListener::bind(address).await?;
    tracing::info!("sdkwork-stocks-api listening on {address}");
    axum::serve(listener, app.into_make_service())
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("shutdown signal received");
}

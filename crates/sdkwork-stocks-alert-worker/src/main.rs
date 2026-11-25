use std::env;
use std::time::Duration;

use sdkwork_stocks_alert_worker::{deliver_once, evaluate_once};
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

fn interval_seconds() -> u64 {
    let args: Vec<String> = env::args().collect();
    args.windows(2)
        .find(|pair| pair[0] == "--interval-seconds")
        .and_then(|pair| pair[1].parse().ok())
        .unwrap_or(0)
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
        .max_connections(4)
        .connect(&url)
        .await?;
    let interval = interval_seconds();
    loop {
        let report = evaluate_once(&pool).await?;
        tracing::info!(
            evaluated = report.evaluated,
            triggered = report.triggered,
            skipped_cooldown = report.skipped_cooldown,
            unsupported = report.unsupported,
            "stocks alert evaluation pass completed"
        );
        let delivery = deliver_once(&pool).await?;
        tracing::info!(
            delivered = delivery.delivered,
            retried = delivery.retried,
            failed = delivery.failed,
            skipped = delivery.skipped,
            "stocks alert delivery pass completed"
        );
        if interval == 0 {
            break;
        }
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs(interval)) => {}
            _ = tokio::signal::ctrl_c() => break,
        }
    }
    Ok(())
}

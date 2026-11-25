use chrono::{DateTime, Duration, SecondsFormat, Utc};
use reqwest::Client;
use sqlx::postgres::PgPool;
use sqlx::Row;
use std::env;

const MAX_ATTEMPTS: i32 = 5;
const BATCH_LIMIT: i64 = 100;

/// Delivery pass counters.
#[derive(Debug, Default, Clone, Copy)]
pub struct DeliveryReport {
    pub delivered: usize,
    pub retried: usize,
    pub failed: usize,
    pub skipped: usize,
}

#[derive(Debug, thiserror::Error)]
pub enum DeliveryError {
    #[error(transparent)]
    Storage(#[from] sqlx::Error),
    #[error(transparent)]
    Http(#[from] reqwest::Error),
}

/// Deliver pending alert events.
///
/// `inbox` events become `delivered` immediately because the app reads them from
/// `GET /app/v3/api/stocks/alerts/events`. Other channels use the optional
/// `SDKWORK_STOCKS_ALERT_WEBHOOK_URL`; without it they stay pending with a
/// diagnostic `last_error` instead of being lost. HTTP failures retry with
/// bounded backoff and become `failed` after five attempts.
pub async fn deliver_once(pool: &PgPool) -> Result<DeliveryReport, DeliveryError> {
    let now = Utc::now();
    let now_text = now.to_rfc3339_opts(SecondsFormat::Secs, true);
    let rows = sqlx::query(
        r#"
        SELECT id, channel, message, delivery_attempts
        FROM stock_alert_event
        WHERE status = 'pending'
          AND (next_attempt_at IS NULL OR next_attempt_at <= $1)
        ORDER BY triggered_at, id
        LIMIT $2
        "#,
    )
    .bind(&now_text)
    .bind(BATCH_LIMIT)
    .fetch_all(pool)
    .await?;
    let webhook_url = env::var("SDKWORK_STOCKS_ALERT_WEBHOOK_URL")
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty());
    let email_webhook_url = env::var("SDKWORK_STOCKS_ALERT_EMAIL_WEBHOOK_URL")
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty());
    let client = Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()?;
    let mut report = DeliveryReport::default();
    for row in rows {
        let event_id: String = row.get("id");
        let channel: String = row.get("channel");
        let message: String = row.get("message");
        let attempts: i32 = row.get("delivery_attempts");
        if channel == "inbox" {
            mark_delivered(pool, &event_id, &now_text).await?;
            report.delivered += 1;
            continue;
        }
        let Some(url) = resolve_delivery_endpoint(
            &channel,
            webhook_url.as_deref(),
            email_webhook_url.as_deref(),
        ) else {
            let error = format!(
                "delivery adapter not configured: set {}",
                endpoint_env_name(&channel)
            );
            sqlx::query(
                "UPDATE stock_alert_event SET last_error = $1, updated_at = $2 WHERE id = $3",
            )
            .bind(&error)
            .bind(&now_text)
            .bind(&event_id)
            .execute(pool)
            .await?;
            report.skipped += 1;
            continue;
        };
        let response = client
            .post(url)
            .json(&serde_json::json!({
                "eventId": event_id,
                "channel": channel,
                "message": message,
            }))
            .send()
            .await;
        match response {
            Ok(response) if response.status().is_success() => {
                mark_delivered(pool, &event_id, &now_text).await?;
                report.delivered += 1;
            }
            Ok(response) => {
                let detail = format!("webhook returned HTTP {}", response.status());
                mark_retry(pool, &event_id, attempts, &detail, now).await?;
                if attempts + 1 >= MAX_ATTEMPTS {
                    report.failed += 1;
                } else {
                    report.retried += 1;
                }
            }
            Err(error) => {
                let detail = truncate(&error.to_string(), 500);
                mark_retry(pool, &event_id, attempts, &detail, now).await?;
                if attempts + 1 >= MAX_ATTEMPTS {
                    report.failed += 1;
                } else {
                    report.retried += 1;
                }
            }
        }
    }
    Ok(report)
}

async fn mark_delivered(pool: &PgPool, event_id: &str, now: &str) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE stock_alert_event SET status = 'delivered', delivered_at = $1, last_error = NULL, next_attempt_at = NULL, updated_at = $1 WHERE id = $2",
    )
    .bind(now)
    .bind(event_id)
    .execute(pool)
    .await?;
    Ok(())
}

async fn mark_retry(
    pool: &PgPool,
    event_id: &str,
    attempts: i32,
    detail: &str,
    now: DateTime<Utc>,
) -> Result<(), sqlx::Error> {
    let next_attempt = attempts + 1;
    let (status, next_attempt_at) = if next_attempt >= MAX_ATTEMPTS {
        ("failed", None)
    } else {
        (
            "pending",
            Some((now + backoff(next_attempt)).to_rfc3339_opts(SecondsFormat::Secs, true)),
        )
    };
    sqlx::query(
        "UPDATE stock_alert_event SET status = $1, delivery_attempts = $2, next_attempt_at = $3, last_error = $4, updated_at = $5 WHERE id = $6",
    )
    .bind(status)
    .bind(next_attempt)
    .bind(next_attempt_at)
    .bind(truncate(detail, 500))
    .bind(now.to_rfc3339_opts(SecondsFormat::Secs, true))
    .bind(event_id)
    .execute(pool)
    .await?;
    Ok(())
}

/// Email uses its dedicated endpoint when configured, otherwise the generic
/// webhook; other channels only use the generic endpoint.
fn resolve_delivery_endpoint<'a>(
    channel: &str,
    generic: Option<&'a str>,
    email: Option<&'a str>,
) -> Option<&'a str> {
    if channel == "email" {
        email.or(generic)
    } else {
        generic
    }
}

fn endpoint_env_name(channel: &str) -> &'static str {
    if channel == "email" {
        "SDKWORK_STOCKS_ALERT_EMAIL_WEBHOOK_URL (or SDKWORK_STOCKS_ALERT_WEBHOOK_URL)"
    } else {
        "SDKWORK_STOCKS_ALERT_WEBHOOK_URL"
    }
}

fn backoff(attempt: i32) -> Duration {
    let seconds = match attempt {
        1 => 60,
        2 => 120,
        3 => 300,
        4 => 600,
        _ => 1800,
    };
    Duration::seconds(seconds)
}

fn truncate(value: &str, max_chars: usize) -> String {
    value.chars().take(max_chars).collect()
}

#[cfg(test)]
mod tests {
    use super::{backoff, truncate, MAX_ATTEMPTS};

    #[test]
    fn retry_backoff_is_bounded_and_grows() {
        assert_eq!(backoff(1).num_seconds(), 60);
        assert_eq!(backoff(2).num_seconds(), 120);
        assert_eq!(backoff(3).num_seconds(), 300);
        assert_eq!(backoff(99).num_seconds(), 1800);
        assert_eq!(MAX_ATTEMPTS, 5);
    }

    #[test]
    fn error_detail_is_truncated_by_characters() {
        assert_eq!(truncate("abcdef", 3), "abc");
        assert_eq!(truncate("中文错误", 2), "中文");
    }

    #[test]
    fn email_prefers_its_endpoint_and_falls_back_to_generic() {
        assert_eq!(
            super::resolve_delivery_endpoint("email", Some("generic"), Some("email")),
            Some("email")
        );
        assert_eq!(
            super::resolve_delivery_endpoint("email", Some("generic"), None),
            Some("generic")
        );
        assert_eq!(
            super::resolve_delivery_endpoint("webhook", Some("generic"), Some("email")),
            Some("generic")
        );
        assert_eq!(super::resolve_delivery_endpoint("email", None, None), None);
    }
}

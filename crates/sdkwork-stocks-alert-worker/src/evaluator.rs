use chrono::{DateTime, Utc};
use sqlx::postgres::PgPool;
use sqlx::Row;
use uuid::Uuid;

/// Counters returned by one alert-evaluation pass.
#[derive(Debug, Default, Clone, Copy)]
pub struct EvaluationReport {
    pub evaluated: usize,
    pub triggered: usize,
    pub skipped_cooldown: usize,
    pub unsupported: usize,
}

/// Evaluate every enabled alert rule against the latest quote snapshot.
///
/// One pass is safe to repeat: `stock_alert_event` has a unique
/// `(tenant_id, rule_id, trigger_key)` key and the rule cooldown is checked
/// before evaluation. The worker only inserts a `pending` inbox row; channel
/// delivery is a separate adapter.
pub async fn evaluate_once(pool: &PgPool) -> Result<EvaluationReport, sqlx::Error> {
    let rows = sqlx::query(
        r#"
        SELECT ar.id AS rule_id,
               ar.tenant_id,
               ar.owner_user_id,
               wi.instrument_id,
               ar.rule_type,
               ar.threshold_bps,
               ar.threshold_minor,
               ar.channel,
               ar.cooldown_seconds,
               ar.last_triggered_at,
               s.last_price_minor,
               s.change_bps,
               s.volume,
               s.as_of
        FROM stock_alert_rule ar
        JOIN stock_watchlist_item wi
          ON wi.tenant_id = ar.tenant_id AND wi.id = ar.watchlist_item_id
        JOIN stock_watchlist w
          ON w.tenant_id = wi.tenant_id AND w.id = wi.watchlist_id
        JOIN stock_quote_snapshot s
          ON s.tenant_id = ar.tenant_id AND s.instrument_id = wi.instrument_id
        WHERE ar.enabled = TRUE
          AND w.owner_user_id = ar.owner_user_id
        ORDER BY ar.id
        "#,
    )
    .fetch_all(pool)
    .await?;

    let now = Utc::now();
    let mut report = EvaluationReport::default();
    for row in rows {
        report.evaluated += 1;
        if in_cooldown(
            row.get::<Option<String>, _>("last_triggered_at").as_deref(),
            row.get::<i32, _>("cooldown_seconds"),
            now,
        ) {
            report.skipped_cooldown += 1;
            continue;
        }

        let rule_type: String = row.get("rule_type");
        let threshold_bps: Option<i32> = row.get("threshold_bps");
        let threshold_minor: Option<String> = row.get("threshold_minor");
        let observed_price: Option<i64> = row
            .get::<Option<String>, _>("last_price_minor")
            .as_deref()
            .and_then(|value| value.parse().ok());
        let observed_change: Option<i32> = row.get("change_bps");
        let observed_volume: Option<String> = row.get("volume");
        let instrument_id: String = row.get("instrument_id");

        let Some((triggered, observed_text, message)) = evaluate_rule(
            &rule_type,
            threshold_bps,
            threshold_minor.as_deref(),
            observed_price,
            observed_change,
            observed_volume.as_deref(),
            &instrument_id,
        ) else {
            report.unsupported += 1;
            continue;
        };
        if !triggered {
            continue;
        }

        let as_of: String = row.get("as_of");
        let trigger_key = format!(
            "{}:{}",
            rule_type,
            as_of.chars().take(10).collect::<String>()
        );
        let tenant_id: String = row.get("tenant_id");
        let rule_id: String = row.get("rule_id");
        let owner_user_id: String = row.get("owner_user_id");
        let channel: String = row.get("channel");
        let observed_price_bind = if rule_type.starts_with("price_") {
            observed_text.clone()
        } else {
            None
        };
        let observed_change_bind = if rule_type.starts_with("change_") {
            observed_change
        } else {
            None
        };
        let event_id = format!("stock-alert-event-{}", Uuid::new_v4());
        let now_text = now.to_rfc3339_opts(chrono::SecondsFormat::Secs, true);

        let mut transaction = pool.begin().await?;
        let inserted = sqlx::query_scalar::<_, String>(
            r#"
            INSERT INTO stock_alert_event
                (id, tenant_id, rule_id, owner_user_id, instrument_id, rule_type,
                 threshold_bps, threshold_minor, observed_price_minor, observed_change_bps,
                 observed_volume, message, channel, status, trigger_key, triggered_at,
                 created_at, updated_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13,
                    'pending', $14, $15, $15, $15)
            ON CONFLICT (tenant_id, rule_id, trigger_key) DO NOTHING
            RETURNING id
            "#,
        )
        .bind(&event_id)
        .bind(&tenant_id)
        .bind(&rule_id)
        .bind(&owner_user_id)
        .bind(&instrument_id)
        .bind(&rule_type)
        .bind(threshold_bps)
        .bind(threshold_minor.as_deref())
        .bind(observed_price_bind)
        .bind(observed_change_bind)
        .bind(observed_volume.as_deref())
        .bind(&message)
        .bind(&channel)
        .bind(&trigger_key)
        .bind(&now_text)
        .fetch_optional(&mut *transaction)
        .await?;
        if inserted.is_some() {
            sqlx::query(
                "UPDATE stock_alert_rule SET last_triggered_at = $1, updated_at = $1 WHERE tenant_id = $2 AND id = $3",
            )
            .bind(&now_text)
            .bind(&tenant_id)
            .bind(&rule_id)
            .execute(&mut *transaction)
            .await?;
            report.triggered += 1;
        }
        transaction.commit().await?;
    }
    Ok(report)
}

fn in_cooldown(last_triggered_at: Option<&str>, cooldown_seconds: i32, now: DateTime<Utc>) -> bool {
    let Some(last) = last_triggered_at.and_then(parse_time) else {
        return false;
    };
    let elapsed = now.signed_duration_since(last).num_seconds();
    elapsed >= 0 && elapsed < i64::from(cooldown_seconds)
}

fn parse_time(value: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value)
        .ok()
        .map(|value| value.with_timezone(&Utc))
}

#[allow(clippy::too_many_arguments)]
fn evaluate_rule(
    rule_type: &str,
    threshold_bps: Option<i32>,
    threshold_minor: Option<&str>,
    observed_price: Option<i64>,
    observed_change: Option<i32>,
    observed_volume: Option<&str>,
    instrument_id: &str,
) -> Option<(bool, Option<String>, String)> {
    match rule_type {
        "price_above" | "price_below" => {
            let threshold = threshold_minor?.parse::<i64>().ok()?;
            let observed = observed_price?;
            let triggered = if rule_type == "price_above" {
                observed >= threshold
            } else {
                observed <= threshold
            };
            Some((
                triggered,
                Some(observed.to_string()),
                format!("{instrument_id} {rule_type} threshold={threshold} observed={observed}"),
            ))
        }
        "change_above" | "change_below" => {
            let threshold = threshold_bps?;
            let observed = observed_change?;
            let triggered = if rule_type == "change_above" {
                observed >= threshold
            } else {
                observed <= -threshold
            };
            Some((
                triggered,
                Some(observed.to_string()),
                format!(
                    "{instrument_id} {rule_type} threshold_bps={threshold} observed_bps={observed}"
                ),
            ))
        }
        "volume_spike" => {
            // Volume spike needs a rolling-volume baseline that is not part of
            // this pass yet; report it as unsupported instead of false-firing.
            let _ = (threshold_bps, observed_volume);
            None
        }
        _ => None,
    }
}

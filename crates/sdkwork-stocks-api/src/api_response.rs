use axum::Json;
use serde_json::{json, Value};

/// Server-owned request correlation id for the success envelope.
pub fn trace_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// `SdkWorkApiResponse` for one resource.
pub fn success_item(item: Value) -> Json<Value> {
    Json(json!({
        "code": 0,
        "data": { "item": item },
        "traceId": trace_id(),
    }))
}

/// `SdkWorkApiResponse` for a command.
pub fn success_command(resource_id: Option<String>, status: &str) -> Json<Value> {
    Json(json!({
        "code": 0,
        "data": {
            "accepted": true,
            "resourceId": resource_id,
            "status": status,
        },
        "traceId": trace_id(),
    }))
}

/// `SdkWorkApiResponse` for an offset-paged list.
pub fn success_page(items: Vec<Value>, page: i64, page_size: i64, total: i64) -> Json<Value> {
    let total_pages = if page_size <= 0 {
        0
    } else {
        (total + page_size - 1) / page_size
    };
    Json(json!({
        "code": 0,
        "data": {
            "items": items,
            "pageInfo": {
                "mode": "offset",
                "page": page,
                "pageSize": page_size,
                "totalItems": total.to_string(),
                "totalPages": total_pages,
                "hasMore": page < total_pages,
            },
        },
        "traceId": trace_id(),
    }))
}

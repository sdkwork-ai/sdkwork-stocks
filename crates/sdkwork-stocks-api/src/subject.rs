use axum::http::HeaderMap;
use sdkwork_iam_context_service::IamAppContext;
use sdkwork_iam_web_adapter::{iam_app_context_from_web_principal, IamWebRequestContextResolver};
use sdkwork_web_core::WebRequestContextResolver;

use crate::error::StocksApiError;

/// Tenant and user resolved from the trusted IAM dual-token context.
#[derive(Debug, Clone)]
pub struct RuntimeSubject {
    pub tenant_id: String,
    pub organization_id: Option<String>,
    pub user_id: String,
}

fn header_text<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

fn subject_from_iam(context: &IamAppContext) -> Result<RuntimeSubject, StocksApiError> {
    let tenant_id = context.tenant_id.trim();
    let user_id = context.user_id.trim();
    if tenant_id.is_empty() || user_id.is_empty() {
        return Err(StocksApiError::Unauthorized(
            "authenticated context is missing tenant or user identity".to_owned(),
        ));
    }
    Ok(RuntimeSubject {
        tenant_id: tenant_id.to_owned(),
        organization_id: context
            .organization_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned),
        user_id: user_id.to_owned(),
    })
}

/// Resolve the caller from `Authorization` + `Access-Token`.
///
/// The app-api surface is never anonymous. A missing/invalid pair maps to a 401
/// ProblemDetail, and the resolved tenant/user scope every watchlist query.
pub async fn subject_from_headers(
    headers: &HeaderMap,
    resolver: &IamWebRequestContextResolver,
) -> Result<RuntimeSubject, StocksApiError> {
    let auth_token = header_text(headers, "authorization").ok_or_else(|| {
        StocksApiError::Unauthorized("Authorization header is required".to_owned())
    })?;
    let access_token = header_text(headers, "access-token").ok_or_else(|| {
        StocksApiError::Unauthorized("Access-Token header is required".to_owned())
    })?;
    let principal = resolver
        .resolve_dual_token(auth_token, access_token)
        .await
        .map_err(|error| StocksApiError::Unauthorized(error.to_string()))?;
    subject_from_iam(&iam_app_context_from_web_principal(&principal))
}

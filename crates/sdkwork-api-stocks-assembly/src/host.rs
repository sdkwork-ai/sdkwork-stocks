//! Hand-authored host mount exported alongside the generated assembly contract.

use axum::Router;
use sdkwork_iam_web_adapter::IamWebRequestContextResolver;
use sdkwork_routes_stocks_app_api::{build_router as build_app_router, AppApiState};
use sdkwork_routes_stocks_open_api::{build_router as build_open_router, OpenApiState};
use sdkwork_stocks_api::store::StocksStore;

/// Shared dependency bundle for both authored surfaces.
#[derive(Clone)]
pub struct StocksApiState {
    pub store: StocksStore,
    pub resolver: IamWebRequestContextResolver,
}

/// Mount the open-api and app-api surfaces for the standalone HTTP host.
pub fn build_router(state: StocksApiState) -> Router {
    let open = build_open_router(OpenApiState {
        store: state.store.clone(),
    });
    let app = build_app_router(AppApiState {
        store: state.store,
        resolver: state.resolver,
    });
    open.merge(app)
}

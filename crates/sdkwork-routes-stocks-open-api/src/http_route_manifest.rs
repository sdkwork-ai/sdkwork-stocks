use sdkwork_web_core::{HttpMethod, HttpRoute, HttpRouteManifest};

const ROUTES: &[HttpRoute] = &[
    HttpRoute::public(
        HttpMethod::Get,
        "/open/v3/api/stocks/instruments",
        "stocks",
        "instruments.list",
    ),
    HttpRoute::public(
        HttpMethod::Get,
        "/open/v3/api/stocks/instruments/{instrumentId}",
        "stocks",
        "instruments.retrieve",
    ),
    HttpRoute::public(
        HttpMethod::Get,
        "/open/v3/api/stocks/quotes/snapshots",
        "stocks",
        "quotes.snapshots.list",
    ),
    HttpRoute::public(
        HttpMethod::Get,
        "/open/v3/api/stocks/instruments/{instrumentId}/quotes/daily",
        "stocks",
        "quotes.daily.list",
    ),
];

pub fn gateway_route_manifest() -> HttpRouteManifest {
    HttpRouteManifest::new(ROUTES)
}

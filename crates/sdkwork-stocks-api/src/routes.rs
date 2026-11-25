//! Route ownership moved to the canonical API crates.
//!
//! - Public market data: `sdkwork-routes-stocks-open-api`
//! - Authenticated watchlists/alerts: `sdkwork-routes-stocks-app-api`
//! - Mounting: `sdkwork-api-stocks-assembly`
//!
//! Do not add HTTP handlers to this crate again; the API assembly validator
//! treats authored routers outside route crates as a violation.

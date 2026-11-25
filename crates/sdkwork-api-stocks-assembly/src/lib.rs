//! API assembly for sdkwork-stocks.
//! Application bootstrap lives in `bootstrap.rs`; route inventory is in `assembly-manifest.json`.

mod bootstrap;
mod generated;
mod host;

pub use bootstrap::{assemble_api_router, mounted_route_count, ApiAssembly, ApiAssemblyContext};
pub use host::{build_router, StocksApiState};

pub fn assembly_route_count() -> usize {
    generated::ROUTE_CRATE_COUNT
}

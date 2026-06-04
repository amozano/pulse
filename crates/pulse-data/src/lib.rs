//! PULSE data layer — deterministic, cached, resilient.
//!
//! - [`query_builder`]: pure GDELT DOC query/param construction.
//! - [`normalize`]: raw GDELT JSON → canonical [`pulse_core`] models.
//! - [`store`]: DuckDB response cache + columnar article table with SQL time/geo aggregation.
//! - [`client`]: the async GDELT DOC 2.0 client over an injectable [`client::HttpFetcher`]
//!   (a `reqwest` impl for production, a fixture-backed impl for hermetic tests).

pub mod client;
pub mod errors;
pub mod normalize;
pub mod query_builder;
pub mod store;

pub use client::{
    FixtureFetcher, GdeltConfig, GdeltDocClient, HttpFetcher, HttpResponse, ReqwestFetcher,
};
pub use errors::DataError;
pub use query_builder::{build_query, window_params};
pub use store::Store;

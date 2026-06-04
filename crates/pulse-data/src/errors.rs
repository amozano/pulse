//! Error type for the data layer.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum DataError {
    #[error("empty GDELT query: CulturomicsQuery needs a topic or keywords")]
    EmptyQuery,

    #[error("GDELT DOC returned a client error (status {status}): {snippet}")]
    Response { status: u16, snippet: String },

    #[error("GDELT DOC returned non-JSON ({0})")]
    NonJson(String),

    #[error("http transport error: {0}")]
    Http(String),

    #[error(transparent)]
    Db(#[from] duckdb::Error),

    #[error(transparent)]
    Json(#[from] serde_json::Error),

    #[error(transparent)]
    Io(#[from] std::io::Error),
}

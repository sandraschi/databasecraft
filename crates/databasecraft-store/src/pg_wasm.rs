//! Browser (wasm32) stand-in for the PostgreSQL backend in `pg.rs`.
//!
//! The real backend needs TCP sockets and OS threads (`postgres`, `tokio-postgres`, `mio`),
//! none of which exist in a browser, so the `postgres` dependency is native-only. This
//! module keeps `DatabaseStore` compiling unchanged on wasm32: `connect` always fails with
//! `StoreError::Unsupported`, and since a `PgBackend` can therefore never exist, every other
//! method is statically unreachable (the `Infallible` field has no values).
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]

use crate::{QueryResult, StoreError, TableSchema};
use std::convert::Infallible;

pub struct PgBackend {
    never: Infallible,
    /// Connection description without the password, for display.
    pub label: String,
}

impl PgBackend {
    pub fn connect(_conn_str: &str) -> Result<Self, StoreError> {
        Err(StoreError::Unsupported(
            "PostgreSQL and Doltgres connections are not available in the browser build"
                .to_string(),
        ))
    }

    pub fn query(&self, _sql: &str) -> Result<QueryResult, StoreError> {
        match self.never {}
    }

    pub fn execute(&self, _sql: &str) -> Result<usize, StoreError> {
        match self.never {}
    }

    pub fn execute_params(
        &self,
        _sql: &str,
        _params: &[serde_json::Value],
    ) -> Result<usize, StoreError> {
        match self.never {}
    }

    pub fn query_params(
        &self,
        _sql: &str,
        _params: &[serde_json::Value],
    ) -> Result<QueryResult, StoreError> {
        match self.never {}
    }

    pub fn transaction(
        &self,
        _statements: &[(String, Vec<serde_json::Value>)],
    ) -> Result<Vec<usize>, (usize, StoreError)> {
        match self.never {}
    }

    pub fn insert_params(
        &self,
        _sql: &str,
        _params: &[serde_json::Value],
        _pk_col: Option<&str>,
    ) -> Result<(usize, Option<i64>), StoreError> {
        match self.never {}
    }

    pub fn check_statement(&self, _sql: &str) -> Result<bool, StoreError> {
        match self.never {}
    }

    pub fn list_tables(&self) -> Result<Vec<String>, StoreError> {
        match self.never {}
    }

    pub fn table_schema(&self, _table: &str) -> Result<TableSchema, StoreError> {
        match self.never {}
    }

    pub fn engine_info(&self) -> Result<(String, Option<String>, Option<bool>), StoreError> {
        match self.never {}
    }
}

#[cfg(feature = "cast")]
pub mod cast;
pub mod catalog;
pub mod metadata;

/// Re-exported so downstream crates can name the connection type without
/// taking a direct rusqlite dependency.
pub use rusqlite::Connection as DbConnection;

//! Per-connection database safety modes (see DESIGN_DB_MODES.md).
//!
//! Modes gate what the UI lets the user execute. They are a UX + first-layer
//! guard; PostgreSQL additionally enforces read-only server-side via
//! `default_transaction_read_only` (see `DbCapabilities::server_read_only`).

use serde::{Deserialize, Serialize};

/// Safety mode applied to a single connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DbMode {
    /// No write statements: guarded app-side (fail-closed SQL classification
    /// and, for PostgreSQL, `default_transaction_read_only = on`).
    ReadOnly,
    /// Normal read/write operation (pre-modes default). Write statements run
    /// inside an automatic transaction (`BEGIN` … `COMMIT`, rolled back on
    /// failure) whenever the driver supports transactions.
    ReadWrite,
}

impl DbMode {
    /// Short badge label.
    pub fn label(self) -> &'static str {
        match self {
            DbMode::ReadOnly => "RO",
            DbMode::ReadWrite => "RW",
        }
    }

    /// Longer label used in notices and dialogs.
    pub fn long_label(self) -> &'static str {
        match self {
            DbMode::ReadOnly => "Read-Only",
            DbMode::ReadWrite => "Read-Write",
        }
    }
}

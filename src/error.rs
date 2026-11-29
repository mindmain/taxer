//! Structured error types returned by `taxer`.

use thiserror::Error;

use crate::money::Rate;

/// Domain and validation errors produced by `taxer`.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TaxError {
    /// A monetary string could not be parsed into an exact decimal amount.
    #[error("invalid monetary amount {input:?}: {reason}")]
    InvalidMoney {
        /// Original raw string.
        input: String,
        /// Underlying parser message.
        reason: String,
    },

    /// A percentage or rate string could not be parsed into an exact decimal rate.
    #[error("invalid rate or percentage {input:?}: {reason}")]
    InvalidRate {
        /// Original raw string.
        input: String,
        /// Underlying parser message.
        reason: String,
    },

    /// A `ProfileId` failed validation (e.g. empty or containing control characters).
    #[error("invalid profile identifier {0:?}: must be non-empty and free of control characters")]
    InvalidProfileId(String),

    /// Attempted to apply a `TaxLedger` belonging to a different taxpayer profile.
    #[error("unauthorized profile access: ledger belongs to {actual:?}, expected {expected:?}")]
    UnauthorizedProfile {
        /// Profile owner bound to `TaxProfile`.
        expected: String,
        /// Profile owner bound to `TaxLedger`.
        actual: String,
    },

    /// Shareholder or partner participation shares are negative or exceed `100%` in aggregate
    /// (*Art. 5, cc. 1–2, Art. 89 & Art. 115–116 TUIR; Art. 2263 & 2468 c.c.*).
    #[error("invalid shareholder profit shares: each share must be >= 0% and total ({total}) must not exceed 100%")]
    InvalidShareholderShares {
        /// Invalid negative share or aggregate share exceeding `100%`.
        total: Rate,
    },

    /// An *ATECO* economic-activity code could not be found or lacks a single unambiguous
    /// *Regime Forfettario* profitability sector (e.g. a mixed top-level section header).
    #[error("invalid or ambiguous ATECO code {code:?}: {reason}")]
    InvalidAtecoCode {
        /// Original raw *ATECO* code supplied by the caller.
        code: String,
        /// Explanation of why resolution failed.
        reason: String,
    },

    /// Requested a built-in tax year whose statutory constants are not bundled.
    #[error("unsupported tax year {year}: built-in constants are available for 2016..=2026")]
    UnsupportedYear {
        /// Requested calendar tax year.
        year: i32,
    },
}

/// Convenience alias for `std::result::Result<T, TaxError>`.
pub type Result<T> = std::result::Result<T, TaxError>;

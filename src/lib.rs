#![forbid(unsafe_code)]
#![warn(missing_docs)]
//! # `taxer`
//!
//! Exact-arithmetic Rust library for Italian personal, freelance, partnership, corporate,
//! VAT (*IVA*), and Modello F24 taxation across `2016..=2026`.

pub mod constants;
pub mod error;
pub mod money;

pub use constants::{
    AdvanceConstants, CorporateConstants, CostDeductibilityConstants, DirectorConstants,
    IrapConstants, IresConstants, IrpefCreditConstants, ShellAssetCoefficients,
    ShellCompanyConstants, VatConstants, YearConstants, CONSTANTS_2016, CONSTANTS_2017,
    CONSTANTS_2018, CONSTANTS_2019, CONSTANTS_2020, CONSTANTS_2021, CONSTANTS_2022,
    CONSTANTS_2023, CONSTANTS_2024, CONSTANTS_2025, CONSTANTS_2026, CORPORATE_ADVANCE_CONSTANTS,
    CORPORATE_CONSTANTS_2025, CORPORATE_CONSTANTS_2026, ENPAM_2026, MAX_SUPPORTED_YEAR,
    MIN_SUPPORTED_YEAR,
};
pub use error::{Result, TaxError};
pub use money::{Money, Rate};

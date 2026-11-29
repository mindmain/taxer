#![forbid(unsafe_code)]
#![warn(missing_docs)]
//! # `taxer`
//!
//! Exact-arithmetic Rust library for Italian personal, freelance, partnership, corporate,
//! VAT (*IVA*), and Modello F24 taxation across `2016..=2026`.

pub mod constants;
pub mod corporate;
pub mod engine;
pub mod error;
pub mod money;
pub mod profile;
pub mod social_security;

pub use constants::{
    AdvanceConstants, CorporateConstants, CostDeductibilityConstants, DirectorConstants,
    IrapConstants, IresConstants, IrpefCreditConstants, ShellAssetCoefficients,
    ShellCompanyConstants, VatConstants, YearConstants, CONSTANTS_2016, CONSTANTS_2017,
    CONSTANTS_2018, CONSTANTS_2019, CONSTANTS_2020, CONSTANTS_2021, CONSTANTS_2022,
    CONSTANTS_2023, CONSTANTS_2024, CONSTANTS_2025, CONSTANTS_2026, CORPORATE_ADVANCE_CONSTANTS,
    CORPORATE_CONSTANTS_2025, CORPORATE_CONSTANTS_2026, ENPAM_2026, MAX_SUPPORTED_YEAR,
    MIN_SUPPORTED_YEAR,
};
pub use corporate::{
    BusinessCostItem, CorporateEntityKind, CorporateInput, CorporateLedger, CorporateProfile,
    CorporateReport, CorporateTaxCalculator, CostAdjustmentBreakdown, DirectorBreakdown,
    DirectorCompensation, InpsSrlBasePolicy, IrapBreakdown, IrapSector, IresBreakdown,
    IresPremialeCompliance, RolBreakdown, RolCarryover, Shareholder, ShareholderBreakdown,
    ShareholderRole, ShellAsset, ShellAssetCategory, ShellCompanyBreakdown, ShellCompanyInput,
    VehicleCategory,
};
pub use engine::{
    compute_irpef, BracketBreakdown, FlatRateBreakdown, InvestmentBreakdown, InvestmentItem,
    IrpefBreakdown, LossCarryover, PaymentSchedule, TaxCredit, TaxLedger, TaxReport, YearInput,
};
pub use error::{Result, TaxError};
pub use money::{Money, Rate};
pub use profile::{
    ActivitySector, FlatRateSettings, InpsDiscount, ProfileId, SocialSecurityFund,
    SocialSecuritySettings, TaxProfile, TaxRegime,
};
pub use social_security::{
    compute_social_security, ComplementaryCalculator, InpsIvsCalculator, InpsSeparateCalculator,
    ProfessionalFundCalculator, SingleRateCalculator, SocialSecurityBreakdown,
    SocialSecurityCalculator,
};

/// Common trait for any tax profile or custom calculator producing a [`TaxReport`].
pub trait TaxCalculator {
    /// Computes a [`TaxReport`] for `year` from gross `revenue` alone.
    ///
    /// # Errors
    ///
    /// Returns [`TaxError`] if `year` is unsupported.
    fn calculate_revenue(&self, year: i32, revenue: Money) -> Result<TaxReport>;

    /// Computes a [`TaxReport`] for `year` from a full [`YearInput`].
    ///
    /// # Errors
    ///
    /// Returns [`TaxError`] if `year` is unsupported or profile ownership fails.
    fn calculate(&self, year: i32, input: &YearInput) -> Result<TaxReport>;
}

impl TaxCalculator for TaxProfile {
    fn calculate_revenue(&self, year: i32, revenue: Money) -> Result<TaxReport> {
        Self::calculate_revenue(self, year, revenue)
    }

    fn calculate(&self, year: i32, input: &YearInput) -> Result<TaxReport> {
        Self::calculate(self, year, input)
    }
}

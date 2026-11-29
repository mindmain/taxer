#![forbid(unsafe_code)]
#![warn(missing_docs)]
//! # `taxer`
//!
//! Minimal, pure-Rust library for **Italian personal, freelance, partnership, and corporate taxation**
//! across the **10+ year statutory window `2016..=2026`**:
//! - **Individuals & Freelancers ([`TaxProfile`])**: flat-rate (*Regime Forfettario*), progressive
//!   *IRPEF* (*Regime Ordinario* 5-, 4-, and 3-bracket eras), *INPS* & professional *Casse* (`2016..=2026`),
//!   financial investments (*Quadri RT, Crypto, RM, RL, RW & IVAFE*), and *Saldo e Acconto*.
//! - **Companies & Partnerships ([`CorporateProfile`])**: *S.r.l.*, *S.p.A.*, Holdings (*PEX* `95%`),
//!   *Art. 115/116* Transparent *S.r.l.*, *S.n.c.*, *S.a.s.* (*Art. 8 c. 2* loss shift), *Studi Associati*,
//!   *IRES* (`27.50%` in 2016 -> `24%` in `2017..=2026`, 2025 *IRES Premiale* `20%`, shell companies),
//!   *IRAP* `2016..=2026`, *Art. 96* *ROL*, *Art. 84* `80%/100%` loss carryovers, director compensation &
//!   *Doppia Contribuzione INPS*, and *TUIR* partial cost deductibility (*variazioni in aumento*).
//! - **Invoices, VAT (*IVA*) & Unified Modello F24 ([`vat`])**: active/passive invoice evaluation
//!   (*Art. 19-bis1* objective VAT detractability + *Art. 99 c. 1 TUIR* non-detracted VAT cost capitalization),
//!   monthly & quarterly *LIPE* liquidations (`25.82 €` `2016..=2023` -> `100.00 €` `2024..=2026`), `88%` Dec 27
//!   *Acconto IVA*, and complete chronological F24 schedules (`Erario`, `Regioni`, `INPS`).
//! - **Multi-Year Engine ([`multi_year`])**: runs `2016..=2026` archives or recent `N`-year windows
//!   (e.g. last 5 years out of 10), propagating ledgers and advances automatically while emitting
//!   [`SimulationWarning`]s if intermediate years are missing.
//!
//! All statutory rates, brackets, profitability coefficients, and contribution thresholds for
//! **`2016..=2026`** are compiled directly into Rust constants (see [`constants`]) — no CLI,
//! no external configuration files, and no floating-point rounding errors.
//!
//! ## Quick Start
//!
//! Configure a [`TaxProfile`] once, pass the annual turnover (*fatturato*) or a [`YearInput`],
//! and receive the full [`TaxReport`]:
//!
//! ```rust
//! use taxer::{ActivitySector, Money, SocialSecurityFund, TaxProfile};
//!
//! // 1. Freelancer under Regime Forfettario (78% profitability, 5% startup) + INPS Gestione Separata
//! let profile = TaxProfile::flat_rate(ActivitySector::Professional)
//!     .startup(true)
//!     .social_security(SocialSecurityFund::InpsSeparate);
//!
//! // 2. Compute everything from €50,000 collected revenue in 2025
//! let report = profile.calculate_revenue(2025, Money::from_euros(50_000))?;
//!
//! assert_eq!(report.taxable_income, Money::from_euros(39_000));
//! assert_eq!(report.income_tax, Money::from_euros(1_950));              // 5% of €39,000
//! assert_eq!(report.social_security_due, Money::from_cents(1_016_730)); // €10,167.30 INPS
//! assert_eq!(report.payment_schedule.balance_due, Money::from_euros(1_950));
//! assert_eq!(report.payment_schedule.first_advance_installment, Money::from_euros(975));  // 50% June
//! assert_eq!(report.payment_schedule.second_advance_installment, Money::from_euros(975)); // 50% Nov
//! # Ok::<(), taxer::TaxError>(())
//! ```
//!
//! ## Ordinary *IRPEF* & Investments Example
//!
//! ```rust
//! use taxer::{InvestmentItem, Money, TaxCredit, TaxProfile, YearInput};
//!
//! let profile = TaxProfile::ordinary();
//! let report = profile.calculate(
//!     2025,
//!     &YearInput {
//!         revenue: Money::from_euros(35_000),
//!         tax_credits: vec![TaxCredit::healthcare(Money::from_cents(112_911))], // €1,129.11 - €129.11 = €1,000 * 19% = €190
//!         investments: vec![InvestmentItem::CapitalGainRt {
//!             amount: Money::from_euros(1_000),
//!             white_list: true, // Italian BTP: 48.08% base * 26% = €125.01 (~12.5%)
//!         }],
//!         ..Default::default()
//!     },
//! )?;
//!
//! assert_eq!(report.income_tax, Money::from_euros(8_700));
//! assert_eq!(report.investment_tax, Money::from_cents(12_501)); // €125.01 (balance-only, 0 € advance)
//! assert_eq!(report.payment_schedule.next_year_advance_total, Money::from_euros(8_700));
//! # Ok::<(), taxer::TaxError>(())
//! ```
//!
//! ## Corporate *S.r.l.* (*IRES*, *IRAP*, Director & Dividends) Example
//!
//! ```rust
//! use taxer::{
//!     CorporateInput, CorporateProfile, DirectorCompensation, Money, Rate, Shareholder,
//! };
//!
//! let srl = CorporateProfile::srl()
//!     .profit_distribution_rate(Rate::ONE_HUNDRED_PERCENT)
//!     .add_shareholder(Shareholder::individual("Founder", Rate::ONE_HUNDRED_PERCENT));
//!
//! let report = srl.calculate(
//!     2026,
//!     &CorporateInput {
//!         revenue: Money::from_euros(250_000),
//!         deductible_operating_costs: Money::from_euros(70_000),
//!         permanent_staff_cost: Money::from_euros(40_000),
//!         directors: vec![DirectorCompensation::uncovered(Money::from_euros(30_000))],
//!         ..Default::default()
//!     },
//! )?;
//!
//! assert_eq!(report.irap.net_tax, Money::from_euros(5_148));            // 3.90% on (€140,000 - €8,000 Art. 11 c. 4-bis deduction)
//! assert_eq!(report.ires.net_tax, Money::from_cents(2_471_856));        // 24% IRES after €30,000 + €7,006 company INPS
//! assert_eq!(report.shareholders[0].dividend_tax, Money::from_cents(1_901_313)); // 26% withholding on €73,127.44 net profit
//! # Ok::<(), taxer::TaxError>(())
//! ```

pub mod constants;
pub mod corporate;
pub mod engine;
pub mod error;
pub mod money;
pub mod multi_year;
pub mod profile;
pub mod social_security;
pub mod vat;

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
pub use multi_year::{
    CorporateMultiYearReport, CorporateYearEntry, CorporateYearOutcome, PersonalMultiYearReport,
    PersonalYearEntry, PersonalYearOutcome, SimulationWarning,
};
pub use profile::{
    ActivitySector, FlatRateSettings, InpsDiscount, ProfileId, SocialSecurityFund,
    SocialSecuritySettings, TaxProfile, TaxRegime,
};
pub use social_security::{
    compute_social_security, ComplementaryCalculator, InpsIvsCalculator, InpsSeparateCalculator,
    ProfessionalFundCalculator, SingleRateCalculator, SocialSecurityBreakdown,
    SocialSecurityCalculator,
};
pub use vat::{
    build_corporate_f24_schedule, build_personal_f24_schedule, compute_invoices_and_vat,
    evaluate_passive_invoice, ActiveInvoice, EvaluatedPassiveInvoice, ExpenseCategory, F24LineItem,
    F24PaymentEvent, F24Schedule, F24Section, InvoiceAggregation, PassiveInvoice, VatAnnualReport,
    VatPeriodLiquidation, VatPeriodicity, VatRate,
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

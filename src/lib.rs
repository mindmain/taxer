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
//! - **Invoices, VAT (*IVA*), Electronic-Invoice Stamp Duty & Unified Modello F24 ([`vat`])**: active/passive
//!   invoice & `TD04`/`TD08` credit-note evaluation (*Art. 19-bis1* objective VAT detractability + *Art. 99 c. 1 TUIR*
//!   non-detracted VAT cost capitalization), electronic-invoice virtual stamp duty (*Imposta di bollo* `2.00 €`
//!   above `77.47 €`, codes `2521..2524` / `2501`, `250 €` / `5,000 €` cumulative deferral, *Risposta AdE 428/2022*),
//!   monthly & quarterly *LIPE* liquidations (`25.82 €` `2016..=2023` -> `100.00 €` `2024..=2027`), `88%` Dec 27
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

pub mod ateco;
pub mod constants;
pub mod corporate;
pub mod engine;
pub mod error;
pub mod money;
pub mod multi_year;
pub mod profile;
pub mod social_security;
pub mod vat;

pub use ateco::{
    lookup_ateco, lookup_ateco_for_year, normalize_ateco_code, resolve_ateco_for_year,
    search_ateco, AtecoEntry, AtecoLevel, AtecoSectorGroup, AtecoVersion, AtecoYearResolution,
    STATUTORY_ATECO_SECTORS,
};

pub use constants::{
    AdvanceConstants, CorporateConstants, CostDeductibilityConstants, DirectorConstants,
    IrapConstants, IresConstants, IrpefCreditConstants, ShellAssetCoefficients,
    ShellCompanyConstants, StampDutyScheduleRegime, VatConstants, YearConstants,
    CASSA_FORENSE_2027, CONSTANTS_2016, CONSTANTS_2017, CONSTANTS_2018, CONSTANTS_2019,
    CONSTANTS_2020, CONSTANTS_2021, CONSTANTS_2022, CONSTANTS_2023, CONSTANTS_2024,
    CONSTANTS_2025, CONSTANTS_2026, CONSTANTS_2027, CORPORATE_ADVANCE_CONSTANTS,
    CORPORATE_CONSTANTS_2025, CORPORATE_CONSTANTS_2026, CORPORATE_CONSTANTS_2027, ENPAM_2026,
    LATEST_FINALIZED_YEAR, MAX_FORECAST_YEARS_AHEAD, MAX_SUPPORTED_YEAR, MIN_SUPPORTED_YEAR,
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
    build_corporate_f24_schedule, build_personal_f24_schedule,
    build_personal_f24_schedule_with_constants, compute_invoices_and_vat,
    compute_invoices_and_vat_with_constants, evaluate_active_stamp_duty, evaluate_passive_invoice,
    ActiveInvoice, EvaluatedPassiveInvoice, ExpenseCategory, F24LineItem, F24PaymentEvent,
    F24Schedule, F24Section, InvoiceAggregation, PassiveInvoice, StampDutyLiquidation,
    StampDutyMode, VatAnnualReport, VatPeriodLiquidation, VatPeriodicity, VatRate,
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

#[cfg(test)]
mod tests {
    use super::*;

    // =========================================================================
    // 1. Regime Forfettario & Saldo/Acconto Statutory Scenarios
    // =========================================================================

    #[test]
    fn forfettario_startup_professional_with_inps_separate_and_50_50_advance() -> Result<()> {
        let profile = TaxProfile::flat_rate(ActivitySector::Professional)
            .startup(true)
            .activity_start_year(2024)
            .social_security(SocialSecurityFund::InpsSeparate);

        let report = profile.calculate(
            2025,
            &YearInput {
                revenue: Money::from_euros(50_000),
                deducted_contributions: Money::from_euros(3_500),
                investments: vec![
                    InvestmentItem::CapitalGainRt {
                        amount: Money::from_euros(1_200),
                        white_list: true, // €576.96 * 26% = €150.01 (saldo-only)
                    },
                    InvestmentItem::ForeignBankAccount {
                        average_balance: Money::from_euros(6_000), // > €5,000 -> €34.20 IVAFE (<= €51.65 -> €0 advance, RW required)
                        peak_value: Money::from_euros(9_000),
                    },
                ],
                ..Default::default()
            },
        )?;

        assert_eq!(report.taxable_income.format_fixed2(), "35500.00");
        assert_eq!(report.income_tax.format_fixed2(), "1775.00");
        assert_eq!(report.investment_tax.format_fixed2(), "184.21");
        assert_eq!(report.total_tax.format_fixed2(), "1959.21");
        assert_eq!(report.social_security_due.format_fixed2(), "10167.30");
        assert!(report.investments.rw_monitoring_required);

        // Statutory Saldo e Acconto:
        // Balance = €1,959.21; Next-year advance = ONLY €1,775.00 Forfettario (50% June / 50% Nov),
        // because €150.01 RT is saldo-only and €34.20 IVAFE <= €51.65 threshold!
        assert_eq!(report.payment_schedule.balance_due.format_fixed2(), "1959.21");
        assert_eq!(
            report.payment_schedule.next_year_advance_total.format_fixed2(),
            "1775.00"
        );
        assert_eq!(
            report
                .payment_schedule
                .first_advance_installment
                .format_fixed2(),
            "887.50"
        );
        assert_eq!(
            report
                .payment_schedule
                .second_advance_installment
                .format_fixed2(),
            "887.50"
        );
        assert_eq!(
            report.payment_schedule.june_tax_payment.format_fixed2(),
            "2846.71"
        );
        Ok(())
    }

    #[test]
    fn forfettario_classic_commercialista_ordinary_15_with_prior_advances() -> Result<()> {
        let profile = TaxProfile::flat_rate(ActivitySector::Professional)
            .social_security(SocialSecurityFund::InpsSeparate);

        let report = profile.calculate(
            2025,
            &YearInput {
                revenue: Money::from_euros(30_000),
                deducted_contributions: Money::from_euros(6_100),
                advances_paid: Money::from_euros(2_000),
                ..Default::default()
            },
        )?;

        assert_eq!(report.taxable_income.format_fixed2(), "17300.00");
        assert_eq!(report.income_tax.format_fixed2(), "2595.00");
        assert_eq!(report.social_security_due.format_fixed2(), "6100.38");
        assert_eq!(report.payment_schedule.balance_due.format_fixed2(), "595.00");
        assert_eq!(
            report.payment_schedule.next_year_advance_total.format_fixed2(),
            "2595.00"
        );
        assert_eq!(
            report
                .payment_schedule
                .first_advance_installment
                .format_fixed2(),
            "1297.50"
        );
        assert_eq!(
            report.payment_schedule.june_tax_payment.format_fixed2(),
            "1892.50"
        );
        Ok(())
    }

    #[test]
    fn forfettario_de_minimis_advance_exemption_and_single_november_installment() -> Result<()> {
        // Case A: Tax <= €51.65 -> €0.00 next-year advance!
        let merchant = TaxProfile::flat_rate(ActivitySector::WholesaleAndRetail)
            .startup(true)
            .activity_start_year(2024)
            .social_security(SocialSecurityFund::InpsMerchants)
            .flat_rate_inps_discount(true);

        let r_exempt = merchant.calculate(
            2026,
            &YearInput {
                revenue: Money::from_euros(9_500),               // * 40% = €3,800
                deducted_contributions: Money::from_euros(2_900), // -> €900 * 5% = €45.00 (<= €51.65!)
                ..Default::default()
            },
        )?;
        assert_eq!(r_exempt.income_tax.format_fixed2(), "45.00");
        assert_eq!(r_exempt.social_security_due.format_fixed2(), "3000.17");
        assert_eq!(r_exempt.payment_schedule.next_year_advance_total, Money::ZERO);
        assert_eq!(r_exempt.payment_schedule.june_tax_payment.format_fixed2(), "45.00");
        assert_eq!(r_exempt.payment_schedule.november_tax_payment, Money::ZERO);

        // Case B: €51.65 < Tax <= €206.00 -> 100% single installment in November!
        let surveyor = TaxProfile::flat_rate(ActivitySector::ConstructionAndRealEstate)
            .startup(true)
            .activity_start_year(2025)
            .social_security(SocialSecurityFund::Cipag);

        let r_single = surveyor.calculate(
            2025,
            &YearInput {
                revenue: Money::from_euros(6_000),               // * 86% = €5,160
                deducted_contributions: Money::from_euros(1_200), // -> €3,960 * 5% = €198.00
                ..Default::default()
            },
        )?;
        assert_eq!(r_single.income_tax.format_fixed2(), "198.00");
        assert_eq!(r_single.payment_schedule.first_advance_installment, Money::ZERO);
        assert_eq!(
            r_single
                .payment_schedule
                .second_advance_installment
                .format_fixed2(),
            "198.00"
        );
        // CIPAG 2025: min subj €4,205 + min integ €1,940 (vs €300 billed on €6,000 * 5%) = €6,145;
        // deductible = €4,205 + (€1,940 - €300 unrecovered min integ) = €5,845.00!
        assert_eq!(r_single.social_security_due.format_fixed2(), "6145.00");
        assert_eq!(
            r_single.deductible_social_security.format_fixed2(),
            "5845.00"
        );
        Ok(())
    }

    #[test]
    fn forfettario_85k_transitional_vs_100k_immediate_retroactive_irpef_exit() -> Result<()> {
        // 1) €92,000 (85k < rev <= 100k): stays in Forfettario for 2025, exits Jan 1, 2026.
        let agent = TaxProfile::flat_rate(ActivitySector::CommerceIntermediaries)
            .social_security(SocialSecurityFund::InpsMerchants);
        let r92 = agent.calculate(
            2025,
            &YearInput {
                revenue: Money::from_euros(92_000),
                deducted_contributions: Money::from_euros(9_500),
                advances_paid: Money::from_euros(6_000),
                ..Default::default()
            },
        )?;
        let fr92 = r92
            .flat_rate
            .ok_or_else(|| TaxError::InvalidProfileId("missing fr".to_owned()))?;
        assert!(fr92.exceeds_revenue_cap);
        assert!(!fr92.immediate_ordinary_exit);
        assert_eq!(r92.income_tax.format_fixed2(), "7131.00");
        assert_eq!(r92.social_security_due.format_fixed2(), "13986.75");

        // 2) €105,000 (> 100k in 2026): immediate retroactive exit to 2026 Ordinary IRPEF!
        let craft = TaxProfile::flat_rate(ActivitySector::OtherActivities);
        let r105 = craft.calculate(
            2026,
            &YearInput {
                revenue: Money::from_euros(105_000),
                deducted_contributions: Money::from_euros(12_000),
                ..Default::default()
            },
        )?;
        let fr105 = r105
            .flat_rate
            .ok_or_else(|| TaxError::InvalidProfileId("missing fr".to_owned()))?;
        assert!(fr105.exceeds_revenue_cap);
        assert!(fr105.immediate_ordinary_exit);
        assert!(r105.ordinary_irpef.is_some());
        // €93,000 taxable in 2026 IRPEF: 6,440 + 7,260 + (43,000 * 43% = 18,490) = €32,190.00!
        assert_eq!(r105.income_tax.format_fixed2(), "32190.00");
        Ok(())
    }

    // =========================================================================
    // 2. INPS & Professional Casse 2025/2026 Circular Scenarios
    // =========================================================================

    #[test]
    fn inps_2026_separate_and_merchants_updated_circular_caps() -> Result<()> {
        // Circolare INPS n. 8/2026: Gestione Separata 2026 cap = €122,295 -> €31,882.31
        let sep = TaxProfile::ordinary().social_security(SocialSecurityFund::InpsSeparate);
        let r_sep = sep.calculate(
            2026,
            &YearInput {
                revenue: Money::from_euros(135_000),
                deducted_contributions: Money::from_euros(25_000),
                ..Default::default()
            },
        )?;
        assert_eq!(r_sep.social_security_due.format_fixed2(), "31882.31");
        assert_eq!(r_sep.income_tax.format_fixed2(), "39500.00");

        // Circolare INPS n. 14/2026: Merchants pre-1996 cap = €93,707, surcharge > €56,224
        let merch = TaxProfile::ordinary()
            .social_security(SocialSecurityFund::InpsMerchants)
            .pre_1996_seniority(true);
        let r_merch = merch.calculate(
            2026,
            &YearInput {
                revenue: Money::from_euros(100_000),
                deducted_contributions: Money::from_euros(20_000),
                ..Default::default()
            },
        )?;
        assert_eq!(r_merch.social_security_due.format_fixed2(), "23321.75");
        assert_eq!(r_merch.income_tax.format_fixed2(), "26600.00");
        Ok(())
    }

    #[test]
    fn inps_discounts_non_cumulable_and_2025_first_enrollment_merchant_rule() -> Result<()> {
        // Artisan €60k * 40% = €24,000 with -35% Forfettario discount (€3,744.00) + €7.44 non-reducible maternity = €3,751.44
        let artisan = TaxProfile::flat_rate(ActivitySector::WholesaleAndRetail)
            .social_security(SocialSecurityFund::InpsArtisans)
            .flat_rate_inps_discount(true);
        let r_art = artisan.calculate(
            2025,
            &YearInput {
                revenue: Money::from_euros(60_000),
                deducted_contributions: Money::from_euros(4_000),
                ..Default::default()
            },
        )?;
        assert_eq!(r_art.total_tax.format_fixed2(), "3000.00");
        assert_eq!(r_art.social_security_due.format_fixed2(), "3751.44");

        // Ordinary regime ignores FlatRate35Percent discount automatically (€5,760.00 + €7.44 maternity = €5,767.44)!
        let ord_artisan = TaxProfile::ordinary()
            .social_security(SocialSecurityFund::InpsArtisans)
            .flat_rate_inps_discount(true);
        let r_ord = ord_artisan.calculate_revenue(2025, Money::from_euros(24_000))?;
        assert_eq!(r_ord.social_security_due.format_fixed2(), "5767.44");

        // Circ. INPS 83/2025: 2025 First-Enrollment -50% on Merchant €18,555 minimale:
        // 50% of 24% IVS (€2,226.60) + 100% of 0.48% indennizzo (€89.06) + 100% of €7.44 maternity = €2,323.10!
        let new_merch = TaxProfile::flat_rate(ActivitySector::WholesaleAndRetail)
            .social_security(SocialSecurityFund::InpsMerchants)
            .inps_discount(InpsDiscount::FirstEnrollment2025FiftyPercent);
        let r_new = new_merch.calculate_revenue(2025, Money::from_euros(30_000))?;
        assert_eq!(r_new.social_security_due.format_fixed2(), "2323.10");
        Ok(())
    }

    #[test]
    fn casse_2026_cassa_forense_17_percent_enpam_quota_a_and_inarcassa() -> Result<()> {
        // 2026 Cassa Forense ordinary lawyer: €80k gross fees, €20k studio expenses -> €60k net income.
        // Subjective = 17% of €60k (€10,200 deductible); Integrative = 4% of €80k gross turnover (€3,200).
        let lawyer = TaxProfile::ordinary().social_security(SocialSecurityFund::CassaForense);
        let r_law = lawyer.calculate(
            2026,
            &YearInput {
                revenue: Money::from_euros(80_000),
                deductions: Money::from_euros(20_000),
                deducted_contributions: Money::from_euros(8_500),
                ..Default::default()
            },
        )?;
        assert_eq!(r_law.taxable_income.format_fixed2(), "51500.00");
        assert_eq!(r_law.income_tax.format_fixed2(), "14345.00");
        assert_eq!(r_law.social_security_due.format_fixed2(), "13400.00");
        assert_eq!(r_law.deductible_social_security.format_fixed2(), "10200.00");

        // ENPAM physician (€50k * 78% = €39,000 base):
        // Quota A = €1,961.56 (covers first €10,059.28); Quota B = 19.5% on (€39,000 - €10,059.28 = €28,940.72) = €5,643.44;
        // 0% integrative -> Total = Deductible = €7,605.00!
        let doctor = TaxProfile::flat_rate(ActivitySector::Professional)
            .social_security(SocialSecurityFund::Enpam);
        let r_doc = doctor.calculate_revenue(2025, Money::from_euros(50_000))?;
        assert_eq!(r_doc.social_security_due.format_fixed2(), "7605.00");
        assert_eq!(r_doc.deductible_social_security.format_fixed2(), "7605.00");

        // 2026 Inarcassa startup engineer with low turnover (€15k -> €11.7k base):
        // Subj = min €2,785; Integ = max(€15k * 4% = €600, €850 min) = €850 (€250 unrecovered is deductible!).
        let eng = TaxProfile::flat_rate(ActivitySector::Professional)
            .startup(true)
            .activity_start_year(2025)
            .social_security(SocialSecurityFund::Inarcassa);
        let r_eng = eng.calculate(
            2026,
            &YearInput {
                revenue: Money::from_euros(15_000),
                deducted_contributions: Money::from_euros(2_750),
                ..Default::default()
            },
        )?;
        assert_eq!(r_eng.income_tax.format_fixed2(), "448.00");
        assert_eq!(r_eng.social_security_due.format_fixed2(), "3635.00");
        assert_eq!(r_eng.deductible_social_security.format_fixed2(), "3035.00");
        Ok(())
    }

    // =========================================================================
    // 3. Ordinary IRPEF 2025 vs 2026, Art. 13 Credits & Complementary Pension
    // =========================================================================

    #[test]
    fn irpef_2025_employee_art13_trunc4_tax_wedge_healthcare_and_incapienza() -> Result<()> {
        let emp = TaxProfile::ordinary();
        let r30 = emp.calculate(
            2025,
            &YearInput {
                revenue: Money::from_euros(30_000),
                tax_credits: vec![
                    TaxCredit::employment_income(Money::from_euros(30_000), 365, true), // €1,801.19
                    TaxCredit::employee_tax_wedge(Money::from_euros(30_000), 365),      // €1,000.00
                    TaxCredit::healthcare(Money::from_euros(850)),                      // €136.97
                ],
                ..Default::default()
            },
        )?;
        assert_eq!(r30.income_tax.format_fixed2(), "4201.84");

        // Low-income incapienza floor (€9,000 -> €2,070 gross IRPEF vs €2,107 credits -> €0.00 net tax)
        let r9 = emp.calculate(
            2025,
            &YearInput {
                revenue: Money::from_euros(9_000),
                tax_credits: vec![
                    TaxCredit::employment_income(Money::from_euros(9_000), 365, true), // €1,955.00
                    TaxCredit::healthcare(Money::from_cents(92_911)),                  // €152.00
                ],
                ..Default::default()
            },
        )?;
        assert_eq!(r9.income_tax, Money::ZERO);
        assert_eq!(r9.payment_schedule.next_year_advance_total, Money::ZERO);
        Ok(())
    }

    #[test]
    fn complementary_pension_cap_2025_vs_2026_and_irpef_single_advance() -> Result<()> {
        let profile =
            TaxProfile::ordinary().social_security(SocialSecurityFund::ComplementaryPension);
        let input = YearInput {
            revenue: Money::from_euros(48_000),
            complementary_pension_contributions: Money::from_euros(6_000),
            ..Default::default()
        };

        // 2025: capped at €5,164.57 -> taxable €42,835.43 -> 35% middle bracket -> €11,632.40
        let r25 = profile.calculate(2025, &input)?;
        assert_eq!(r25.deductible_social_security.format_fixed2(), "5164.57");
        assert_eq!(r25.income_tax.format_fixed2(), "11632.40");

        // 2026: capped at €5,300.00 (L. 199/2025) -> taxable €42,700.00 -> 33% middle bracket -> €11,291.00
        let r26 = profile.calculate(2026, &input)?;
        assert_eq!(r26.deductible_social_security.format_fixed2(), "5300.00");
        assert_eq!(r26.income_tax.format_fixed2(), "11291.00");

        // Ordinary IRPEF single-installment advance (€51.65 < €230 < €257.52) + RT zero-advance separation
        let r_single = TaxProfile::ordinary().calculate(
            2026,
            &YearInput {
                revenue: Money::from_euros(30_000), // €7,100 gross IRPEF in 2026
                tax_credits: vec![TaxCredit::fixed(Money::from_euros(6_870))], // -> €230 net IRPEF
                investments: vec![InvestmentItem::CapitalGainRt {
                    amount: Money::from_euros(2_000), // -> €520 RT (saldo-only!)
                    white_list: false,
                }],
                ..Default::default()
            },
        )?;
        assert_eq!(r_single.total_tax.format_fixed2(), "750.00");
        assert_eq!(
            r_single
                .payment_schedule
                .next_year_advance_total
                .format_fixed2(),
            "230.00"
        );
        assert_eq!(r_single.payment_schedule.first_advance_installment, Money::ZERO);
        assert_eq!(
            r_single
                .payment_schedule
                .second_advance_installment
                .format_fixed2(),
            "230.00"
        );
        assert_eq!(
            r_single.payment_schedule.june_tax_payment.format_fixed2(),
            "750.00"
        );
        Ok(())
    }

    // =========================================================================
    // 4. Financial Investments, Crypto 2025 vs 2026, RW/IVAFE & FIFO Carryover
    // =========================================================================

    #[test]
    fn mixed_rt_whitelist_sterilization_ucits_asymmetry_and_fifo_expiry() -> Result<()> {
        let inv = TaxProfile::investment_only();

        // Mixed RT portfolio: +€3k stock - €500 ETC + €2k BTP (48.08%) - €1k OAT (48.08%) = €2,980.80 -> €775.01
        let mixed = inv.calculate(
            2025,
            &YearInput {
                investments: vec![
                    InvestmentItem::CapitalGainRt {
                        amount: Money::from_euros(3_000),
                        white_list: false,
                    },
                    InvestmentItem::CapitalGainRt {
                        amount: Money::from_euros(-500),
                        white_list: false,
                    },
                    InvestmentItem::CapitalGainRt {
                        amount: Money::from_euros(2_000),
                        white_list: true,
                    },
                    InvestmentItem::CapitalGainRt {
                        amount: Money::from_euros(-1_000),
                        white_list: true,
                    },
                ],
                ..Default::default()
            },
        )?;
        assert_eq!(mixed.investments.rt_taxable_base.format_fixed2(), "2980.80");
        assert_eq!(mixed.investments.rt_tax.format_fixed2(), "775.01");
        assert_eq!(mixed.payment_schedule.next_year_advance_total, Money::ZERO);

        // FIFO 4-year carryover & N+4 expiry boundary in 2026
        let ledger = TaxLedger {
            owner_id: None,
            rt_losses: vec![
                LossCarryover {
                    origin_year: 2021,
                    residual: Money::from_euros(900),
                    expiry_year: 2025, // expired in 2026!
                },
                LossCarryover {
                    origin_year: 2022,
                    residual: Money::from_euros(1_100),
                    expiry_year: 2026, // last usable year
                },
                LossCarryover {
                    origin_year: 2024,
                    residual: Money::from_euros(800),
                    expiry_year: 2028,
                },
            ],
            crypto_losses: Vec::new(),
            advances_paid: Default::default(),
            scheduled_advances: Default::default(),
            ..Default::default()
        };
        let fifo = inv.calculate(
            2026,
            &YearInput {
                investments: vec![InvestmentItem::CapitalGainRt {
                    amount: Money::from_euros(1_500),
                    white_list: false,
                }],
                ledger,
                ..Default::default()
            },
        )?;
        assert_eq!(fifo.total_tax, Money::ZERO);
        assert_eq!(
            fifo.updated_ledger.available_rt_losses(2026).format_fixed2(),
            "400.00"
        );
        Ok(())
    }

    #[test]
    fn crypto_2025_26_percent_vs_2026_33_percent_and_basket_isolation() -> Result<()> {
        let inv = TaxProfile::investment_only();

        // 2025: €1,000 crypto gain @ 26% = €260.00, while -€1,000 stock loss CANNOT offset crypto!
        let r25 = inv.calculate(
            2025,
            &YearInput {
                investments: vec![
                    InvestmentItem::CryptoGainRt {
                        amount: Money::from_euros(1_000),
                    },
                    InvestmentItem::CapitalGainRt {
                        amount: Money::from_euros(-1_000),
                        white_list: false,
                    },
                ],
                ..Default::default()
            },
        )?;
        assert_eq!(r25.investments.crypto_tax.format_fixed2(), "260.00");
        assert_eq!(
            r25.updated_ledger.available_rt_losses(2025).format_fixed2(),
            "1000.00"
        );

        // 2026: €1,000 crypto gain @ 33% = €330.00!
        let r26 = inv.calculate(
            2026,
            &YearInput {
                investments: vec![InvestmentItem::CryptoGainRt {
                    amount: Money::from_euros(1_000),
                }],
                ..Default::default()
            },
        )?;
        assert_eq!(r26.investments.crypto_tax.format_fixed2(), "330.00");
        Ok(())
    }

    #[test]
    fn rw_monitoring_ivafe_thresholds_non_harmonized_etf_and_owner_isolation() -> Result<()> {
        let inv = TaxProfile::investment_only();

        // Sub-€15k foreign securities (€8k) still require RW monitoring; exact €5k bank average is exempt from €34.20 IVAFE!
        let r_rw = inv.calculate(
            2025,
            &YearInput {
                investments: vec![
                    InvestmentItem::ForeignFinancialAsset {
                        value: Money::from_euros(8_000),
                        peak_value: Money::from_euros(9_500),
                        black_list: false,
                    },
                    InvestmentItem::ForeignBankAccount {
                        average_balance: Money::from_euros(5_000),
                        peak_value: Money::from_euros(5_000),
                    },
                ],
                ..Default::default()
            },
        )?;
        assert_eq!(r_rw.investments.ivafe_tax.format_fixed2(), "16.00");
        assert!(r_rw.investments.rw_monitoring_required);
        assert_eq!(r_rw.payment_schedule.next_year_advance_total, Money::ZERO);

        // Non-harmonized ETF positive gain with 15% treaty credit + negative loss routed to RT
        let ord = TaxProfile::ordinary();
        let r_rl = ord.calculate(
            2026,
            &YearInput {
                revenue: Money::from_euros(32_000),
                investments: vec![
                    InvestmentItem::NonHarmonizedEtf {
                        amount: Money::from_euros(6_000),
                        foreign_withholding: Money::from_euros(900), // 15% of €6,000 = €900 credit
                    },
                    InvestmentItem::NonHarmonizedEtf {
                        amount: Money::from_euros(-400),
                        foreign_withholding: Money::ZERO,
                    },
                ],
                ..Default::default()
            },
        )?;
        // 2026 IRPEF on €38,000 = €9,740.00 - €900 treaty credit = €8,840.00; -€400 carried in RT!
        assert_eq!(r_rl.income_tax.format_fixed2(), "8840.00");
        assert_eq!(
            r_rl.updated_ledger.available_rt_losses(2026).format_fixed2(),
            "400.00"
        );

        // Multi-tenant owner isolation check
        let alice = ProfileId::new("alice")?;
        let bob = ProfileId::new("bob")?;
        let err = TaxProfile::ordinary().with_owner(alice).calculate(
            2025,
            &YearInput {
                revenue: Money::from_euros(30_000),
                ledger: TaxLedger::for_owner(bob),
                ..Default::default()
            },
        );
        assert!(matches!(err, Err(TaxError::UnauthorizedProfile { .. })));
        Ok(())
    }
}

#[cfg(test)]
mod historical_vat_and_multi_year_tests {
    use super::*;

    #[test]
    fn historical_2016_to_2026_ires_imu_irpef_forfettario_inps_and_traceability() -> Result<()> {
        // 1. All 11 built-in years 2016..=2026 resolve cleanly; 2015 returns UnsupportedYear
        for y in MIN_SUPPORTED_YEAR..=MAX_SUPPORTED_YEAR {
            assert_eq!(YearConstants::for_year(y)?.year, y);
        }
        assert!(matches!(
            YearConstants::for_year(2015),
            Err(TaxError::UnsupportedYear { year: 2015 })
        ));

        // 2. Corporate IRES (27.50% in 2016 -> 24% in 2017+) & Instrumental IMU deductibility
        //    (20% in 2016..=2018, 50% in 2019, 60% in 2020..=2021, 100% in 2022..=2026):
        let srl = CorporateProfile::srl().irap_sector(IrapSector::Exempt);
        let imu_input = CorporateInput {
            revenue: Money::from_euros(100_000),
            imu_paid_instrumental: Money::from_euros(10_000),
            ..Default::default()
        };
        let c16 = srl.calculate(2016, &imu_input)?;
        assert_eq!(c16.ires.taxable_base.format_fixed2(), "98000.00"); // 80% of €10k IMU non-deductible
        assert_eq!(c16.ires.net_tax.format_fixed2(), "26950.00");      // 27.50% IRES in 2016!

        let c19 = srl.calculate(2019, &imu_input)?;
        assert_eq!(c19.ires.taxable_base.format_fixed2(), "95000.00"); // 50% IMU deductible
        assert_eq!(c19.ires.net_tax.format_fixed2(), "22800.00");

        let c21 = srl.calculate(2021, &imu_input)?;
        assert_eq!(c21.ires.taxable_base.format_fixed2(), "94000.00"); // 60% IMU deductible
        assert_eq!(c21.ires.net_tax.format_fixed2(), "22560.00");

        let c22 = srl.calculate(2022, &imu_input)?;
        assert_eq!(c22.ires.taxable_base.format_fixed2(), "90000.00"); // 100% IMU deductible
        assert_eq!(c22.ires.net_tax.format_fixed2(), "21600.00");

        // 3. Progressive IRPEF evolution across the 4 bracket eras on €60,000 taxable base:
        let ord = TaxProfile::ordinary();
        assert_eq!(
            ord.calculate_revenue(2016, Money::from_euros(60_000))?
                .income_tax
                .format_fixed2(),
            "19270.00"
        );
        assert_eq!(
            ord.calculate_revenue(2022, Money::from_euros(60_000))?
                .income_tax
                .format_fixed2(),
            "18700.00"
        );
        assert_eq!(
            ord.calculate_revenue(2025, Money::from_euros(60_000))?
                .income_tax
                .format_fixed2(),
            "18440.00"
        );
        assert_eq!(
            ord.calculate_revenue(2026, Money::from_euros(60_000))?
                .income_tax
                .format_fixed2(),
            "18000.00"
        );

        // 4. Forfettario 2016 (30k Professional cap, 27.72% INPS Separate, 40%/60% advance)
        //    vs 2018->2019 transitional D.L. 124/2019 90% (40% June + 50% Nov) advance:
        let prof_fr = TaxProfile::flat_rate(ActivitySector::Professional)
            .social_security(SocialSecurityFund::InpsSeparate);
        let f16 = prof_fr.calculate_revenue(2016, Money::from_euros(40_000))?;
        assert!(f16.flat_rate.as_ref().is_some_and(|f| f.exceeds_revenue_cap && !f.immediate_ordinary_exit));
        assert_eq!(f16.income_tax.format_fixed2(), "4680.00");
        assert_eq!(f16.social_security_due.format_fixed2(), "8648.64"); // 31,200 * 27.72%
        assert_eq!(
            f16.payment_schedule
                .first_advance_installment
                .format_fixed2(),
            "1872.00"
        ); // 40%
        assert_eq!(
            f16.payment_schedule
                .second_advance_installment
                .format_fixed2(),
            "2808.00"
        ); // 60%

        let f18 = prof_fr.calculate_revenue(2018, Money::from_euros(40_000))?;
        assert_eq!(
            f18.payment_schedule.next_year_advance_total.format_fixed2(),
            "4212.00"
        ); // 90% of €4,680
        assert_eq!(
            f18.payment_schedule
                .first_advance_installment
                .format_fixed2(),
            "1872.00"
        ); // 40% June 2019
        assert_eq!(
            f18.payment_schedule
                .second_advance_installment
                .format_fixed2(),
            "2340.00"
        ); // 50% Nov 2019

        // 5. Traceability & Franchise Transitions:
        //    - Cash 19% IRPEF credit valid in 2019 vs disqualified in 2020 (L. 160/2019)
        //    - 2024 -260 € flat cut above €50k
        //    - Domestic cash restaurant meal 75% deductible in 2024 vs 0% in 2025 (L. 207/2024)
        //    - Crypto €2,000 franchise in 2024 vs €0 in 2025
        let cash_credit_input = YearInput {
            revenue: Money::from_euros(30_000),
            tax_credits: vec![
                TaxCredit::percentage(Money::from_euros(1_000), Rate::from_percent(19))
                    .with_traceable(false),
            ],
            ..Default::default()
        };
        let r19_cash = ord.calculate(2019, &cash_credit_input)?;
        let r20_cash = ord.calculate(2020, &cash_credit_input)?;
        assert_eq!(
            (r20_cash.income_tax - r19_cash.income_tax).format_fixed2(),
            "190.00"
        );

        let r24_cut = ord.calculate(
            2024,
            &YearInput {
                revenue: Money::from_euros(60_000),
                tax_credits: vec![TaxCredit::percentage(
                    Money::from_euros(2_000),
                    Rate::from_percent(19),
                )], // €380 - €260 cut = €120
                ..Default::default()
            },
        )?;
        assert_eq!(
            r24_cut
                .ordinary_irpef
                .as_ref()
                .map(|i| i.total_credits.format_fixed2()),
            Some("120.00".to_owned())
        );

        let cash_meal_corp = CorporateInput {
            revenue: Money::from_euros(50_000),
            partially_deductible_costs: vec![BusinessCostItem::Hospitality {
                amount: Money::from_euros(1_000),
                incurred_abroad: false,
                traceable: false,
            }],
            ..Default::default()
        };
        assert_eq!(
            srl.calculate(2024, &cash_meal_corp)?
                .cost_adjustments
                .fiscal_deductible_total
                .format_fixed2(),
            "750.00"
        );
        assert_eq!(
            srl.calculate(2025, &cash_meal_corp)?
                .cost_adjustments
                .fiscal_deductible_total,
            Money::ZERO
        );

        let inv = TaxProfile::investment_only();
        let crypto_24 = inv.calculate(
            2024,
            &YearInput {
                investments: vec![InvestmentItem::CryptoGainRt {
                    amount: Money::from_euros(5_000),
                }],
                ..Default::default()
            },
        )?;
        assert_eq!(crypto_24.investments.crypto_tax.format_fixed2(), "780.00"); // (5,000 - 2,000) * 26%
        Ok(())
    }

    #[test]
    fn invoices_vat_detractability_art99_cost_bridge_and_quarterly_lipe_f24() -> Result<()> {
        // 1. SRL Passive Invoices -> Objective VAT Detractability + Art. 99 c. 1 TUIR Cost Capitalization:
        let active = vec![ActiveInvoice::new(
            3,
            Money::from_euros(300_000),
            VatRate::Standard22, // €66,000 active VAT
        )];
        let passive = vec![
            PassiveInvoice::new(
                2,
                Money::from_euros(16_000),
                VatRate::Standard22, // €3,520 VAT -> 40% (€1,408) detractable; €2,112 added -> €18,112 cost!
                ExpenseCategory::VehiclePurchase {
                    category: VehicleCategory::UnassignedCorporate,
                    depreciation_rate: Rate::from_percent(25),
                },
            ),
            PassiveInvoice::new(
                4,
                Money::from_euros(1_000),
                VatRate::Standard22, // €220 VAT -> 50% (€110) detractable; €1,110 * 80% = €888 IRES!
                ExpenseCategory::Telephony {
                    presumptive_50_percent_vat: true,
                },
            ),
            PassiveInvoice::new(
                5,
                Money::from_euros(200),
                VatRate::Reduced10, // Receipt only (no invoice) -> €0 VAT detractable; €220 * 75% = €165 IRES!
                ExpenseCategory::Hospitality {
                    incurred_abroad: false,
                },
            )
            .with_formal_invoice(false),
            PassiveInvoice::new(
                6,
                Money::from_euros(450),
                VatRate::Standard22, // 10 gifts @ €45 <= €50 -> €99 (100%) VAT detractable; €450 (100%) IRES!
                ExpenseCategory::ClientGift { quantity: 10 },
            ),
            PassiveInvoice::new(
                11,
                Money::from_euros(80),
                VatRate::Standard22, // 1 gift @ €80 > €50 -> €0 VAT detractable; €97.60 enters 1.5% plafond!
                ExpenseCategory::ClientGift { quantity: 1 },
            ),
        ];

        let (agg, vat_srl) = compute_invoices_and_vat(
            2026,
            VatPeriodicity::Monthly,
            &active,
            &passive,
            Money::ZERO,
            Money::ZERO,
        )?;
        assert_eq!(agg.total_active_vat.format_fixed2(), "66000.00");
        assert_eq!(agg.total_detractable_vat.format_fixed2(), "1617.00");
        // March M03 pays €66,000 - €1,408 (Feb car credit) = €64,592.00, while Apr (€110) + Jun (€99)
        // passive VAT after March carry forward as €209.00 ending VAT credit (€64,592 - €209 = €64,383)!
        assert_eq!(vat_srl.total_vat_payments.format_fixed2(), "64592.00");
        assert_eq!(vat_srl.ending_vat_credit.format_fixed2(), "209.00");

        let srl_rep = CorporateProfile::srl()
            .irap_sector(IrapSector::Exempt)
            .calculate(
                2026,
                &CorporateInput {
                    revenue: agg.net_revenue,
                    deductible_operating_costs: agg.deductible_operating_costs,
                    partially_deductible_costs: agg.partially_deductible_costs,
                    ..Default::default()
                },
            )?;
        assert_eq!(
            srl_rep.cost_adjustments.accounting_total.format_fixed2(),
            "6405.60"
        );
        assert_eq!(
            srl_rep
                .cost_adjustments
                .fiscal_deductible_total
                .format_fixed2(),
            "2504.40"
        );
        assert_eq!(
            srl_rep.cost_adjustments.upward_adjustment.format_fixed2(),
            "3901.20"
        );

        // 2. 2025 Quarterly VAT by Option (<= €100 threshold in Q1, +1% interest, 88% Acconto 6035, Annual 6099):
        let q_active = vec![
            ActiveInvoice::new(2, Money::from_euros(10_800), VatRate::Reduced10),   // Q1: €1,080 VAT
            ActiveInvoice::new(5, Money::from_cents(3_499_200), VatRate::Reduced10), // Q2: €3,499.20 VAT
            ActiveInvoice::new(8, Money::from_euros(12_000), VatRate::Reduced10),   // Q3: €1,200 VAT
            ActiveInvoice::new(11, Money::from_euros(52_000), VatRate::Reduced10),  // Q4: €5,200 VAT
        ];
        let q_passive = vec![
            PassiveInvoice::new(
                2,
                Money::from_euros(10_000),
                VatRate::Reduced10,
                ExpenseCategory::OrdinaryBusiness,
            ), // Q1: €1,000 VAT -> net €80 + €0.80 = €80.80 <= €100 carried to Q2!
            PassiveInvoice::new(
                5,
                Money::from_euros(10_800),
                VatRate::Reduced10,
                ExpenseCategory::OrdinaryBusiness,
            ), // Q2: €1,080 VAT -> 2,419.20 + 80.80 = €2,500 + €25 (1%) = €2,525.00 paid Aug 20!
            PassiveInvoice::new(
                8,
                Money::from_euros(16_000),
                VatRate::Reduced10,
                ExpenseCategory::OrdinaryBusiness,
            ), // Q3: €1,600 VAT -> €400 credit!
            PassiveInvoice::new(
                11,
                Money::from_euros(19_000),
                VatRate::Reduced10,
                ExpenseCategory::OrdinaryBusiness,
            ), // Q4: €1,900 VAT -> +€3,300 - €400 Q3 credit - €1,760 Acconto = €1,140 + €11.40 (1%) = €1,151.40!
        ];
        let (_, vat_q25) = compute_invoices_and_vat(
            2025,
            VatPeriodicity::QuarterlyByOption,
            &q_active,
            &q_passive,
            Money::ZERO,
            Money::from_euros(2_000), // -> 88% = €1,760.00 Dec 27 (code 6035)
        )?;
        assert_eq!(vat_q25.periods[0].payment_due, Money::ZERO);
        assert_eq!(vat_q25.periods[0].carried_small_debt.format_fixed2(), "80.80");
        assert_eq!(vat_q25.periods[1].payment_due.format_fixed2(), "2525.00");
        assert_eq!(vat_q25.periods[2].carried_credit.format_fixed2(), "400.00");
        assert_eq!(vat_q25.december_advance_due.format_fixed2(), "1760.00");
        assert_eq!(vat_q25.december_advance_code, "6035");
        assert_eq!(vat_q25.periods[3].payment_due.format_fixed2(), "1151.40");

        // In 2023 (threshold was €25.82), Q1 €80.80 > €25.82 WAS paid immediately on May 16!
        let (_, vat_q23) = compute_invoices_and_vat(
            2023,
            VatPeriodicity::QuarterlyByOption,
            &q_active[..1],
            &q_passive[..1],
            Money::ZERO,
            Money::ZERO,
        )?;
        assert_eq!(vat_q23.periods[0].payment_due.format_fixed2(), "80.80");

        // 3. Personal F24 Schedule: Gestione Separata (PXX: Saldo + 40% June + 40% Nov = 80% advance)
        let gs_prof = TaxProfile::ordinary().social_security(SocialSecurityFund::InpsSeparate);
        let gs_rep = gs_prof.calculate_revenue(2025, Money::from_euros(50_000))?;
        let gs_f24 = build_personal_f24_schedule(
            &gs_prof,
            &gs_rep,
            Some(&vat_q25),
            Money::from_euros(9_000), // €13,035 - €9,000 = €4,035 PXX Saldo
        );
        assert_eq!(
            gs_f24
                .next_year_inps_variable_advance_total
                .format_fixed2(),
            "10428.00"
        ); // 80% of €13,035 = €5,214 June + €5,214 Nov!
        let has_dec27_6035 = gs_f24.events.iter().any(|ev| {
            ev.due_date == (2025, 12, 27)
                && ev
                    .items
                    .iter()
                    .any(|it| it.code == "6035" && it.amount.format_fixed2() == "1760.00")
        });
        assert!(has_dec27_6035);
        Ok(())
    }

    #[test]
    fn multi_year_10yr_archive_sliced_to_last_5yr_and_missing_year_gap_warning() -> Result<()> {
        let profile = TaxProfile::flat_rate(ActivitySector::Professional)
            .social_security(SocialSecurityFund::InpsSeparate);

        // 1. 10-year invoice archive (2017..=2026) evaluated on the last 5 years (`window_last_years: Some(5)`):
        let ten_years: Vec<PersonalYearEntry> = (2017..=2026)
            .map(|year| PersonalYearEntry {
                year,
                active_invoices: vec![ActiveInvoice::new(
                    6,
                    Money::from_euros(40_000 + i64::from(year - 2017) * 2_000),
                    VatRate::ZeroExempt,
                )],
                ..Default::default()
            })
            .collect();

        let sim5 = profile.calculate_multi_year(ten_years, Some(5))?;
        assert_eq!(sim5.years.len(), 5);
        assert_eq!(sim5.years[0].year, 2022);
        assert_eq!(sim5.years[4].year, 2026);
        assert!(matches!(
            sim5.warnings.as_slice(),
            [SimulationWarning::TruncatedHistoricalWindow {
                total_years_supplied: 10,
                analyzed_from_year: 2022,
                analyzed_to_year: 2026,
                ..
            }]
        ));
        // Automatic Saldo e Acconto chaining: 2026 advances_paid equals 2025's next_year_advance_total!
        let adv_from_2025 = sim5.years[3]
            .tax_report
            .payment_schedule
            .next_year_advance_total;
        assert!(adv_from_2025.is_positive());
        assert_eq!(
            sim5.years[4].tax_report.payment_schedule.advances_paid,
            adv_from_2025
        );

        // 2. Missing intermediate year (2022, 2023, [missing 2024], 2025, 2026):
        //    Emits MissingIntermediateYears warning for 2024, sets 2025 auto-advance to €0,
        //    and restores exact Saldo e Acconto chaining from 2025 -> 2026!
        let gapped_corp: Vec<CorporateYearEntry> = [2022, 2023, 2025, 2026]
            .into_iter()
            .map(|year| CorporateYearEntry {
                year,
                vat_periodicity: VatPeriodicity::QuarterlyByOption,
                active_invoices: vec![ActiveInvoice::new(
                    10,
                    Money::from_euros(100_000),
                    VatRate::Standard22,
                )],
                passive_invoices: vec![PassiveInvoice::new(
                    10,
                    Money::from_euros(40_000),
                    VatRate::Standard22,
                    ExpenseCategory::OrdinaryBusiness,
                )],
                ..Default::default()
            })
            .collect();

        let corp_sim = CorporateProfile::srl()
            .isa_subject(true)
            .calculate_multi_year(gapped_corp, None)?;
        assert_eq!(corp_sim.years.len(), 4);
        assert!(matches!(
            corp_sim.warnings.as_slice(),
            [SimulationWarning::MissingIntermediateYears {
                previous_year: 2023,
                resume_year: 2025,
                missing_years,
                ..
            }] if missing_years.as_slice() == [2024]
        ));
        // 2025 had no 2024 predecessor -> 0 € auto-inferred advance:
        assert_eq!(
            corp_sim.years[2]
                .corporate_report
                .ires_payment_schedule
                .advances_paid,
            Money::ZERO
        );
        // 2026 follows 2025 contiguously -> exact Saldo e Acconto & 88% Dec 27 VAT advance restored!
        assert_eq!(
            corp_sim.years[3]
                .corporate_report
                .ires_payment_schedule
                .advances_paid
                .format_fixed2(),
            "14400.00"
        );
        assert!(corp_sim.years[3].vat_report.december_advance_due.is_positive());
        Ok(())
    }
}

#[cfg(test)]
mod corporate_tests {
    use super::*;

    // =========================================================================
    // 1. Opaque SRL Dividends (26% Individual vs 1.20% PEX Holding) & PEX Rules
    // =========================================================================

    #[test]
    fn srl_dividend_extraction_43_76_individual_vs_1_20_pex_holding_2025_and_2026() -> Result<()> {
        // €100,000 EBT with IRAP Exempt to verify pure IRES (24%) + Dividend extraction:
        // Individual: €24,000 IRES + 26% of €76,000 (€19,760) = €43,760.00 (43.76% ETR).
        let ind_srl = CorporateProfile::srl()
            .irap_sector(IrapSector::Exempt)
            .profit_distribution_rate(Rate::ONE_HUNDRED_PERCENT)
            .add_shareholder(Shareholder::individual("Founder", Rate::ONE_HUNDRED_PERCENT));

        let r_ind = ind_srl.calculate_revenue(2026, Money::from_euros(100_000))?;
        assert_eq!(r_ind.ires.net_tax.format_fixed2(), "24000.00");
        assert_eq!(
            r_ind.net_profit_after_entity_taxes.format_fixed2(),
            "76000.00"
        );
        assert_eq!(r_ind.shareholders[0].dividend_tax.format_fixed2(), "19760.00");
        assert_eq!(
            r_ind.shareholders[0]
                .net_after_tax_and_contributions
                .format_fixed2(),
            "56240.00"
        );
        assert_eq!(r_ind.total_combined_burden.format_fixed2(), "43760.00");

        // Corporate Holding (Art. 89 c. 2 TUIR, confirmed unconditional in 2026 by Art. 11 D.L. 38/2026):
        // 95% exempt -> 5% of €76,000 = €3,800 * 24% = €912.00 (1.20% dividend tax, 24.912% group ETR).
        let hold_srl = CorporateProfile::srl()
            .irap_sector(IrapSector::Exempt)
            .profit_distribution_rate(Rate::ONE_HUNDRED_PERCENT)
            .add_shareholder(Shareholder::holding_pex(
                "Parent HoldCo SRL",
                Rate::ONE_HUNDRED_PERCENT,
            ));

        for year in [2025, 2026] {
            let r_hold = hold_srl.calculate_revenue(year, Money::from_euros(100_000))?;
            assert_eq!(r_hold.ires.net_tax.format_fixed2(), "24000.00");
            assert_eq!(r_hold.shareholders[0].dividend_tax.format_fixed2(), "912.00");
            assert_eq!(
                r_hold.shareholders[0]
                    .net_after_tax_and_contributions
                    .format_fixed2(),
                "75088.00"
            );
            assert_eq!(r_hold.total_combined_burden.format_fixed2(), "24912.00");
        }
        Ok(())
    }

    #[test]
    fn holding_srl_pex_95_exemption_indeductible_pex_loss_and_4_65_irap() -> Result<()> {
        // Industrial Holding SRL (Art. 6 c. 9 D.Lgs. 446/1997):
        // - Dividends €100k (95% exempt -> €5k IRES taxable; 0% IRAP)
        // - PEX capital gain €200k (95% exempt -> €10k IRES taxable; 0% IRAP)
        // - PEX capital loss €50k (100% non-deductible per Art. 101 c. 1 -> €50k upward adj!)
        // - Intra-group loan interest income €30k, bank interest expense €20k:
        //   * Art. 96 IRES: €20k <= €30k active pool -> 100% deductible (net +€10k IRES)
        //   * Art. 6 c. 9 IRAP: €30k - 96% * €20k (€19,200) = €10,800 > €8k SC deduction -> €2,800 * 4.65% = €130.20
        let holding = CorporateProfile::holding_srl();
        let report = holding.calculate(
            2026,
            &CorporateInput {
                interest_income: Money::from_euros(30_000),
                interest_expense: Money::from_euros(20_000),
                qualifying_dividends_received: Money::from_euros(100_000),
                pex_capital_gains: Money::from_euros(200_000),
                pex_capital_losses: Money::from_euros(50_000),
                ..Default::default()
            },
        )?;

        assert_eq!(report.irap.pre_lump_sum_vpn.format_fixed2(), "10800.00");
        assert_eq!(report.irap.lump_sum_deduction.format_fixed2(), "8000.00");
        assert_eq!(report.irap.taxable_base.format_fixed2(), "2800.00");
        assert_eq!(report.irap.net_tax.format_fixed2(), "130.20");

        // IRES taxable = €5,000 (div) + €10,000 (PEX gain) + €0 (PEX loss sterilized!) + €10,000 (net interest) = €25,000
        assert_eq!(
            report.ires.accounting_profit_before_tax.format_fixed2(),
            "260000.00"
        );
        assert_eq!(report.ires.upward_adjustments.format_fixed2(), "50000.00");
        assert_eq!(report.ires.downward_adjustments.format_fixed2(), "285000.00");
        assert_eq!(report.ires.taxable_base.format_fixed2(), "25000.00");
        assert_eq!(report.ires.net_tax.format_fixed2(), "6000.00");
        Ok(())
    }

    // =========================================================================
    // 2. 2025 IRES Premiale (20%), Virtual 24% Advance & €20k CAPEX Floor
    // =========================================================================

    #[test]
    fn ires_premiale_2025_virtual_24_advance_20k_capex_floor_and_2026_expiry() -> Result<()> {
        let isa_srl = CorporateProfile::srl()
            .irap_sector(IrapSector::Exempt)
            .isa_subject(true);

        let compliant_input = CorporateInput {
            revenue: Money::from_euros(250_000),
            ires_advances_paid: Money::from_euros(48_000),
            ires_premiale_check: Some(IresPremialeCompliance {
                profit_2023: Money::from_euros(150_000),
                profit_2024: Money::from_euros(200_000),
                reserved_profit_2024: Money::from_euros(160_000), // 80%
                qualifying_capex_4_0_5_0: Money::from_euros(50_000), // >= max(48k, 36k, 20k)
                avg_ula_2022_2024: 12,
                ula_2025: 13,
                permanent_employees_2024: 10,
                new_permanent_hires_2025: 1,
                used_cig: false,
            }),
            ..Default::default()
        };

        // 2025: 20% IRES = €50,000 (€2,000 balance), while 2026 advance is sterilized at virtual 24% (€60,000)!
        let r25 = isa_srl.calculate(2025, &compliant_input)?;
        assert!(r25.ires.premiale_applied);
        assert_eq!(r25.ires.net_tax.format_fixed2(), "50000.00");
        assert_eq!(r25.ires_payment_schedule.balance_due.format_fixed2(), "2000.00");
        assert_eq!(
            r25.ires_payment_schedule
                .next_year_advance_total
                .format_fixed2(),
            "60000.00"
        );
        assert_eq!(
            r25.ires_payment_schedule
                .first_advance_installment
                .format_fixed2(),
            "30000.00"
        );
        assert_eq!(
            r25.ires_payment_schedule
                .june_tax_payment
                .format_fixed2(),
            "32000.00"
        );

        // 2026: IRES Premiale expired (L. 199/2025) -> 24% (€60,000)!
        let r26 = isa_srl.calculate(2026, &compliant_input)?;
        assert!(!r26.ires.premiale_applied);
        assert_eq!(r26.ires.net_tax.format_fixed2(), "60000.00");

        // Disqualified by hard €20,000.00 CAPEX floor (small SRL reserving €32k of €40k 2024 profit, investing €18k < €20k):
        let non_isa_srl = CorporateProfile::srl().irap_sector(IrapSector::Exempt);
        let r_disq = non_isa_srl.calculate(
            2025,
            &CorporateInput {
                revenue: Money::from_euros(100_000),
                ires_premiale_check: Some(IresPremialeCompliance {
                    profit_2023: Money::from_euros(30_000),
                    profit_2024: Money::from_euros(40_000),
                    reserved_profit_2024: Money::from_euros(32_000),
                    qualifying_capex_4_0_5_0: Money::from_euros(18_000), // < €20,000 floor!
                    avg_ula_2022_2024: 4,
                    ula_2025: 5,
                    permanent_employees_2024: 4,
                    new_permanent_hires_2025: 1,
                    used_cig: false,
                }),
                ..Default::default()
            },
        )?;
        assert!(!r_disq.ires.premiale_applied);
        assert_eq!(r_disq.ires.net_tax.format_fixed2(), "24000.00");
        assert_eq!(
            r_disq
                .ires_payment_schedule
                .first_advance_installment
                .format_fixed2(),
            "9600.00"
        );
        assert_eq!(
            r_disq
                .ires_payment_schedule
                .second_advance_installment
                .format_fixed2(),
            "14400.00"
        );
        Ok(())
    }

    // =========================================================================
    // 3. Art. 84 Losses (80% Ordinary + 100% Startup) & Art. 96 30% ROL FIFO
    // =========================================================================

    #[test]
    fn art84_mixed_80_and_100_startup_losses_20_percent_floor_and_startup_accrual() -> Result<()> {
        let srl = CorporateProfile::srl()
            .irap_sector(IrapSector::Exempt)
            .isa_subject(true);

        // Case A: €100k gross income, €90k ordinary (80% cap = €80k used) + €35k startup (€20k used) -> €0 tax!
        let r_mixed = srl.calculate(
            2026,
            &CorporateInput {
                revenue: Money::from_euros(100_000),
                ledger: CorporateLedger {
                    ordinary_ires_losses: Money::from_euros(90_000),
                    startup_ires_losses: Money::from_euros(35_000),
                    ..Default::default()
                },
                ..Default::default()
            },
        )?;
        assert_eq!(r_mixed.ires.ordinary_losses_used.format_fixed2(), "80000.00");
        assert_eq!(r_mixed.ires.startup_losses_used.format_fixed2(), "20000.00");
        assert_eq!(r_mixed.ires.taxable_base, Money::ZERO);
        assert_eq!(r_mixed.ires.net_tax, Money::ZERO);
        assert_eq!(
            r_mixed.updated_ledger.ordinary_ires_losses.format_fixed2(),
            "10000.00"
        );
        assert_eq!(
            r_mixed.updated_ledger.startup_ires_losses.format_fixed2(),
            "15000.00"
        );

        // Case B: €75k gross income, €100k ordinary losses only -> €60k offset, €15k (20% floor) taxed @ 24% = €3,600
        let r_floor = srl.calculate(
            2026,
            &CorporateInput {
                revenue: Money::from_euros(75_000),
                ledger: CorporateLedger {
                    ordinary_ires_losses: Money::from_euros(100_000),
                    ..Default::default()
                },
                ..Default::default()
            },
        )?;
        assert_eq!(r_floor.ires.taxable_base.format_fixed2(), "15000.00");
        assert_eq!(r_floor.ires.net_tax.format_fixed2(), "3600.00");
        assert_eq!(
            r_floor.updated_ledger.ordinary_ires_losses.format_fixed2(),
            "40000.00"
        );

        // Case C: Newly incorporated 2025 SRL incurs -€40k loss -> stored in 100% startup_ires_losses
        let newco = CorporateProfile::srl()
            .incorporation_year(2025)
            .irap_sector(IrapSector::Exempt);
        let r_newco = newco.calculate(
            2025,
            &CorporateInput {
                revenue: Money::from_euros(20_000),
                deductible_operating_costs: Money::from_euros(60_000),
                ..Default::default()
            },
        )?;
        assert_eq!(
            r_newco.updated_ledger.startup_ires_losses.format_fixed2(),
            "40000.00"
        );
        assert_eq!(r_newco.updated_ledger.ordinary_ires_losses, Money::ZERO);
        Ok(())
    }

    #[test]
    fn art96_fiscal_rol_30_percent_active_pool_expired_purge_and_5yr_fifo() -> Result<()> {
        let srl = CorporateProfile::srl().irap_sector(IrapSector::Exempt);

        let report = srl.calculate(
            2026,
            &CorporateInput {
                revenue: Money::from_euros(190_000),
                interest_income: Money::from_euros(10_000), // pre-interest taxable = €200,000
                interest_expense: Money::from_euros(85_000), // accounting EBT = €115,000
                fiscal_rol_override: Some(Money::from_euros(150_000)), // 30% current ROL = €45,000
                ledger: CorporateLedger {
                    excess_interest_expense: Money::from_euros(15_000), // I_pass_tot = €100,000
                    excess_interest_income: Money::from_euros(5_000),   // I_att_tot  = €15,000
                    rol_carryovers: vec![
                        RolCarryover {
                            origin_year: 2020,
                            residual: Money::from_euros(12_000),
                            expiry_year: 2025, // expired in 2026 -> purged!
                        },
                        RolCarryover {
                            origin_year: 2021,
                            residual: Money::from_euros(18_000),
                            expiry_year: 2026, // 5th & final usable year
                        },
                        RolCarryover {
                            origin_year: 2024,
                            residual: Money::from_euros(10_000),
                            expiry_year: 2029,
                        },
                    ],
                    ..Default::default()
                },
                ..Default::default()
            },
        )?;

        assert_eq!(
            report.rol.deducted_against_interest_income.format_fixed2(),
            "15000.00"
        );
        assert_eq!(
            report.rol.deducted_against_current_rol.format_fixed2(),
            "45000.00"
        );
        assert_eq!(
            report.rol.deducted_against_prior_rol_fifo.format_fixed2(),
            "28000.00"
        );
        assert_eq!(
            report.rol.total_deductible_interest.format_fixed2(),
            "88000.00"
        );
        assert_eq!(
            report.rol.net_interest_adjustment.format_fixed2(),
            "-3000.00"
        ); // €3k downward RF55 recovery!
        assert_eq!(report.ires.taxable_base.format_fixed2(), "112000.00");
        assert_eq!(report.ires.net_tax.format_fixed2(), "26880.00");
        assert_eq!(
            report
                .updated_ledger
                .excess_interest_expense
                .format_fixed2(),
            "12000.00"
        );
        assert_eq!(report.updated_ledger.available_rol(2026), Money::ZERO);
        Ok(())
    }

    // =========================================================================
    // 4. IRAP Labor/Dual Deduction, Degressive Tiers, 2026 Bank Hike & Shell SRL
    // =========================================================================

    #[test]
    fn irap_labor_deductions_dual_ires_deduction_degressive_tiers_and_2026_bank_hike() -> Result<()>
    {
        // A. Degressive €180,800 VPN zone: SRL (€6,000 deduction) vs SAS (€9,750 deduction) vs > €180,999.91 (€0)
        let r_srl_deg = CorporateProfile::srl().calculate_revenue(2026, Money::from_euros(180_800))?;
        assert_eq!(r_srl_deg.irap.lump_sum_deduction.format_fixed2(), "6000.00");
        assert_eq!(r_srl_deg.irap.net_tax.format_fixed2(), "6817.20");

        let r_sas_deg =
            CorporateProfile::partnership_sas().calculate_revenue(2026, Money::from_euros(180_800))?;
        assert_eq!(r_sas_deg.irap.lump_sum_deduction.format_fixed2(), "9750.00");
        assert_eq!(r_sas_deg.irap.net_tax.format_fixed2(), "6670.95");

        let r_sas_cliff =
            CorporateProfile::partnership_sas().calculate_revenue(2026, Money::from_euros(181_000))?;
        assert_eq!(r_sas_cliff.irap.lump_sum_deduction, Money::ZERO);
        assert_eq!(r_sas_cliff.irap.net_tax.format_fixed2(), "7059.00");

        // B. Dual IRAP deduction from IRES (analytical fixed-term labor + 10% flat interest on cash IRAP paid):
        // Revenue €300k, OpCosts €50k, Permanent €40k (100% IRAP ded), Fixed-term €50k (0% IRAP ded),
        // IMU €10k (0% IRAP ded, 100% IRES ded), Interest expense €10k, Cash IRAP paid €8,190:
        // IRAP base = 300k - 50k - 40k = €210,000 (> 181k -> €0 lump sum) -> IRAP = €8,190.00.
        // Analytical labor share = €8,190 * (50,000 / 210,000) = €1,950.00;
        // 10% flat interest share = €8,190 * 10% = €819.00 -> Total dual IRES deduction = €2,769.00!
        let r_dual = CorporateProfile::srl().calculate(
            2026,
            &CorporateInput {
                revenue: Money::from_euros(300_000),
                deductible_operating_costs: Money::from_euros(50_000),
                permanent_staff_cost: Money::from_euros(40_000),
                fixed_term_staff_cost: Money::from_euros(50_000),
                imu_paid_instrumental: Money::from_euros(10_000),
                interest_expense: Money::from_euros(10_000),
                irap_paid_in_year: Some(Money::from_euros(8_190)),
                ..Default::default()
            },
        )?;
        assert_eq!(r_dual.irap.taxable_base.format_fixed2(), "210000.00");
        assert_eq!(r_dual.irap.net_tax.format_fixed2(), "8190.00");
        assert_eq!(
            r_dual.irap.analytical_labor_ires_deduction.format_fixed2(),
            "1950.00"
        );
        assert_eq!(
            r_dual.irap.flat_interest_ires_deduction.format_fixed2(),
            "819.00"
        );
        assert_eq!(
            r_dual
                .irap
                .total_deductible_from_income_tax
                .format_fixed2(),
            "2769.00"
        );

        // C. L. 199/2025 art. 1 cc. 74-75 Bank IRAP hike:
        // 2025 return: 4.65% actual IRAP (€46,500), while 2026 historical advance is recalculated at 6.65% (€66,500)!
        let bank = CorporateProfile::spa().irap_sector(IrapSector::BankOrFinancial);
        let b25 = bank.calculate_revenue(2025, Money::from_euros(1_000_000))?;
        assert_eq!(b25.irap.net_tax.format_fixed2(), "46500.00");
        assert_eq!(
            b25.irap_payment_schedule
                .next_year_advance_total
                .format_fixed2(),
            "66500.00"
        );
        let b26 = bank.calculate_revenue(2026, Money::from_euros(1_000_000))?;
        assert_eq!(b26.irap.net_tax.format_fixed2(), "66500.00");
        Ok(())
    }

    #[test]
    fn shell_company_dlgs_192_2024_halved_coefficients_34_5_ires_and_loss_floor() -> Result<()> {
        // Real estate SRL holding €1,000,000 ordinary building (halved D.Lgs. 192/2024: 3.00% rev = €30,000,
        // 2.38% min income = €23,800) with only €15,000 actual rent (< €30,000) and €50,000 prior IRES losses:
        // - Non-operative: true!
        // - Actual income €15,000 < €23,800 min income -> prior losses CANNOT push base below €23,800!
        // - Combined IRES rate = 24% + 10.50% surtax = 34.50% -> €23,800 * 34.50% = €8,211.00!
        let shell_srl = CorporateProfile::srl();
        let r_shell = shell_srl.calculate(
            2026,
            &CorporateInput {
                revenue: Money::from_euros(15_000),
                shell_company_test: Some(ShellCompanyInput {
                    assets: vec![ShellAsset {
                        category: ShellAssetCategory::OrdinaryRealEstate,
                        three_year_avg_cost: Money::from_euros(1_000_000),
                        current_year_cost: Money::from_euros(1_000_000),
                    }],
                    three_year_avg_actual_revenues: Money::from_euros(15_000),
                    exempt_cause: false,
                }),
                ledger: CorporateLedger {
                    ordinary_ires_losses: Money::from_euros(50_000),
                    ..Default::default()
                },
                ..Default::default()
            },
        )?;

        let sc = r_shell
            .shell_company
            .ok_or_else(|| TaxError::InvalidProfileId("missing shell".to_owned()))?;
        assert!(sc.is_non_operative);
        assert_eq!(sc.presumed_revenues.format_fixed2(), "30000.00");
        assert_eq!(sc.minimum_presumed_income.format_fixed2(), "23800.00");
        assert!(r_shell.ires.shell_surtax_applied);
        assert_eq!(r_shell.ires.ordinary_losses_used, Money::ZERO);
        assert_eq!(r_shell.ires.taxable_base.format_fixed2(), "23800.00");
        assert_eq!(r_shell.ires.net_tax.format_fixed2(), "8211.00");
        assert_eq!(r_shell.irap.taxable_base.format_fixed2(), "23800.00");
        Ok(())
    }

    // =========================================================================
    // 5. Director Fees (35.03% vs 24%) & Doppia Contribuzione (Prassi vs Cassazione)
    // =========================================================================

    #[test]
    fn srl_director_35_03_vs_working_shareholder_24_and_cassazione_25377_2026() -> Result<()> {
        // A. Uncovered director €36,000 in 2026: 35.03% GS = €12,610.80 (€4,203.60 director 1/3, €8,407.20 SRL 2/3)
        let srl_uncov = CorporateProfile::srl();
        let r_uncov = srl_uncov.calculate(
            2026,
            &CorporateInput {
                revenue: Money::from_euros(150_000),
                directors: vec![DirectorCompensation::uncovered(Money::from_euros(36_000))],
                ..Default::default()
            },
        )?;
        assert_eq!(
            r_uncov.directors[0].director_inps_share.format_fixed2(),
            "4203.60"
        );
        assert_eq!(
            r_uncov.directors[0].company_inps_share.format_fixed2(),
            "8407.20"
        );
        assert_eq!(
            r_uncov.directors[0].total_company_cost.format_fixed2(),
            "44407.20"
        );
        // IRAP base ignores co.co.co. director cost: €150,000 - €8,000 lump sum = €142,000; IRES deducts €44,407.20!
        assert_eq!(r_uncov.irap.taxable_base.format_fixed2(), "142000.00");
        assert_eq!(r_uncov.ires.taxable_base.format_fixed2(), "105592.80");

        // B. Working 100% Merchant Shareholder + Director (€30,000 fee, 0% dividend distribution):
        // GS automatically drops to 24.00% (€7,200 total -> €2,400 director, €4,800 SRL -> IRES base = €150k - €34.8k = €115,200)!
        let input_ws = CorporateInput {
            revenue: Money::from_euros(150_000),
            directors: vec![DirectorCompensation::working_shareholder(
                Money::from_euros(30_000),
                0,
            )],
            ..Default::default()
        };

        // Policy 1: INPS Circular Prassi -> Merchant IVS computed on €115,200 retained SRL fiscal profit!
        let srl_prassi = CorporateProfile::srl()
            .inps_srl_base_policy(InpsSrlBasePolicy::InpsCircularPrassi)
            .add_shareholder(Shareholder::working(
                "Socio Lavoratore",
                Rate::ONE_HUNDRED_PERCENT,
                SocialSecurityFund::InpsMerchants,
            ));
        let r_prassi = srl_prassi.calculate(2026, &input_ws)?;
        assert_eq!(
            r_prassi.directors[0].company_inps_share.format_fixed2(),
            "4800.00"
        );
        let ivs_prassi = r_prassi.shareholders[0]
            .social_security
            .as_ref()
            .ok_or_else(|| TaxError::InvalidProfileId("missing ss".to_owned()))?
            .total_due;
        assert_eq!(ivs_prassi.format_fixed2(), "28798.16");

        // Policy 2: Cassazione n. 25377/2026 -> 0 € distributed dividends -> ONLY fixed 2026 Merchant minimale
        // (€4,604.20 IVS + €7.44 maternity = €4,611.64 per Circ. INPS n. 14 del 9 febbraio 2026)!
        let srl_cass = srl_prassi.inps_srl_base_policy(InpsSrlBasePolicy::CassazioneDistributedOnly);
        let r_cass = srl_cass.calculate(2026, &input_ws)?;
        let ivs_cass = r_cass.shareholders[0]
            .social_security
            .as_ref()
            .ok_or_else(|| TaxError::InvalidProfileId("missing ss".to_owned()))?
            .total_due;
        assert_eq!(ivs_cass.format_fixed2(), "4611.64");
        Ok(())
    }

    // =========================================================================
    // 6. Partnerships (SNC, SAS Loss Shift, Studio Associato) & Art. 116 SRL
    // =========================================================================

    #[test]
    fn snc_2025_transparency_13k_irap_deduction_and_merchant_ivs() -> Result<()> {
        let snc = CorporateProfile::partnership_snc().shareholders(vec![
            Shareholder::general_partner(
                "Partner A",
                Rate::from_percent(60),
                SocialSecurityFund::InpsMerchants,
            )
            .with_deducted_contributions(Money::from_euros(10_000)),
            Shareholder::general_partner(
                "Partner B",
                Rate::from_percent(40),
                SocialSecurityFund::InpsMerchants,
            )
            .with_deducted_contributions(Money::from_euros(6_000)),
        ]);

        let report = snc.calculate(
            2025,
            &CorporateInput {
                revenue: Money::from_euros(120_000),
                permanent_staff_cost: Money::from_euros(0),
                deductible_operating_costs: Money::from_euros(0),
                // €20,000 fixed-term staff is deductible for RG business income (€100k), non-deductible for IRAP (€120k VPN)!
                fixed_term_staff_cost: Money::from_euros(20_000),
                ..Default::default()
            },
        )?;

        assert_eq!(report.ires.net_tax, Money::ZERO);
        assert_eq!(report.irap.lump_sum_deduction.format_fixed2(), "13000.00");
        assert_eq!(report.irap.taxable_base.format_fixed2(), "107000.00");
        assert_eq!(report.irap.net_tax.format_fixed2(), "4173.00");

        // Partner A (60% of €100k = €60k): INPS = €14,733.52 + €7.44 = €14,740.96, IRPEF on €50k = €14,140.00
        assert_eq!(
            report.shareholders[0]
                .imputed_transparent_income
                .format_fixed2(),
            "60000.00"
        );
        assert_eq!(
            report.shareholders[0]
                .social_security
                .as_ref()
                .map(|s| s.total_due.format_fixed2()),
            Some("14740.96".to_owned())
        );
        assert_eq!(
            report.shareholders[0]
                .net_personal_irpef_after_withholdings
                .format_fixed2(),
            "14140.00"
        );

        // Partner B (40% of €100k = €40k): INPS = €9,792.00 + €7.44 = €9,799.44, IRPEF on €34k = €8,540.00
        assert_eq!(
            report.shareholders[1]
                .social_security
                .as_ref()
                .map(|s| s.total_due.format_fixed2()),
            Some("9799.44".to_owned())
        );
        assert_eq!(
            report.shareholders[1]
                .net_personal_irpef_after_withholdings
                .format_fixed2(),
            "8540.00"
        );
        Ok(())
    }

    #[test]
    fn sas_2026_accomandante_excess_loss_shift_to_accomandatario_and_art116_srl() -> Result<()> {
        // SAS fiscal loss -€35,000:
        // - Limited Partner L (60%, €12,000 capital): pro-quota €21,000 capped at €12,000; €9,000 shifts to G!
        //   L has €45,000 employment income (untouched!) and €10,000 other business income:
        //   per Art. 8 c. 3 TUIR & Circ. AdE n. 8/E/2019, same-year business loss offsets other business income
        //   at 100% (€10,000 absorbed -> €2,000 carried forward in CorporateLedger, IRPEF on €45,000 = €12,050).
        // - General Partner G (40%, Artisan): €14,000 + €9,000 shifted = €23,000 loss against €50,000 business income -> €27,000 net!
        let sas = CorporateProfile::partnership_sas().shareholders(vec![
            Shareholder::general_partner(
                "Accomandatario G",
                Rate::from_percent(40),
                SocialSecurityFund::InpsArtisans,
            )
            .with_other_business_income(Money::from_euros(50_000)),
            Shareholder::limited_partner(
                "Accomandante L",
                Rate::from_percent(60),
                Money::from_euros(12_000),
            )
            .with_other_business_income(Money::from_euros(10_000))
            .with_other_overall_income(Money::from_euros(45_000)),
        ]);

        let r_sas = sas.calculate(
            2026,
            &CorporateInput {
                revenue: Money::from_euros(15_000),
                deductible_operating_costs: Money::from_euros(50_000), // -€35,000 loss
                ..Default::default()
            },
        )?;

        assert_eq!(
            r_sas.shareholders[0]
                .imputed_transparent_loss
                .format_fixed2(),
            "23000.00"
        );
        assert_eq!(r_sas.shareholders[0].partner_loss_carryforward, Money::ZERO);
        assert_eq!(
            r_sas.shareholders[0]
                .social_security
                .as_ref()
                .map(|s| s.total_due.format_fixed2()),
            Some("6487.44".to_owned())
        );

        assert_eq!(
            r_sas.shareholders[1]
                .imputed_transparent_loss
                .format_fixed2(),
            "12000.00"
        );
        assert_eq!(
            r_sas.shareholders[1]
                .loss_absorbed_current_year
                .format_fixed2(),
            "10000.00"
        );
        assert_eq!(
            r_sas.shareholders[1]
                .partner_loss_carryforward
                .format_fixed2(),
            "2000.00"
        );
        assert_eq!(
            r_sas
                .updated_ledger
                .available_partner_losses("Accomandante L")
                .format_fixed2(),
            "2000.00"
        );
        assert!(r_sas.shareholders[1].social_security.is_none());
        assert_eq!(
            r_sas.shareholders[1]
                .net_personal_irpef_after_withholdings
                .format_fixed2(),
            "12050.00"
        );

        // Art. 116 Transparent SRL loss (-€50,000) with €15,000 net-equity share -> €15k imputed, €35k retained in SRL!
        let trans_srl = CorporateProfile::transparent_srl().add_shareholder(
            Shareholder::individual("Sole Member", Rate::ONE_HUNDRED_PERCENT)
                .with_net_equity_share(Money::from_euros(15_000)),
        );
        let r_tsrl = trans_srl.calculate(
            2026,
            &CorporateInput {
                revenue: Money::from_euros(10_000),
                deductible_operating_costs: Money::from_euros(60_000),
                ..Default::default()
            },
        )?;
        assert_eq!(
            r_tsrl.shareholders[0]
                .imputed_transparent_loss
                .format_fixed2(),
            "15000.00"
        );
        assert_eq!(
            r_tsrl.updated_ledger.ordinary_ires_losses.format_fixed2(),
            "35000.00"
        );
        Ok(())
    }

    #[test]
    fn studio_associato_2026_inarcassa_irap_and_withholding_passthrough() -> Result<()> {
        let studio = CorporateProfile::professional_association().shareholders(vec![
            Shareholder::professional_associate(
                "Eng. Alpha",
                Rate::from_percent(50),
                SocialSecurityFund::Inarcassa,
            )
            .with_deducted_contributions(Money::from_euros(10_000)),
            Shareholder::professional_associate(
                "Eng. Beta",
                Rate::from_percent(50),
                SocialSecurityFund::Inarcassa,
            )
            .with_deducted_contributions(Money::from_euros(10_000)),
        ]);

        let report = studio.calculate(
            2026,
            &CorporateInput {
                revenue: Money::from_euros(200_000),
                deductible_operating_costs: Money::from_euros(40_000),
                client_withholding_taxes: Money::from_euros(40_000), // 20% ritenuta
                ..Default::default()
            },
        )?;

        assert_eq!(report.irap.taxable_base.format_fixed2(), "147000.00");
        assert_eq!(report.irap.net_tax.format_fixed2(), "5733.00");

        for assoc in &report.shareholders {
            assert_eq!(assoc.imputed_transparent_income.format_fixed2(), "80000.00");
            assert_eq!(
                assoc
                    .social_security
                    .as_ref()
                    .map(|s| s.total_due.format_fixed2()),
                Some("15600.00".to_owned())
            );
            assert_eq!(
                assoc
                    .personal_irpef
                    .as_ref()
                    .map(|ir| ir.net_tax.format_fixed2()),
                Some("22300.00".to_owned())
            );
            assert_eq!(
                assoc.net_personal_irpef_after_withholdings.format_fixed2(),
                "2300.00"
            );
        }
        Ok(())
    }

    // =========================================================================
    // 7. TUIR Partial Cost Deductibility, Corporate 20.66 € Acconto & Isolation
    // =========================================================================

    #[test]
    fn tuir_vehicles_telephony_representation_plafond_gifts_and_cash_bar() -> Result<()> {
        // A. Corporate fleet & telephony (Art. 164 & Art. 102 c. 9 TUIR)
        let fleet_srl = CorporateProfile::srl().irap_sector(IrapSector::Exempt);
        let r_fleet = fleet_srl.calculate(
            2026,
            &CorporateInput {
                revenue: Money::from_euros(100_000),
                partially_deductible_costs: vec![
                    BusinessCostItem::OwnedVehicle {
                        category: VehicleCategory::UnassignedCorporate,
                        purchase_cost: Money::from_euros(40_000),
                        depreciation_rate: Rate::from_percent(25), // €10,000 acc -> €903.80 ded
                        running_costs: Money::from_euros(3_500),   // -> €700.00 ded
                        fuel_traceable: true,
                    },
                    BusinessCostItem::RentedVehicle {
                        category: VehicleCategory::UnassignedCorporate,
                        pure_hire_cost: Money::from_euros(6_000), // -> €723.04 ded
                        service_cost: Money::from_euros(1_200),   // -> €240.00 ded
                        contract_days: 365,
                        traceable: true,
                    },
                    BusinessCostItem::LeasedVehicle {
                        category: VehicleCategory::EmployeeFringeBenefit,
                        annual_lease_principal: Money::from_euros(9_000),
                        grantor_vehicle_cost: Money::from_euros(45_000),
                        running_costs: Money::from_euros(3_000), // €12,000 * 70% = €8,400.00 ded
                        traceable: true,
                    },
                    BusinessCostItem::Telephony {
                        amount: Money::from_euros(5_000), // 80% = €4,000.00 ded
                    },
                ],
                ..Default::default()
            },
        )?;
        assert_eq!(
            r_fleet.cost_adjustments.accounting_total.format_fixed2(),
            "37700.00"
        );
        assert_eq!(
            r_fleet
                .cost_adjustments
                .fiscal_deductible_total
                .format_fixed2(),
            "14966.84"
        );
        assert_eq!(
            r_fleet.cost_adjustments.upward_adjustment.format_fixed2(),
            "22733.16"
        );
        assert_eq!(r_fleet.ires.taxable_base.format_fixed2(), "85033.16");

        // Commercial Agent vehicle check (€25,822.84 cap * 25% * 80% = €5,164.57 + €4,000 * 80% = €3,200 -> €8,364.57)
        let r_agent = fleet_srl.calculate(
            2026,
            &CorporateInput {
                revenue: Money::from_euros(50_000),
                partially_deductible_costs: vec![BusinessCostItem::OwnedVehicle {
                    category: VehicleCategory::CommercialAgent,
                    purchase_cost: Money::from_euros(35_000),
                    depreciation_rate: Rate::from_percent(25),
                    running_costs: Money::from_euros(4_000),
                    fuel_traceable: true,
                }],
                ..Default::default()
            },
        )?;
        assert_eq!(
            r_agent
                .cost_adjustments
                .fiscal_deductible_total
                .format_fixed2(),
            "8364.57"
        );

        // B. SPA €15M revenue: progressive 1.5% / 0.6% plafond (€180k), 75% double-filter meals, €50 gifts, 2025/2026 cash bar
        let spa = CorporateProfile::spa().irap_sector(IrapSector::Exempt);
        let r_rep = spa.calculate(
            2026,
            &CorporateInput {
                revenue: Money::from_euros(15_000_000),
                partially_deductible_costs: vec![
                    BusinessCostItem::ClientGift {
                        total_amount: Money::from_euros(4_500),
                        unit_value: Money::from_euros(45), // <= €50 traceable -> 100% exempt outside plafond
                        traceable: true,
                    },
                    BusinessCostItem::ClientGift {
                        total_amount: Money::from_euros(600),
                        unit_value: Money::from_euros(30),
                        traceable: false, // cash -> 0% deductible!
                    },
                    BusinessCostItem::ClientGift {
                        total_amount: Money::from_euros(40_000),
                        unit_value: Money::from_euros(80), // > €50 -> enters plafond pool
                        traceable: true,
                    },
                    BusinessCostItem::RepresentationExpense {
                        amount: Money::from_euros(125_000),
                        is_hospitality: false,
                        traceable: true,
                    },
                    BusinessCostItem::RepresentationExpense {
                        amount: Money::from_euros(24_000),
                        is_hospitality: true, // 75% = €18,000 enters pool -> pool = €183,000 vs €180,000 plafond!
                        traceable: true,
                    },
                    BusinessCostItem::RepresentationExpense {
                        amount: Money::from_euros(2_000),
                        is_hospitality: true,
                        traceable: false, // cash -> 0% deductible!
                    },
                    BusinessCostItem::Hospitality {
                        amount: Money::from_euros(8_000),
                        incurred_abroad: false,
                        traceable: true, // 75% = €6,000 deductible
                    },
                ],
                ..Default::default()
            },
        )?;
        assert_eq!(
            r_rep
                .cost_adjustments
                .representation_ceiling
                .format_fixed2(),
            "180000.00"
        );
        assert_eq!(
            r_rep.cost_adjustments.representation_pool.format_fixed2(),
            "183000.00"
        );
        assert_eq!(
            r_rep
                .cost_adjustments
                .fiscal_deductible_total
                .format_fixed2(),
            "190500.00"
        );
        assert_eq!(
            r_rep.cost_adjustments.upward_adjustment.format_fixed2(),
            "13600.00"
        );
        Ok(())
    }

    #[test]
    fn corporate_20_66_acconto_threshold_matrix_and_ledger_owner_isolation() -> Result<()> {
        let srl_ord = CorporateProfile::srl().irap_sector(IrapSector::Exempt);
        let srl_isa = CorporateProfile::srl()
            .irap_sector(IrapSector::Exempt)
            .isa_subject(true);

        // 6A: €85 * 24% = €20.40 <= €20.66 -> €0.00 advance!
        let r6a = srl_ord.calculate_revenue(2026, Money::from_euros(85))?;
        assert_eq!(r6a.ires.net_tax.format_fixed2(), "20.40");
        assert_eq!(r6a.ires_payment_schedule.next_year_advance_total, Money::ZERO);

        // 6B: €200 * 24% = €48.00 > €20.66 -> €48.00 advance DUE in November (unlike personal IRPEF <= €51.65)!
        let r6b = srl_ord.calculate_revenue(2026, Money::from_euros(200))?;
        assert_eq!(r6b.ires.net_tax.format_fixed2(), "48.00");
        assert_eq!(r6b.ires_payment_schedule.first_advance_installment, Money::ZERO);
        assert_eq!(
            r6b.ires_payment_schedule
                .second_advance_installment
                .format_fixed2(),
            "48.00"
        );

        // 6C: €1,000 * 24% = €240.00 -> ISA (50/50 > €206): €120 June + €120 Nov; Non-ISA (< €257.52): €0 June + €240 Nov!
        let r6c_isa = srl_isa.calculate_revenue(2026, Money::from_euros(1_000))?;
        assert_eq!(
            r6c_isa
                .ires_payment_schedule
                .first_advance_installment
                .format_fixed2(),
            "120.00"
        );
        let r6c_ord = srl_ord.calculate_revenue(2026, Money::from_euros(1_000))?;
        assert_eq!(
            r6c_ord.ires_payment_schedule.first_advance_installment,
            Money::ZERO
        );
        assert_eq!(
            r6c_ord
                .ires_payment_schedule
                .second_advance_installment
                .format_fixed2(),
            "240.00"
        );

        // 6D: €1,100 * 24% = €264.00 >= €257.52 -> Non-ISA 40% June (€105.60) + 60% Nov (€158.40)
        let r6d = srl_ord.calculate_revenue(2026, Money::from_euros(1_100))?;
        assert_eq!(
            r6d.ires_payment_schedule
                .first_advance_installment
                .format_fixed2(),
            "105.60"
        );
        assert_eq!(
            r6d.ires_payment_schedule
                .second_advance_installment
                .format_fixed2(),
            "158.40"
        );

        // Cross-company CorporateLedger isolation check
        let alpha = ProfileId::new("alpha-srl")?;
        let beta = ProfileId::new("beta-srl")?;
        let err = CorporateProfile::srl().with_owner(alpha).calculate(
            2026,
            &CorporateInput {
                revenue: Money::from_euros(100_000),
                ledger: CorporateLedger::for_owner(beta),
                ..Default::default()
            },
        );
        assert!(matches!(err, Err(TaxError::UnauthorizedProfile { .. })));
        Ok(())
    }
}

#[cfg(test)]
mod statutory_audit_regression_tests {
    use super::*;

    #[test]
    fn casse_solidarity_above_cap_enpam_2026_cipag_2025_and_client_rivalsa_net_burden() -> Result<()>
    {
        // 1. Cassa Forense 2026 (Art. 26 Reg. Unico): 17% up to €131,800 (€22,406) + 3% compulsory
        //    solidarity on €68,200 excess (€2,046) = €24,452 deductible; 4% rivalsa (€8,000) is
        //    client-billed and excluded from out-of-pocket burden!
        let lawyer = TaxProfile::ordinary().social_security(SocialSecurityFund::CassaForense);
        let r_cf = lawyer.calculate_revenue(2026, Money::from_euros(200_000))?;
        assert_eq!(r_cf.deductible_social_security.format_fixed2(), "24452.00");
        assert_eq!(r_cf.social_security_due.format_fixed2(), "32452.00");
        assert_eq!(
            r_cf.social_security
                .as_ref()
                .map(|s| s.client_billed_integrative.format_fixed2()),
            Some("8000.00".to_owned())
        );
        // Net after burden = €200,000 - €78,200 IRPEF - €24,452 out-of-pocket Cassa = €97,348.00!
        assert_eq!(r_cf.net_after_burden.format_fixed2(), "97348.00");

        // 2. ENPAM 2026 (Art. 3 & Art. 4 Reg. FPG): Quota A €2,049.83 (covers €10,511.95) +
        //    19.50% Quota B up to €160,000 (€29,150.17) + 1.00% solidarity on €40,000 excess (€400.00) = €31,600.00!
        assert_eq!(ENPAM_2026.fixed_quota_a.format_fixed2(), "2049.83");
        let doctor = TaxProfile::ordinary().social_security(SocialSecurityFund::Enpam);
        let r_doc = doctor.calculate_revenue(2026, Money::from_euros(200_000))?;
        assert_eq!(r_doc.social_security_due.format_fixed2(), "31600.00");
        assert_eq!(r_doc.deductible_social_security.format_fixed2(), "31600.00");

        // 3. CIPAG 2025 (Tabella A Reg. CIPAG): 20% up to €182,100 (€36,420) + 3.50% solidarity on €17,900 (€626.50)
        //    = €37,046.50 subjective + 5% integrative on €200,000 (€10,000) = €47,046.50!
        let surveyor = TaxProfile::ordinary().social_security(SocialSecurityFund::Cipag);
        let r_cipag = surveyor.calculate_revenue(2025, Money::from_euros(200_000))?;
        assert_eq!(r_cipag.deductible_social_security.format_fixed2(), "37046.50");
        assert_eq!(r_cipag.social_security_due.format_fixed2(), "47046.50");
        Ok(())
    }

    #[test]
    fn personal_2026_credit_caps_on_gross_income_art165_foreign_quota_and_concurrent_forfettario(
    ) -> Result<()> {
        // 1. L. 199/2025 art. 1 c. 4 (-€440 cut > €200k) & Art. 15 c. 3-bis tested on GROSS Reddito Complessivo
        //    BEFORE Art. 10 deductions: €205,000 revenue, €10,000 Art. 10 contributions -> net €195,000 (<= 200k),
        //    yet gross overall income is €205,000 (> €200,000)!
        //    - Art. 15 c. 3-bis scaling at €205k: (240,000 - 205,000) / 120,000 = 0.2916 -> €1,900 * 0.2916 = €554.04
        //    - Minus €440 flat cut above €200k = €114.04!
        //    - Healthcare credit (€1,129.11 -> €190.00) is 100% EXEMPT from both caps -> total credits = €304.04!
        let r_high = TaxProfile::ordinary().calculate(
            2026,
            &YearInput {
                revenue: Money::from_euros(205_000),
                deducted_contributions: Money::from_euros(10_000),
                tax_credits: vec![
                    TaxCredit::percentage(Money::from_euros(10_000), Rate::from_percent(19)),
                    TaxCredit::healthcare(Money::from_cents(112_911)),
                ],
                ..Default::default()
            },
        )?;
        assert_eq!(
            r_high
                .ordinary_irpef
                .as_ref()
                .map(|ir| ir.total_credits.format_fixed2()),
            Some("304.04".to_owned())
        );

        // 2. InvestmentOnly Quadro RL applies `tax_credits` AND caps Art. 165 foreign tax credit
        //    at BOTH the 15% treaty rate AND the Italian net tax quota:
        //    - Case A: €10,000 ETF gain -> €2,300 gross IRPEF - €300 credit = €2,000 Italian net tax;
        //      €3,000 (30%) foreign withholding is first capped at 15% treaty (€1,500) -> €500.00 net tax!
        //    - Case B: €10,000 ETF gain with €1,100 personal credit -> €1,200 Italian net tax (< €1,500 treaty!),
        //      so Art. 165 c. 1 TUIR caps the €1,500 treaty credit at €1,200.00 -> €0.00 net tax!
        let r_inv_treaty = TaxProfile::investment_only().calculate(
            2026,
            &YearInput {
                tax_credits: vec![TaxCredit::fixed(Money::from_euros(300))],
                investments: vec![InvestmentItem::NonHarmonizedEtf {
                    amount: Money::from_euros(10_000),
                    foreign_withholding: Money::from_euros(3_000),
                }],
                ..Default::default()
            },
        )?;
        assert_eq!(r_inv_treaty.income_tax.format_fixed2(), "500.00");

        let r_inv_quota = TaxProfile::investment_only().calculate(
            2026,
            &YearInput {
                tax_credits: vec![TaxCredit::fixed(Money::from_euros(1_100))],
                investments: vec![InvestmentItem::NonHarmonizedEtf {
                    amount: Money::from_euros(10_000),
                    foreign_withholding: Money::from_euros(1_500),
                }],
                ..Default::default()
            },
        )?;
        assert_eq!(r_inv_quota.income_tax, Money::ZERO);

        // 3. Forfettario with €40,000 concurrent employment (`additional_income`) in 2026:
        //    - Flags `exceeds_employment_cap == true` (> €35,000 cap per Art. 1 c. 57 lett. d-ter & L. 199/2025 art. 1 c. 18),
        //    - Computes both Quadro LM flat tax AND Quadro RN progressive IRPEF,
        //    - Tests €51.65 advance exemption independently on LM (`1790/1791`) vs RN (`4033/4034`):
        //      LM tax = €1,000 * 78% * 5% = €39.00 (<= €51.65 -> €0 LM advance!),
        //      RN tax on €40,000 = €10,400.00 (> €51.65 -> €10,400.00 RN advance @ 50%/50% per Ris. AdE 93/E/2019!).
        let fr_conc = TaxProfile::flat_rate(ActivitySector::Professional)
            .startup(true)
            .activity_start_year(2026);
        let r_conc = fr_conc.calculate(
            2026,
            &YearInput {
                revenue: Money::from_euros(1_000),
                additional_income: Money::from_euros(40_000),
                ..Default::default()
            },
        )?;
        assert!(r_conc
            .flat_rate
            .as_ref()
            .is_some_and(|f| f.exceeds_employment_cap));
        assert_eq!(r_conc.income_tax.format_fixed2(), "10439.00");
        assert_eq!(
            r_conc
                .payment_schedule
                .next_year_advance_total
                .format_fixed2(),
            "10400.00"
        );
        assert_eq!(
            r_conc
                .payment_schedule
                .first_advance_installment
                .format_fixed2(),
            "5200.00"
        );

        // 4. Ordinary ISA subject (50%/50%) & D.P.R. 435/2001 art. 17 c. 3 rounded €257.51 -> €258.00 >= €257.52 split:
        let r_isa = TaxProfile::ordinary()
            .isa_subject(true)
            .calculate_revenue(2026, Money::from_euros(20_000))?;
        assert_eq!(
            r_isa
                .payment_schedule
                .first_advance_installment
                .format_fixed2(),
            "2300.00"
        );
        let r_257_51 = TaxProfile::ordinary().calculate(
            2026,
            &YearInput {
                revenue: Money::from_euros(10_000), // €2,300 gross IRPEF
                tax_credits: vec![TaxCredit::fixed(Money::from_cents(204_249))], // -> €257.51 net IRPEF (rounds to €258!)
                ..Default::default()
            },
        )?;
        assert_eq!(
            r_257_51
                .payment_schedule
                .next_year_advance_total
                .format_fixed2(),
            "258.00"
        );
        assert_eq!(
            r_257_51
                .payment_schedule
                .first_advance_installment
                .format_fixed2(),
            "103.20"
        );
        assert_eq!(
            r_257_51
                .payment_schedule
                .second_advance_installment
                .format_fixed2(),
            "154.80"
        );
        Ok(())
    }

    #[test]
    fn opaque_srl_withholdings_transparent_srl_shell_surtax_and_studio_withholding_credit(
    ) -> Result<()> {
        // 1. Opaque SRL (Art. 79 TUIR & Modello Redditi SC Quadro RN righi RN11–RN17):
        //    €100,000 EBT, €30,000 client withholdings suffered, 100% dividend distribution:
        //    - Corporate IRES expense (`ires.net_tax`) remains €24,000.00 (24%), NOT €0!
        //    - Civil net profit & dividends remain €76,000.00, NOT €100,000!
        //    - IRES Saldo is €0.00 with €6,000.00 overpayment credit (`tax_credit`), and RN17 advance base is €0.00!
        let srl = CorporateProfile::srl()
            .irap_sector(IrapSector::Exempt)
            .profit_distribution_rate(Rate::ONE_HUNDRED_PERCENT)
            .add_shareholder(Shareholder::individual("Founder", Rate::ONE_HUNDRED_PERCENT));
        let r_srl = srl.calculate(
            2026,
            &CorporateInput {
                revenue: Money::from_euros(100_000),
                client_withholding_taxes: Money::from_euros(30_000),
                ..Default::default()
            },
        )?;
        assert_eq!(r_srl.ires.net_tax.format_fixed2(), "24000.00");
        assert_eq!(
            r_srl.ires.withholding_taxes_credited.format_fixed2(),
            "30000.00"
        );
        assert_eq!(
            r_srl.net_profit_after_entity_taxes.format_fixed2(),
            "76000.00"
        );
        assert_eq!(r_srl.distributed_dividends.format_fixed2(), "76000.00");
        assert_eq!(r_srl.ires_payment_schedule.balance_due, Money::ZERO);
        assert_eq!(
            r_srl.ires_payment_schedule.tax_credit.format_fixed2(),
            "6000.00"
        );
        assert_eq!(r_srl.ires_payment_schedule.next_year_advance_total, Money::ZERO);

        // 2. Non-operative TransparentSrl (D.L. 138/2011 art. 2 cc. 36-quinquies–36-septies & Circ. AdE 7/E/2013):
        //    Pays 10.50% entity IRES surtax on €23,800 minimum presumed income (€2,499.00) while imputing €23,800 to member!
        let tsrl_shell = CorporateProfile::transparent_srl()
            .irap_sector(IrapSector::Exempt)
            .add_shareholder(Shareholder::individual("Socio Unico", Rate::ONE_HUNDRED_PERCENT));
        let r_tshell = tsrl_shell.calculate(
            2026,
            &CorporateInput {
                revenue: Money::from_euros(10_000),
                shell_company_test: Some(ShellCompanyInput {
                    assets: vec![ShellAsset {
                        category: ShellAssetCategory::OrdinaryRealEstate,
                        three_year_avg_cost: Money::from_euros(1_000_000),
                        current_year_cost: Money::from_euros(1_000_000),
                    }],
                    three_year_avg_actual_revenues: Money::from_euros(10_000),
                    exempt_cause: false,
                }),
                ..Default::default()
            },
        )?;
        assert!(r_tshell.ires.shell_surtax_applied);
        assert_eq!(r_tshell.ires.net_tax.format_fixed2(), "2499.00");
        assert_eq!(
            r_tshell.shareholders[0]
                .imputed_transparent_income
                .format_fixed2(),
            "23800.00"
        );

        // 3. Studio Associato excess client withholdings (Art. 22 TUIR):
        //    €50,000 revenue, €35,000 costs -> €15,000 income -> €3,450 IRPEF vs €10,000 (20%) withholding:
        //    `personal_withholding_tax_credit` = €6,550.00 and `total_member_tax` = €3,450.00 (NOT €10,000)!
        let studio = CorporateProfile::professional_association()
            .irap_sector(IrapSector::Exempt)
            .add_shareholder(Shareholder::professional_associate(
                "Avv. Rossi",
                Rate::ONE_HUNDRED_PERCENT,
                SocialSecurityFund::CassaForense,
            ));
        let r_st = studio.calculate(
            2026,
            &CorporateInput {
                revenue: Money::from_euros(50_000),
                deductible_operating_costs: Money::from_euros(35_000),
                client_withholding_taxes: Money::from_euros(10_000),
                ..Default::default()
            },
        )?;
        assert_eq!(
            r_st.shareholders[0]
                .personal_withholding_tax_credit
                .format_fixed2(),
            "6550.00"
        );
        assert_eq!(r_st.total_member_tax.format_fixed2(), "3450.00");
        Ok(())
    }

    #[test]
    fn unified_director_shareholder_irpef_multi_year_partner_losses_and_share_validation(
    ) -> Result<()> {
        // 1. Unified progressive IRPEF (Art. 3, Art. 8 & Art. 13 TUIR) for Working Shareholder + Linked Director
        //    in a TransparentSrl: €94,800 revenue, €30,000 director fee (€2,400 director GS, €4,800 company GS) ->
        //    €60,000 transparent income + €27,600 taxable director fee = €87,600 unified Reddito Complessivo!
        //    - Art. 13 credit phases out to €0.00 (> €50,000),
        //    - 2026 IRPEF on €87,600 = €6,440 + €7,260 + €16,168 = €29,868.00 exact `total_member_tax`!
        let tsrl = CorporateProfile::transparent_srl()
            .irap_sector(IrapSector::Exempt)
            .add_shareholder(Shareholder::working(
                "Socio Admin",
                Rate::ONE_HUNDRED_PERCENT,
                SocialSecurityFund::InpsMerchants,
            ));
        let r_uni = tsrl.calculate(
            2026,
            &CorporateInput {
                revenue: Money::from_euros(94_800),
                directors: vec![DirectorCompensation::working_shareholder(
                    Money::from_euros(30_000),
                    0,
                )],
                ..Default::default()
            },
        )?;
        assert_eq!(
            r_uni.shareholders[0]
                .personal_irpef
                .as_ref()
                .map(|ir| ir.net_tax.format_fixed2()),
            Some("29868.00".to_owned())
        );
        assert_eq!(r_uni.total_member_tax.format_fixed2(), "29868.00");

        // 2. Multi-year Art. 8 c. 3 TUIR partner loss carryover (2025 -> 2026) + ProfileId tenant isolation:
        let snc_owner = ProfileId::new("snc-alfa")?;
        let other_owner = ProfileId::new("snc-beta")?;
        let snc = CorporateProfile::partnership_snc()
            .with_owner(snc_owner.clone())
            .irap_sector(IrapSector::Exempt)
            .add_shareholder(Shareholder::general_partner(
                "Socio Unico",
                Rate::ONE_HUNDRED_PERCENT,
                SocialSecurityFund::InpsMerchants,
            ));
        let y25 = snc.calculate(
            2025,
            &CorporateInput {
                revenue: Money::from_euros(10_000),
                deductible_operating_costs: Money::from_euros(35_000), // -€25,000 loss
                ledger: CorporateLedger::for_owner(snc_owner),
                ..Default::default()
            },
        )?;
        assert_eq!(
            y25.updated_ledger
                .available_partner_losses("Socio Unico")
                .format_fixed2(),
            "25000.00"
        );

        // Cross-tenant attempt to consume Socio Unico's partner losses on another company MUST fail:
        let hijack = CorporateProfile::partnership_snc()
            .with_owner(other_owner)
            .calculate(
                2026,
                &CorporateInput {
                    revenue: Money::from_euros(20_000),
                    ledger: y25.updated_ledger.clone(),
                    ..Default::default()
                },
            );
        assert!(matches!(hijack, Err(TaxError::UnauthorizedProfile { .. })));

        // Legitimate 2026 continuation: +€20,000 income consumes 80% (€16,000) of prior partner loss,
        // leaving €4,000 taxable (20% floor -> €920 IRPEF) and €9,000 residual partner loss!
        let y26 = snc.calculate(
            2026,
            &CorporateInput {
                revenue: Money::from_euros(20_000),
                ledger: y25.updated_ledger,
                ..Default::default()
            },
        )?;
        assert_eq!(
            y26.shareholders[0]
                .prior_partner_losses_used
                .format_fixed2(),
            "16000.00"
        );
        assert_eq!(
            y26.shareholders[0]
                .net_personal_irpef_after_withholdings
                .format_fixed2(),
            "920.00"
        );
        assert_eq!(
            y26.updated_ledger
                .available_partner_losses("Socio Unico")
                .format_fixed2(),
            "9000.00"
        );

        // 3. InvalidShareholderShares (> 100% and negative share):
        let over_100 = CorporateProfile::srl()
            .shareholders(vec![
                Shareholder::individual("A", Rate::from_percent(60)),
                Shareholder::individual("B", Rate::from_percent(50)),
            ])
            .calculate_revenue(2026, Money::from_euros(10_000));
        assert!(matches!(
            over_100,
            Err(TaxError::InvalidShareholderShares { .. })
        ));
        let negative_share = CorporateProfile::srl()
            .add_shareholder(Shareholder::individual(
                "Neg",
                Rate::from_fraction(rust_decimal::Decimal::new(-10, 2)),
            ))
            .calculate_revenue(2026, Money::from_euros(10_000));
        assert!(matches!(
            negative_share,
            Err(TaxError::InvalidShareholderShares { .. })
        ));
        Ok(())
    }

    #[test]
    fn bank_insurance_2025_vs_2026_interest_caps_snc_art5bis_irap_and_short_year_lump_sum(
    ) -> Result<()> {
        // 1. Bank (L. 199/2025 art. 1 cc. 133–136): €500k revenue, €100k passive interest:
        //    - 2025: 100% deductible in both IRES (€400k base) and IRAP (€400k base)!
        //    - 2026: 96% deductible (€4,000 non-deductible) -> €404,000 base in BOTH IRES and IRAP!
        let bank = CorporateProfile::spa().irap_sector(IrapSector::BankOrFinancial);
        let fin_in = CorporateInput {
            revenue: Money::from_euros(500_000),
            interest_expense: Money::from_euros(100_000),
            ..Default::default()
        };
        let b25 = bank.calculate(2025, &fin_in)?;
        assert_eq!(b25.ires.taxable_base.format_fixed2(), "400000.00");
        assert_eq!(b25.irap.taxable_base.format_fixed2(), "400000.00");

        let b26 = bank.calculate(2026, &fin_in)?;
        assert_eq!(b26.ires.taxable_base.format_fixed2(), "404000.00");
        assert_eq!(b26.irap.taxable_base.format_fixed2(), "404000.00");

        // 2. Insurance (Art. 96 c. 13 TUIR & Art. 7 c. 2 D.Lgs. 446/1997): 96% cap in BOTH 2025 and 2026!
        let ins = CorporateProfile::spa().irap_sector(IrapSector::Insurance);
        for year in [2025, 2026] {
            let r_ins = ins.calculate(year, &fin_in)?;
            assert_eq!(r_ins.ires.taxable_base.format_fixed2(), "404000.00");
            assert_eq!(r_ins.irap.taxable_base.format_fixed2(), "404000.00");
        }

        // 3. SNC IRAP Art. 5-bis natural TUIR regime (80% telephony = €4,000 deducted)
        //    vs `.partnership_irap_art5_option(true)` civil balance-sheet regime (100% = €5,000 deducted):
        let tel_in = CorporateInput {
            revenue: Money::from_euros(100_000),
            partially_deductible_costs: vec![BusinessCostItem::Telephony {
                amount: Money::from_euros(5_000),
            }],
            ..Default::default()
        };
        let r_nat = CorporateProfile::partnership_snc().calculate(2026, &tel_in)?;
        assert_eq!(r_nat.irap.pre_lump_sum_vpn.format_fixed2(), "96000.00");
        let r_opt = CorporateProfile::partnership_snc()
            .partnership_irap_art5_option(true)
            .calculate(2026, &tel_in)?;
        assert_eq!(r_opt.irap.pre_lump_sum_vpn.format_fixed2(), "95000.00");

        // 4. IRAP Art. 11 c. 4-bis tested on `gross_vpn` BEFORE permanent labor (€220k rev - €80k perm staff = €140k raw VPN,
        //    yet gross VPN €220k > €180,999.91 -> €0.00 lump sum!) + Art. 11 c. 4-bis.2 6-month proration of band thresholds:
        let r_staff = CorporateProfile::srl().calculate(
            2026,
            &CorporateInput {
                revenue: Money::from_euros(220_000),
                permanent_staff_cost: Money::from_euros(80_000),
                ..Default::default()
            },
        )?;
        assert_eq!(r_staff.irap.pre_lump_sum_vpn.format_fixed2(), "140000.00");
        assert_eq!(r_staff.irap.lump_sum_deduction, Money::ZERO);

        let r_short_above = CorporateProfile::srl().calculate(
            2026,
            &CorporateInput {
                revenue: Money::from_euros(100_000), // > prorated 6-month €90,500.00 ceiling -> €0!
                active_months: 6,
                ..Default::default()
            },
        )?;
        assert_eq!(r_short_above.irap.lump_sum_deduction, Money::ZERO);

        let r_short_below = CorporateProfile::srl().calculate(
            2026,
            &CorporateInput {
                revenue: Money::from_euros(80_000), // <= prorated 6-month €90,379.96 -> €4,000.00!
                active_months: 6,
                ..Default::default()
            },
        )?;
        assert_eq!(
            r_short_below.irap.lump_sum_deduction.format_fixed2(),
            "4000.00"
        );
        Ok(())
    }

    #[test]
    fn scheduled_vs_paid_advances_explicit_zero_f24_rt_compensation_and_2025_inps_gate(
    ) -> Result<()> {
        // 1. Exact reproduction of the scheduled-vs-paid ledger issue (Quadro RN rigo RN38 / D.L. 69/1989 art. 4):
        //    - 2025: €10,000 income -> €2,300.00 tax -> `scheduled_advances[2026] = €2,300.00`,
        //      while `advances_paid` remains empty!
        //    - 2026 reusing `r25.updated_ledger` with `advances_paid: Money::ZERO`:
        //      `advances_paid == €0.00` and `balance_due == €2,300.00` (NEVER €0.00!).
        //    - Calling `confirm_scheduled_advance_paid(2026)` promotes €2,300.00 to `advances_paid` (`balance_due == €0.00`),
        //      and `.with_advances_paid(Money::ZERO)` still explicitly forces €0.00 paid even on a confirmed ledger!
        let ord = TaxProfile::ordinary();
        let r25 = ord.calculate_revenue(2025, Money::from_euros(10_000))?;
        assert_eq!(r25.total_tax.format_fixed2(), "2300.00");
        assert_eq!(
            r25.updated_ledger.scheduled_advances.get(&2026).copied(),
            Some(Money::from_euros(2_300))
        );
        assert!(!r25.updated_ledger.advances_paid.contains_key(&2026));

        let r26_unpaid = ord.calculate(
            2026,
            &YearInput {
                revenue: Money::from_euros(10_000),
                advances_paid: Money::ZERO,
                ledger: r25.updated_ledger.clone(),
                ..Default::default()
            },
        )?;
        assert_eq!(r26_unpaid.payment_schedule.advances_paid, Money::ZERO);
        assert_eq!(
            r26_unpaid.payment_schedule.balance_due.format_fixed2(),
            "2300.00"
        );

        let mut confirmed_ledger = r25.updated_ledger;
        confirmed_ledger.confirm_scheduled_advance_paid(2026);
        let r26_confirmed = ord.calculate(
            2026,
            &YearInput {
                revenue: Money::from_euros(10_000),
                ledger: confirmed_ledger.clone(),
                ..Default::default()
            },
        )?;
        assert_eq!(r26_confirmed.payment_schedule.balance_due, Money::ZERO);

        let r26_forced_zero = ord.calculate(
            2026,
            &YearInput {
                revenue: Money::from_euros(10_000),
                ledger: confirmed_ledger,
                ..Default::default()
            }
            .with_advances_paid(Money::ZERO),
        )?;
        assert_eq!(r26_forced_zero.payment_schedule.advances_paid, Money::ZERO);
        assert_eq!(
            r26_forced_zero.payment_schedule.balance_due.format_fixed2(),
            "2300.00"
        );

        // Multi-year explicit `0.00 €` advance override in Year 2 (metodo previsionale):
        let multi = ord.calculate_multi_year(
            vec![
                PersonalYearEntry {
                    year: 2025,
                    input: YearInput::from_revenue(Money::from_euros(10_000)),
                    ..Default::default()
                },
                PersonalYearEntry {
                    year: 2026,
                    input: YearInput::from_revenue(Money::from_euros(10_000))
                        .with_advances_paid(Money::ZERO),
                    ..Default::default()
                },
            ],
            None,
        )?;
        assert_eq!(multi.years[1].tax_report.payment_schedule.advances_paid, Money::ZERO);
        assert_eq!(
            multi.years[1]
                .tax_report
                .payment_schedule
                .balance_due
                .format_fixed2(),
            "2300.00"
        );

        // 2. CorporateLedger equivalent (`scheduled_ires_advances` vs `ires_advances_paid`):
        let srl = CorporateProfile::srl().irap_sector(IrapSector::Exempt);
        let c25 = srl.calculate_revenue(2025, Money::from_euros(10_000))?;
        assert!(!c25.updated_ledger.ires_advances_paid.contains_key(&2026));
        let c26_unpaid = srl.calculate(
            2026,
            &CorporateInput {
                revenue: Money::from_euros(10_000),
                ires_advances_paid: Money::ZERO,
                ledger: c25.updated_ledger,
                ..Default::default()
            },
        )?;
        assert_eq!(
            c26_unpaid.ires_payment_schedule.balance_due.format_fixed2(),
            "2400.00"
        );

        // 3. F24 horizontal balance compensation across Quadro RT (`1100`, Art. 17 D.Lgs. 241/1997):
        let inv_profile = TaxProfile::investment_only();
        let inv_rep = inv_profile.calculate(
            2026,
            &YearInput {
                advances_paid: Money::from_euros(400),
                investments: vec![InvestmentItem::CapitalGainRt {
                    amount: Money::from_euros(5_000), // 26% = €1,300.00 RT tax
                    white_list: false,
                }],
                ..Default::default()
            },
        )?;
        assert_eq!(inv_rep.payment_schedule.balance_due.format_fixed2(), "900.00");
        let inv_f24 = build_personal_f24_schedule(&inv_profile, &inv_rep, None, Money::ZERO);
        assert_eq!(inv_f24.total_scheduled_payments.format_fixed2(), "900.00");

        // 4. L. 207/2024 art. 1 c. 186 first-enrollment -50% IVS discount NOT applied before 2025:
        let merch_first = TaxProfile::ordinary()
            .social_security(SocialSecurityFund::InpsMerchants)
            .inps_discount(InpsDiscount::FirstEnrollment2025FiftyPercent);
        let r24_no_disc = merch_first.calculate_revenue(2024, Money::from_euros(10_000))?;
        // 2024 Merchant minimale €18,415 * 24.48% = €4,507.99 + €7.44 maternity = €4,515.43 (100%, no -50%!)
        assert_eq!(r24_no_disc.social_security_due.format_fixed2(), "4515.43");
        Ok(())
    }

    #[test]
    fn forecast_2027_vs_2028_block_f24_advances_credit_notes_and_auto_cash_inps() -> Result<()> {
        // 1. Forecast horizon rule (`LATEST_FINALIZED_YEAR = 2026`, `MAX_SUPPORTED_YEAR = 2027`):
        //    - `2027` (`+1` year) succeeds with `is_provisional_forecast == true` and enacted 2027 laws
        //      (Cassa Forense 18% subjective rate; Bank 97% passive-interest deductibility per L. 199/2025),
        //    - `2028` (`+2` years, since 2027 has not concluded) MUST fail with `UnsupportedYear { year: 2028 }`!
        assert_eq!(LATEST_FINALIZED_YEAR, 2026);
        assert_eq!(MAX_SUPPORTED_YEAR, 2027);
        assert!(matches!(
            YearConstants::for_year(2028),
            Err(TaxError::UnsupportedYear { year: 2028 })
        ));
        assert!(matches!(
            TaxProfile::ordinary().calculate_revenue(2028, Money::from_euros(30_000)),
            Err(TaxError::UnsupportedYear { year: 2028 })
        ));
        assert!(matches!(
            compute_invoices_and_vat(2028, VatPeriodicity::Monthly, &[], &[], Money::ZERO, Money::ZERO),
            Err(TaxError::UnsupportedYear { year: 2028 })
        ));

        // 2027 Cassa Forense 18% enacted step-up (€100k * 18% = €18,000 subj + €4,000 integ = €22,000):
        let lawyer = TaxProfile::ordinary().social_security(SocialSecurityFund::CassaForense);
        let r27_law = lawyer.calculate_revenue(2027, Money::from_euros(100_000))?;
        assert!(r27_law.is_provisional_forecast);
        assert_eq!(r27_law.deductible_social_security.format_fixed2(), "18000.00");
        assert_eq!(r27_law.social_security_due.format_fixed2(), "22000.00");

        // 2027 Bank 97% passive-interest deductibility (L. 199/2025 art. 1 cc. 133–136):
        // €500k revenue, €100k passive interest -> €97k deductible -> €403,000 base in both IRES and IRAP!
        let bank = CorporateProfile::spa().irap_sector(IrapSector::BankOrFinancial);
        let b27 = bank.calculate(
            2027,
            &CorporateInput {
                revenue: Money::from_euros(500_000),
                interest_expense: Money::from_euros(100_000),
                ..Default::default()
            },
        )?;
        assert!(b27.is_provisional_forecast);
        assert_eq!(b27.ires.taxable_base.format_fixed2(), "403000.00");
        assert_eq!(b27.irap.taxable_base.format_fixed2(), "403000.00");

        // 2. `build_personal_f24_schedule` for `2027` (and even custom `2029` via `for_year_or_latest`)
        //    emits ALL 2028 tax advances (`1790`/`1791`) AND variable INPS advances (`PXX`)!
        let gs_forf = TaxProfile::flat_rate(ActivitySector::Professional)
            .social_security(SocialSecurityFund::InpsSeparate);
        let r27_gs = gs_forf.calculate_revenue(2027, Money::from_euros(50_000))?;
        let f24_27 = build_personal_f24_schedule(&gs_forf, &r27_gs, None, Money::ZERO);
        assert!(f24_27.next_year_inps_variable_advance_total.is_positive());
        assert!(f24_27.events.iter().any(|ev| {
            ev.due_date == (2028, 6, 30)
                && ev.items.iter().any(|it| it.code == "1790" && it.reference_year == 2028)
                && ev.items.iter().any(|it| it.code == "PXX" && it.reference_year == 2028)
        }));
        assert!(f24_27.events.iter().any(|ev| {
            ev.due_date == (2028, 11, 30)
                && ev.items.iter().any(|it| it.code == "1791" && it.reference_year == 2028)
                && ev.items.iter().any(|it| it.code == "PXX" && it.reference_year == 2028)
        }));

        // 3. Active & Passive Credit Notes (`TD04`/`TD08`, Art. 26 c. 2 D.P.R. 633/1972):
        //    - Active invoice €10,000 (+€2,200 VAT, €2,000 withholding) + TD04 credit note -€2,000 (-€440 VAT, -€400 wh)
        //      -> net revenue €8,000.00, active VAT €1,760.00, withholding €1,600.00!
        //    - Passive invoice €3,000 (+€660 VAT) + supplier TD04 credit note -€500 (-€110 VAT)
        //      -> net operating cost €2,500.00, detractable VAT €550.00 -> M03 VAT due = €1,210.00!
        let (agg_cn, vat_cn) = compute_invoices_and_vat(
            2027,
            VatPeriodicity::Monthly,
            &[
                ActiveInvoice::new(3, Money::from_euros(10_000), VatRate::Standard22)
                    .with_withholding(Rate::from_percent(20)),
                ActiveInvoice::credit_note(3, Money::from_euros(2_000), VatRate::Standard22)
                    .with_withholding(Rate::from_percent(20)),
            ],
            &[
                PassiveInvoice::new(
                    3,
                    Money::from_euros(3_000),
                    VatRate::Standard22,
                    ExpenseCategory::OrdinaryBusiness,
                ),
                PassiveInvoice::new(
                    3,
                    Money::from_euros(-500), // negative net_amount directly supported too!
                    VatRate::Standard22,
                    ExpenseCategory::OrdinaryBusiness,
                ),
            ],
            Money::ZERO,
            Money::ZERO,
        )?;
        assert!(vat_cn.is_provisional_forecast);
        assert_eq!(agg_cn.net_revenue.format_fixed2(), "8000.00");
        assert_eq!(agg_cn.total_withholding_taxes.format_fixed2(), "1600.00");
        assert_eq!(agg_cn.deductible_operating_costs.format_fixed2(), "2500.00");
        assert_eq!(vat_cn.periods[2].payment_due.format_fixed2(), "1210.00");

        // 4. Multi-year `2025..=2027` automatic cash-principle INPS Gestione Separata deduction
        //    (Art. 1 c. 64 L. 190/2014) + `ProvisionalForecastYears` warning on 2027:
        //    - 2025 (Year 1, €50k -> €39k base -> €10,167.30 GS -> €10,167.00 Quadro RR Saldo): €0 paid in 2025 -> `auto_deducted_contributions == €0.00`!
        //    - 2026 (Year 2, €50k): pays €10,167.00 Saldo 2025 + €8,133.84 (80%) Acconti 2026 = €18,300.84 cash paid!
        //    - 2027 (Year 3, €50k): pays €2,033.00 Saldo 2026 (€10,167 - €8,134) + €8,133.84 Acconti 2027 = €10,166.84 cash paid!
        let sim_25_27 = gs_forf.calculate_multi_year(
            (2025..=2027)
                .map(|year| PersonalYearEntry {
                    year,
                    active_invoices: vec![ActiveInvoice::new(
                        6,
                        Money::from_euros(50_000),
                        VatRate::ZeroExempt,
                    )],
                    ..Default::default()
                })
                .collect(),
            None,
        )?;
        assert_eq!(sim_25_27.years[0].auto_deducted_contributions, Money::ZERO);
        assert_eq!(
            sim_25_27.years[1]
                .auto_deducted_contributions
                .format_fixed2(),
            "18300.84"
        );
        assert_eq!(
            sim_25_27.years[2]
                .auto_deducted_contributions
                .format_fixed2(),
            "10166.84"
        );
        assert!(matches!(
            sim_25_27.warnings.as_slice(),
            [SimulationWarning::ProvisionalForecastYears {
                forecast_years,
                baseline_statutory_year: 2026,
                ..
            }] if forecast_years.as_slice() == [2027]
        ));
        Ok(())
    }

    #[test]
    fn electronic_invoice_stamp_duty_thresholds_deferrals_and_f24_codes() -> Result<()> {
        // 1. Threshold (> €77.47), VAT alternativity (Art. 6 Tabella D.P.R. 642/1972), explicit bollo, & TD04 credit note:
        let (agg_mix, vat_mix) = compute_invoices_and_vat(
            2026,
            VatPeriodicity::Monthly,
            &[
                // €77.47 exact -> exempt (€0.00)
                ActiveInvoice::new(1, Money::from_cents(7_747), VatRate::ZeroExempt)
                    .with_auto_stamp_duty(true),
                // €77.48 -> triggers €2.00 (+€2.00 recharged to revenue)
                ActiveInvoice::new(1, Money::from_cents(7_748), VatRate::ZeroExempt)
                    .with_auto_stamp_duty(true),
                // Standard 22% VAT invoice -> Auto triggers €0.00 (VAT/bollo alternativity)
                ActiveInvoice::new(2, Money::from_euros(1_000), VatRate::Standard22)
                    .with_auto_stamp_duty(true),
                // Mixed VAT + Art. 15 exempt line -> Explicit €2.00 (already in net_amount: add_to_revenue = false)
                ActiveInvoice::new(5, Money::from_euros(500), VatRate::Standard22)
                    .with_stamp_duty(Money::from_euros(2), false),
                // TD04 VAT-exempt credit note > €77.47 -> still owes +€2.00 stamp duty, never negative, and no +€2 revenue!
                ActiveInvoice::credit_note(10, Money::from_euros(200), VatRate::ZeroExempt)
                    .with_auto_stamp_duty(true),
            ],
            &[],
            Money::ZERO,
            Money::ZERO,
        )?;
        assert_eq!(agg_mix.total_stamp_duty, Money::from_euros(6));
        assert_eq!(agg_mix.recharged_stamp_duty, Money::from_euros(2));
        // Net revenue = 77.47 + 77.48 + 2.00 (recharged) + 1000.00 + 500.00 - 200.00 = 1456.95
        assert_eq!(agg_mix.net_revenue.format_fixed2(), "1456.95");
        assert_eq!(vat_mix.total_stamp_duty_accrued, Money::from_euros(6));
        assert_eq!(vat_mix.stamp_duty_paid_in_year, Money::from_euros(4));
        assert_eq!(vat_mix.stamp_duty_carried_to_next_year, Money::from_euros(2));
        // Q1 (€2, code 2521) + Q2 (€2, code 2522) <= €5,000 -> both deferred to Nov 30, 2026; Q4 (€2, code 2524) -> Feb 28, 2027!
        assert_eq!(vat_mix.stamp_duty_liquidations.len(), 3);
        assert_eq!(vat_mix.stamp_duty_liquidations[0].f24_code, "2521");
        assert_eq!(vat_mix.stamp_duty_liquidations[0].due_date, (2026, 11, 30));
        assert!(vat_mix.stamp_duty_liquidations[0].deferred);
        assert_eq!(vat_mix.stamp_duty_liquidations[1].f24_code, "2522");
        assert_eq!(vat_mix.stamp_duty_liquidations[1].due_date, (2026, 11, 30));
        assert!(vat_mix.stamp_duty_liquidations[1].deferred);
        assert_eq!(vat_mix.stamp_duty_liquidations[2].f24_code, "2524");
        assert_eq!(vat_mix.stamp_duty_liquidations[2].due_date, (2027, 2, 28));
        assert!(!vat_mix.stamp_duty_liquidations[2].deferred);

        // 2. Historical regimes:
        //    - 2018: single annual 2501 within 120 days -> (2019, 4, 30)
        //    - 2019: 20th-day quarterly without deferral -> Q1 2521 on (2019, 4, 20)
        //    - 2021: €250 deferral cap -> Q1 €200 + Q2 €100 = €300 > €250 -> both paid on (2021, 9, 30)
        //    - 2026 > €5,000 Q1: Q1 €5,002 paid (2026, 5, 31), Q2 €100 paid (2026, 9, 30)
        //    - 2027 Q4: 2028 is a leap year -> Q4 2524 due (2028, 2, 29)!
        let (_, vat_2018) = compute_invoices_and_vat(
            2018,
            VatPeriodicity::Exempt,
            &[ActiveInvoice::new(3, Money::from_euros(500), VatRate::ZeroExempt).with_auto_stamp_duty(false)],
            &[],
            Money::ZERO,
            Money::ZERO,
        )?;
        assert_eq!(vat_2018.stamp_duty_liquidations[0].f24_code, "2501");
        assert_eq!(vat_2018.stamp_duty_liquidations[0].due_date, (2019, 4, 30));
        assert_eq!(vat_2018.stamp_duty_paid_in_year, Money::ZERO);
        assert_eq!(vat_2018.stamp_duty_carried_to_next_year, Money::from_euros(2));

        let (_, vat_2019) = compute_invoices_and_vat(
            2019,
            VatPeriodicity::Exempt,
            &[ActiveInvoice::new(2, Money::from_euros(500), VatRate::ZeroExempt).with_auto_stamp_duty(false)],
            &[],
            Money::ZERO,
            Money::ZERO,
        )?;
        assert_eq!(vat_2019.stamp_duty_liquidations[0].f24_code, "2521");
        assert_eq!(vat_2019.stamp_duty_liquidations[0].due_date, (2019, 4, 20));

        let (_, vat_2021) = compute_invoices_and_vat(
            2021,
            VatPeriodicity::Exempt,
            &[
                ActiveInvoice::new(2, Money::from_euros(500), VatRate::ZeroExempt)
                    .with_stamp_duty(Money::from_euros(200), false),
                ActiveInvoice::new(5, Money::from_euros(500), VatRate::ZeroExempt)
                    .with_stamp_duty(Money::from_euros(100), false),
            ],
            &[],
            Money::ZERO,
            Money::ZERO,
        )?;
        assert_eq!(vat_2021.stamp_duty_liquidations[0].due_date, (2021, 9, 30));
        assert!(vat_2021.stamp_duty_liquidations[0].deferred);
        assert_eq!(vat_2021.stamp_duty_liquidations[1].due_date, (2021, 9, 30));
        assert!(!vat_2021.stamp_duty_liquidations[1].deferred);

        let (_, vat_over_5k) = compute_invoices_and_vat(
            2026,
            VatPeriodicity::Exempt,
            &[
                ActiveInvoice::new(2, Money::from_euros(10_000), VatRate::ZeroExempt)
                    .with_stamp_duty(Money::from_euros(5_002), false),
                ActiveInvoice::new(5, Money::from_euros(1_000), VatRate::ZeroExempt)
                    .with_stamp_duty(Money::from_euros(100), false),
            ],
            &[],
            Money::ZERO,
            Money::ZERO,
        )?;
        assert_eq!(vat_over_5k.stamp_duty_liquidations[0].due_date, (2026, 5, 31));
        assert_eq!(vat_over_5k.stamp_duty_liquidations[1].due_date, (2026, 9, 30));

        let (_, vat_2027_leap) = compute_invoices_and_vat(
            2027,
            VatPeriodicity::Exempt,
            &[ActiveInvoice::new(12, Money::from_euros(500), VatRate::ZeroExempt).with_auto_stamp_duty(false)],
            &[],
            Money::ZERO,
            Money::ZERO,
        )?;
        assert_eq!(vat_2027_leap.stamp_duty_liquidations[0].f24_code, "2524");
        assert_eq!(vat_2027_leap.stamp_duty_liquidations[0].due_date, (2028, 2, 29));
        Ok(())
    }

    #[test]
    fn stamp_duty_forfettario_non_deductibility_vs_ordinary_and_corporate_cash_deductibility() -> Result<()> {
        let four_quarterly_invoices = |recharged: bool| {
            vec![
                ActiveInvoice::new(2, Money::from_euros(2_500), VatRate::ZeroExempt)
                    .with_auto_stamp_duty(recharged),
                ActiveInvoice::new(5, Money::from_euros(2_500), VatRate::ZeroExempt)
                    .with_auto_stamp_duty(recharged),
                ActiveInvoice::new(8, Money::from_euros(2_500), VatRate::ZeroExempt)
                    .with_auto_stamp_duty(recharged),
                ActiveInvoice::new(11, Money::from_euros(2_500), VatRate::ZeroExempt)
                    .with_auto_stamp_duty(recharged),
            ]
        };

        // 1. Regime Forfettario (Art. 1 c. 64 L. 190/2014 & Risposta AdE n. 428/2022):
        //    - Recharged bollo (`+€8.00` across 4 invoices) enters `gross_revenue` (€10,008.00) and
        //      is taxed on `78%` (€7,806.24 base),
        //    - Paid bollo (€6.00 in 2026; €2.00 Q4-2026 + €6.00 Q1..Q3-2027 = €8.00 in 2027) is NEVER
        //      deducted analytically (`auto_deducted_stamp_duty == €0.00`), not even against concurrent
        //      €20,000 Quadro RC employment income!
        //    - F24 schedule emits `2521`, `2522`, `2523` on Nov 30 and `2524` on Feb 28/29.
        let fr_profile = TaxProfile::flat_rate(ActivitySector::Professional);
        let fr_sim = fr_profile.calculate_multi_year(
            vec![
                PersonalYearEntry {
                    year: 2026,
                    input: YearInput {
                        additional_income: Money::from_euros(20_000),
                        ..Default::default()
                    },
                    vat_periodicity: VatPeriodicity::Exempt,
                    active_invoices: four_quarterly_invoices(true),
                    ..Default::default()
                },
                PersonalYearEntry {
                    year: 2027,
                    input: YearInput {
                        additional_income: Money::from_euros(20_000),
                        ..Default::default()
                    },
                    vat_periodicity: VatPeriodicity::Exempt,
                    active_invoices: four_quarterly_invoices(true),
                    ..Default::default()
                },
            ],
            None,
        )?;
        assert_eq!(fr_sim.years[0].tax_report.gross_revenue, Money::from_euros(10_008));
        assert_eq!(fr_sim.years[0].tax_report.taxable_income.format_fixed2(), "7806.00");
        assert_eq!(fr_sim.years[0].stamp_duty_paid_in_year, Money::from_euros(6));
        assert_eq!(fr_sim.years[0].auto_deducted_stamp_duty, Money::ZERO);
        assert_eq!(
            fr_sim.years[0]
                .tax_report
                .ordinary_irpef
                .as_ref()
                .map(|rn| rn.total_deductions),
            Some(Money::ZERO)
        );
        assert_eq!(fr_sim.years[1].stamp_duty_paid_in_year, Money::from_euros(8));
        assert_eq!(fr_sim.years[1].auto_deducted_stamp_duty, Money::ZERO);
        let nov_30_2026 = fr_sim.years[0]
            .f24_schedule
            .events
            .iter()
            .find(|e| e.due_date == (2026, 11, 30));
        assert!(nov_30_2026.is_some_and(|ev| {
            ev.items.iter().any(|i| i.code == "2521" && i.amount == Money::from_euros(2))
                && ev.items.iter().any(|i| i.code == "2522" && i.amount == Money::from_euros(2))
                && ev.items.iter().any(|i| i.code == "2523" && i.amount == Money::from_euros(2))
        }));
        assert!(fr_sim.years[0]
            .f24_schedule
            .events
            .iter()
            .any(|e| e.due_date == (2027, 2, 28)
                && e.items.iter().any(|i| i.code == "2524" && i.amount == Money::from_euros(2))));

        // 2. Regime Ordinario IRPEF (Art. 54 c. 1 & Art. 99 c. 1 TUIR):
        //    When issuer absorbs €8/yr bollo (`recharged = false`) on €10,000 VAT-exempt fees:
        //    - 2026: deducts €6.00 paid in 2026 -> taxable_income = €9,994.00
        //    - 2027: deducts €2.00 (Q4 2026 paid Feb 28, 2027) + €6.00 (Q1..Q3 2027) = €8.00 -> taxable_income = €9,992.00
        let ord_sim = TaxProfile::ordinary().calculate_multi_year(
            vec![
                PersonalYearEntry {
                    year: 2026,
                    vat_periodicity: VatPeriodicity::Exempt,
                    active_invoices: four_quarterly_invoices(false),
                    ..Default::default()
                },
                PersonalYearEntry {
                    year: 2027,
                    vat_periodicity: VatPeriodicity::Exempt,
                    active_invoices: four_quarterly_invoices(false),
                    ..Default::default()
                },
            ],
            None,
        )?;
        assert_eq!(ord_sim.years[0].auto_deducted_stamp_duty, Money::from_euros(6));
        assert_eq!(ord_sim.years[0].tax_report.taxable_income, Money::from_euros(9_994));
        assert_eq!(ord_sim.years[1].auto_deducted_stamp_duty, Money::from_euros(8));
        assert_eq!(ord_sim.years[1].tax_report.taxable_income, Money::from_euros(9_992));

        // 3. Corporate S.r.l. (Art. 99, c. 1 TUIR) + corporate F24 schedule:
        let srl = CorporateProfile::srl()
            .add_shareholder(Shareholder::individual("Founder", Rate::ONE_HUNDRED_PERCENT));
        let corp_sim = srl.calculate_multi_year(
            vec![
                CorporateYearEntry {
                    year: 2026,
                    vat_periodicity: VatPeriodicity::Exempt,
                    active_invoices: four_quarterly_invoices(false),
                    ..Default::default()
                },
                CorporateYearEntry {
                    year: 2027,
                    vat_periodicity: VatPeriodicity::Exempt,
                    active_invoices: four_quarterly_invoices(false),
                    ..Default::default()
                },
            ],
            None,
        )?;
        assert_eq!(corp_sim.years[0].stamp_duty_paid_in_year, Money::from_euros(6));
        assert_eq!(corp_sim.years[0].corporate_report.ires.taxable_base, Money::from_euros(9_994));
        assert_eq!(corp_sim.years[1].stamp_duty_paid_in_year, Money::from_euros(8));
        assert_eq!(corp_sim.years[1].corporate_report.ires.taxable_base, Money::from_euros(9_992));
        assert!(corp_sim.years[1]
            .f24_schedule
            .events
            .iter()
            .any(|e| e.due_date == (2028, 2, 29)
                && e.items.iter().any(|i| i.code == "2524" && i.amount == Money::from_euros(2))));
        Ok(())
    }

    #[test]
    fn quadro_lm_rr_whole_euro_rounding_f24_credit_compensation_and_carryover() -> Result<()> {
        let owner = ProfileId::new("synth-gs-1")?;
        let profile = TaxProfile::flat_rate(ActivitySector::OtherActivities)
            .with_owner(owner.clone())
            .startup(true)
            .activity_start_year(2021)
            .social_security(SocialSecurityFund::InpsSeparate);

        // Synthetic 4-year cycle exercising:
        // - Year 1 (2022): €40,001 revenue -> LM34 = round(26,800.67) = €26,801, LM39 (5%) = €1,340,
        //   GS (26.23%) = €7,029.90 -> RR Saldo = €7,030; 2023 GS 80% advance (26.23%) = €5,623.92 ->
        //   two equal 40% installments of €2,811.96 + €2,811.96 (no 1-cent asymmetry!).
        // - Year 2 (2023): €4,500 revenue -> LM34 = €3,015, cash INPS paid in 2023 = €7,030 + €5,623.92 = €12,653.92
        //   -> LM35 = €12,654 -> LM36 = €0 -> LM39 = €0!
        //   Tax credit `1792` = €1,340 (from 2023 advances); INPS RR due = round(3,015 * 26.23% = 790.83) = €791,
        //   RR advances = round(5,623.92) = €5,624 -> INPS `PXX (2023)` credit = €4,833!
        // - Year 3 (2024): €6,000 revenue -> LM34 = €4,020, cash INPS = €0 (paid €628.82 - compensated €628.82 = €0),
        //   LM39 (5%) = €201, offset by €1,340 carried `LM43` credit -> €1,139 new tax credit!
        //   On 2025 F24, €201 of `1792` credit offsets `1790/1791` (€201), leaving €938 carried into 2025 `LM43`.
        // - Year 4 (2025): €65,000 revenue -> LM34 = €43,550, LM39 (5%) = €2,178, minus €938 `LM43` credit
        //   and €201 advances paid -> `1792` Saldo = €1,039!
        let sim = profile.calculate_multi_year(
            vec![
                PersonalYearEntry {
                    year: 2022,
                    input: YearInput {
                        revenue: Money::from_euros(40_001),
                        ledger: TaxLedger::for_owner(owner),
                        ..Default::default()
                    },
                    ..Default::default()
                },
                PersonalYearEntry {
                    year: 2023,
                    input: YearInput::from_revenue(Money::from_euros(4_500)),
                    ..Default::default()
                },
                PersonalYearEntry {
                    year: 2024,
                    input: YearInput::from_revenue(Money::from_euros(6_000)),
                    ..Default::default()
                },
                PersonalYearEntry {
                    year: 2025,
                    input: YearInput::from_revenue(Money::from_euros(65_000)),
                    ..Default::default()
                },
            ],
            None,
        )?;

        let y22 = &sim.years[0];
        assert_eq!(y22.tax_report.taxable_income, Money::from_euros(26_801));
        assert_eq!(y22.tax_report.total_tax, Money::from_euros(1_340));
        assert_eq!(
            y22.f24_schedule.current_year_inps_var_saldo,
            Money::from_euros(7_030)
        );
        let pxx_2023_adv: Vec<Money> = y22
            .f24_schedule
            .events
            .iter()
            .flat_map(|ev| &ev.items)
            .filter(|it| it.code == "PXX" && it.reference_year == 2023 && it.amount.is_positive())
            .map(|it| it.amount)
            .collect();
        assert_eq!(
            pxx_2023_adv,
            vec![Money::from_cents(281_196), Money::from_cents(281_196)]
        );

        let y23 = &sim.years[1];
        assert_eq!(y23.tax_report.total_tax, Money::ZERO);
        assert_eq!(
            y23.tax_report.payment_schedule.tax_credit,
            Money::from_euros(1_340)
        );
        // 2024 F24 events (inside y23's F24 schedule) must both net to €0.00 via vertical PXX (2023) compensation!
        assert_eq!(y23.f24_schedule.total_scheduled_payments, Money::ZERO);
        assert_eq!(
            y23.f24_schedule.uncompensated_tax_credit,
            Money::from_euros(1_340)
        );
        assert_eq!(
            y23.f24_schedule.remaining_inps_credits.get(&2023).copied(),
            Some(Money::from_euros(4_204))
        );

        let y25 = &sim.years[3];
        assert_eq!(y25.auto_deducted_contributions, Money::ZERO);
        assert_eq!(y25.tax_report.total_tax, Money::from_euros(2_178));
        assert_eq!(
            y25.tax_report.payment_schedule.prior_credit_applied,
            Money::from_euros(938)
        );
        assert_eq!(
            y25.tax_report.payment_schedule.advances_paid,
            Money::from_euros(201)
        );
        assert_eq!(
            y25.tax_report.payment_schedule.balance_due,
            Money::from_euros(1_039)
        );

        // Risposta AdE n. 400/E/2019 negative LM35 recapture & ProfileId ledger ownership guard:
        let neg_lm35 = profile.calculate(
            2025,
            &YearInput {
                revenue: Money::from_euros(10_000),
                deducted_contributions: Money::from_euros(-500),
                ledger: sim.final_ledger.clone(),
                ..Default::default()
            },
        )?;
        // €10,000 * 67% = €6,700; LM36 = €6,700 - (-€500) = €7,200!
        assert_eq!(neg_lm35.taxable_income, Money::from_euros(7_200));

        let other_profile = TaxProfile::flat_rate(ActivitySector::OtherActivities)
            .with_owner(ProfileId::new("synth-gs-other")?);
        let mismatch = other_profile.calculate(
            2026,
            &YearInput {
                revenue: Money::from_euros(10_000),
                ledger: sim.final_ledger,
                ..Default::default()
            },
        );
        assert!(matches!(mismatch, Err(TaxError::UnauthorizedProfile { .. })));
        Ok(())
    }

    #[test]
    fn complete_istat_ateco_catalog_2007_2021_2022_2025_and_dlgs_81_2025_raccordo() -> Result<()> {
        // 1. Verify exact official ISTAT counts and 100% operational subcategory coverage across all 4 editions
        let expected_counts = [
            (AtecoVersion::Ateco2007, 3_138, 1_224),
            (AtecoVersion::Ateco2021, 3_140, 1_226),
            (AtecoVersion::Ateco2022, 3_157, 1_241),
            (AtecoVersion::Ateco2025, 3_257, 1_290),
        ];
        for (ver, total_expected, sub_expected) in expected_counts {
            assert_eq!(ver.entries().len(), total_expected);
            let subs: Vec<&AtecoEntry> = ver.subcategories().collect();
            assert_eq!(subs.len(), sub_expected);
            for entry in &subs {
                assert!(!entry.title.is_empty());
                assert!(
                    entry.sector.is_some(),
                    "missing sector on {:?} {}",
                    ver,
                    entry.code
                );
                assert!(entry.profitability_coefficient().is_some());
                if ver == AtecoVersion::Ateco2025 {
                    assert!(entry.title_en.is_some());
                    assert!(entry.primary_legacy_2022_code.is_some());
                }
            }
        }

        // 2. Statutory 9-row table consistency across 2016..=2026
        assert_eq!(STATUTORY_ATECO_SECTORS.len(), 9);
        for grp in &STATUTORY_ATECO_SECTORS {
            assert_eq!(
                grp.sector.profitability_coefficient(),
                grp.profitability_coefficient
            );
            assert_eq!(grp.sector.title_it(), grp.title_it);
            assert_eq!(grp.sector.revenue_cap_for_year(2017)?, grp.revenue_cap_2016_2018);
            assert_eq!(grp.sector.revenue_cap_for_year(2020)?, grp.revenue_cap_2019_2022);
            assert_eq!(grp.sector.revenue_cap_for_year(2025)?, grp.revenue_cap_2023_onwards);
        }

        // 3. Dotted vs undotted AdE/Quadro LM lookup & ICT/Software 67% vs Professional 78%
        let sw_2022 = resolve_ateco_for_year(2022, "620100")?;
        assert_eq!(sw_2022.entry.version, AtecoVersion::Ateco2022);
        assert_eq!(sw_2022.entry.code, "62.01.00");
        assert_eq!(sw_2022.entry.compact_code(), "620100");
        assert_eq!(sw_2022.sector, ActivitySector::OtherActivities);
        assert_eq!(sw_2022.profitability_coefficient, Rate::from_percent(67));
        assert_eq!(sw_2022.revenue_cap, Money::from_euros(65_000));

        let sw_2025 = resolve_ateco_for_year(2025, "62.10.00")?;
        assert_eq!(sw_2025.entry.version, AtecoVersion::Ateco2025);
        assert_eq!(sw_2025.sector, ActivitySector::OtherActivities);
        assert_eq!(sw_2025.profitability_coefficient, Rate::from_percent(67));
        assert_eq!(sw_2025.revenue_cap, Money::from_euros(85_000));

        // Legacy 2007/2022 code "62.01.00" still resolves in 2025/2026 via cross-version fallback!
        let sw_legacy_in_2026 = TaxProfile::flat_rate_from_ateco_in_year(2026, "62.01.00")?
            .startup(true)
            .calculate_revenue(2026, Money::from_euros(10_000))?;
        assert_eq!(sw_legacy_in_2026.taxable_income, Money::from_euros(6_700));

        // 4. Art. 1 D.Lgs. 81/2025 moved-division cases in ATECO 2025:
        //    - 95.31.10 (auto repair, ex 45.20.10) -> 40% WholesaleAndRetail (NOT 67%!)
        //    - 47.82.00 in ATECO 2025 (retail of auto parts, ex 45.32.00) -> 40% WholesaleAndRetail,
        //      whereas 47.82.01 in ATECO 2022 (street vending of textiles) -> 54% StreetVendingOther!
        //    - 93.13.01 in ATECO 2025 (ex 85.51.00) -> 78% Professional!
        let auto_repair_25 = resolve_ateco_for_year(2026, "95.31.10")?;
        assert_eq!(auto_repair_25.sector, ActivitySector::WholesaleAndRetail);
        assert_eq!(auto_repair_25.profitability_coefficient, Rate::from_percent(40));
        assert_eq!(auto_repair_25.entry.primary_legacy_2022_code, Some("45.20.10"));

        let auto_parts_25 = resolve_ateco_for_year(2025, "47.82.00")?;
        assert_eq!(auto_parts_25.sector, ActivitySector::WholesaleAndRetail);
        assert_eq!(auto_parts_25.profitability_coefficient, Rate::from_percent(40));

        let street_22 = resolve_ateco_for_year(2022, "47.82.01")?;
        assert_eq!(street_22.sector, ActivitySector::StreetVendingOther);
        assert_eq!(street_22.profitability_coefficient, Rate::from_percent(54));

        let fitness_edu_25 = resolve_ateco_for_year(2025, "93.13.01")?;
        assert_eq!(fitness_edu_25.sector, ActivitySector::Professional);
        assert_eq!(fitness_edu_25.profitability_coefficient, Rate::from_percent(78));

        // 5. Historical sector cap check (41.20.00 Construction: €25k in 2016 -> €65k in 2019 -> €85k in 2023)
        assert_eq!(
            resolve_ateco_for_year(2016, "41.20.00")?.revenue_cap,
            Money::from_euros(25_000)
        );
        assert_eq!(
            resolve_ateco_for_year(2019, "41.20.00")?.revenue_cap,
            Money::from_euros(65_000)
        );
        assert_eq!(
            resolve_ateco_for_year(2023, "41.20.00")?.revenue_cap,
            Money::from_euros(85_000)
        );

        // 6. Ambiguous mixed division ("46") is rejected; "46.1" is uniform 62% in 2022,
        //    mixed in 2025 (because 46.18.41..45 moved from 45 at 40%), while "46.11" is uniform 62% in 2025!
        assert!(matches!(
            TaxProfile::flat_rate_from_ateco("46"),
            Err(TaxError::InvalidAtecoCode { .. })
        ));
        assert_eq!(
            resolve_ateco_for_year(2022, "46.1")?.profitability_coefficient,
            Rate::from_percent(62)
        );
        assert!(matches!(
            resolve_ateco_for_year(2025, "46.1"),
            Err(TaxError::InvalidAtecoCode { .. })
        ));
        assert_eq!(
            resolve_ateco_for_year(2025, "46.11")?.profitability_coefficient,
            Rate::from_percent(62)
        );
        let hits = search_ateco(AtecoVersion::Ateco2025, "programmazione informatica", true);
        assert!(hits.iter().any(|e| e.code == "62.10.00"));
        Ok(())
    }
}

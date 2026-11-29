//! Multi-year historical & `+1` forecast tax simulation (`2016..=2027`), sliding recent-year
//! windows (e.g. evaluating the last 5 years out of 10 years of invoices), automatic propagation
//! of *Cassetto* ledgers, *Saldo e Acconto* advances, *IVA* credits/*Acconto IVA*, *INPS* advances,
//! and cash-principle mandatory social-security deductions (*Art. 10, c. 1, lett. e TUIR* &
//! *Art. 1, c. 64, L. 190/2014*), plus structured **gap** and **provisional forecast** warnings.

use serde::{Deserialize, Serialize};

use crate::constants::{YearConstants, LATEST_FINALIZED_YEAR};
use crate::corporate::{CorporateInput, CorporateLedger, CorporateProfile, CorporateReport};
use crate::engine::{TaxLedger, TaxReport, YearInput};
use crate::error::Result;
use crate::money::Money;
use crate::profile::{SocialSecurityFund, TaxProfile, TaxRegime};
use crate::social_security::compute_social_security;
use crate::vat::{
    build_corporate_f24_schedule, build_personal_f24_schedule, compute_invoices_and_vat,
    ActiveInvoice, F24Schedule, PassiveInvoice, VatAnnualReport, VatPeriodicity,
};

/// Non-fatal precision or data-continuity warning emitted during a multi-year calculation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SimulationWarning {
    /// One or more intermediate calendar years are missing between `previous_year` and `resume_year`
    /// (e.g. `2022, 2023` followed by `2025`, missing `2024`).
    ///
    /// Because `resume_year - 1` is missing, historical tax/VAT/INPS advances paid during `resume_year`
    /// and any carryovers generated in the missing year(s) cannot be inferred automatically, reducing
    /// the precision of `resume_year`'s *Saldo* (unless explicit `advances_paid` were supplied).
    /// Full *Saldo e Acconto* precision automatically resumes from `resume_year + 1` onwards.
    MissingIntermediateYears {
        /// Last available year before the gap.
        previous_year: i32,
        /// First available year after the gap.
        resume_year: i32,
        /// Missing intermediate calendar years (`previous_year + 1 .. resume_year`).
        missing_years: Vec<i32>,
        /// Human-readable explanation of the precision impact.
        message: String,
    },

    /// A multi-year archive was intentionally sliced to the most recent `analyzed_years_count` years
    /// (e.g. analyzing the last 5 years out of 10 years of historical invoices).
    TruncatedHistoricalWindow {
        /// Total years provided in the archive before slicing.
        total_years_supplied: usize,
        /// First year included in the analyzed window.
        analyzed_from_year: i32,
        /// Final year included in the analyzed window.
        analyzed_to_year: i32,
        /// Human-readable note on *Saldo e Acconto* convergence.
        message: String,
    },

    /// One or more simulated years exceed [`LATEST_FINALIZED_YEAR`] (e.g. `2027` `+1` forecast year)
    /// and therefore combine already-enacted multi-year statutory rules with provisional pre-ISTAT
    /// social-security ceilings from [`LATEST_FINALIZED_YEAR`].
    ProvisionalForecastYears {
        /// Simulated calendar year(s) using provisional `+1` forecast constants.
        forecast_years: Vec<i32>,
        /// Latest finalized statutory baseline year (`2026`).
        baseline_statutory_year: i32,
        /// Human-readable explanation for UI display.
        message: String,
    },
}

/// Single year input inside a personal/freelance multi-year run (supports direct [`YearInput`]
/// fields, raw [`ActiveInvoice`] / [`PassiveInvoice`] lists incl. `TD04`/`TD08` credit notes, or both).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PersonalYearEntry {
    /// Calendar tax year (`2016..=2027`; `2028+` returns [`crate::error::TaxError::UnsupportedYear`]).
    pub year: i32,
    /// Base annual input (any invoices below are added on top of `input`).
    pub input: YearInput,
    /// Optional VAT periodicity (`Exempt`, `Monthly`, or `QuarterlyByOption`).
    pub vat_periodicity: VatPeriodicity,
    /// Optional active sales invoices & credit notes (`TD04`/`TD08`) issued/collected in `year`.
    pub active_invoices: Vec<ActiveInvoice>,
    /// Optional passive purchase invoices/receipts & supplier credit notes in `year`.
    pub passive_invoices: Vec<PassiveInvoice>,
    /// Optional explicit *Quadro RR* variable *INPS* advances paid in `year` (auto-propagated
    /// from `year - 1` when `None` and `year - 1` is consecutive).
    pub inps_variable_advances_paid: Option<Money>,
}

/// Year-by-year output of [`TaxProfile::calculate_multi_year`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonalYearOutcome {
    /// Calendar tax year.
    pub year: i32,
    /// Mandatory social-security contributions automatically deducted by cash principle in `year`
    /// (*Art. 10, c. 1, lett. e TUIR* & *Art. 1, c. 64, L. 190/2014*; `0.00 €` when caller supplied
    /// an explicit `deducted_contributions` value).
    #[serde(default)]
    pub auto_deducted_contributions: Money,
    /// Electronic-invoice virtual stamp duty (*Imposta di bollo*) actually paid via F24 during calendar `year`
    /// (`Q1`..`Q3` of `year` plus, when `year - 1` is consecutive, `Q4`/annual carried from `year - 1`).
    #[serde(default)]
    pub stamp_duty_paid_in_year: Money,
    /// Portion of `stamp_duty_paid_in_year` automatically deducted from taxable business/professional income
    /// (`100%` in *Regime Ordinario* or `> 100,000 €` disqualified *Forfettario* per *Art. 54, c. 1 & Art. 99, c. 1 TUIR*;
    /// **`0.00 €` in active *Regime Forfettario*** per *Art. 1, c. 64, L. 190/2014* & *Risposta AdE n. 428/2022*).
    #[serde(default)]
    pub auto_deducted_stamp_duty: Money,
    /// Personal income, investment, and social-security report.
    pub tax_report: TaxReport,
    /// Periodic & annual VAT + virtual stamp-duty report (`VatPeriodicity::Exempt` when not applicable).
    pub vat_report: VatAnnualReport,
    /// Complete chronological *Modello F24* payment schedule for `year`.
    pub f24_schedule: F24Schedule,
}

/// Complete result of a multi-year personal/freelance simulation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonalMultiYearReport {
    /// Chronological per-year outcomes.
    pub years: Vec<PersonalYearOutcome>,
    /// Final *Cassetto* [`TaxLedger`] at the end of the simulation.
    pub final_ledger: TaxLedger,
    /// Continuity or window-slicing warnings (empty when all analyzed years are contiguous).
    pub warnings: Vec<SimulationWarning>,
}

/// Single year input inside a corporate/partnership multi-year run.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CorporateYearEntry {
    /// Calendar tax year (`2016..=2026`).
    pub year: i32,
    /// Base corporate input (any invoices below are added on top of `input`).
    pub input: CorporateInput,
    /// Optional VAT periodicity (`Monthly`, `QuarterlyByOption`, or `Exempt`).
    pub vat_periodicity: VatPeriodicity,
    /// Optional active sales invoices issued in `year`.
    pub active_invoices: Vec<ActiveInvoice>,
    /// Optional passive purchase invoices/receipts in `year`.
    pub passive_invoices: Vec<PassiveInvoice>,
}

/// Year-by-year output of [`CorporateProfile::calculate_multi_year`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CorporateYearOutcome {
    /// Calendar tax year.
    pub year: i32,
    /// Electronic-invoice virtual stamp duty (*Imposta di bollo*) paid in cash during calendar `year`
    /// and deducted under *Art. 99, c. 1 TUIR*.
    #[serde(default)]
    pub stamp_duty_paid_in_year: Money,
    /// Corporate *IRES*, *IRAP*, director, and shareholder report.
    pub corporate_report: CorporateReport,
    /// Periodic & annual VAT + virtual stamp-duty report.
    pub vat_report: VatAnnualReport,
    /// Complete chronological *Modello F24* payment schedule for `year`.
    pub f24_schedule: F24Schedule,
}

/// Complete result of a multi-year corporate/partnership simulation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CorporateMultiYearReport {
    /// Chronological per-year outcomes.
    pub years: Vec<CorporateYearOutcome>,
    /// Final [`CorporateLedger`] at the end of the simulation.
    pub final_ledger: CorporateLedger,
    /// Continuity or window-slicing warnings (empty when all analyzed years are contiguous).
    pub warnings: Vec<SimulationWarning>,
}

fn slice_and_warn<T>(
    mut entries: Vec<T>,
    year_of: fn(&T) -> i32,
    window_last_years: Option<usize>,
    warnings: &mut Vec<SimulationWarning>,
) -> Vec<T> {
    entries.sort_by_key(year_of);
    let total = entries.len();
    if let Some(keep) = window_last_years {
        if keep > 0 && total > keep {
            let sliced = entries.split_off(total - keep);
            let from_y = year_of(&sliced[0]);
            let to_y = year_of(&sliced[sliced.len() - 1]);
            warnings.push(SimulationWarning::TruncatedHistoricalWindow {
                total_years_supplied: total,
                analyzed_from_year: from_y,
                analyzed_to_year: to_y,
                message: format!(
                    "Sliced {total} supplied years to the last {keep} years ({from_y}..={to_y}); \
                     Saldo e Acconto is exact from year 2 of the window onwards."
                ),
            });
            return sliced;
        }
    }
    entries
}

fn record_gap_warning(prev_year: i32, curr_year: i32, warnings: &mut Vec<SimulationWarning>) {
    let missing: Vec<i32> = ((prev_year + 1)..curr_year).collect();
    warnings.push(SimulationWarning::MissingIntermediateYears {
        previous_year: prev_year,
        resume_year: curr_year,
        missing_years: missing.clone(),
        message: format!(
            "Missing intermediate tax year(s) {missing:?} between {prev_year} and {curr_year}: \
             automatic prior-year advances and carryovers for {curr_year} cannot be inferred, \
             so {curr_year} Saldo precision may be approximate unless explicit advances were supplied."
        ),
    });
}

fn record_forecast_warning(forecast_years: Vec<i32>, warnings: &mut Vec<SimulationWarning>) {
    if forecast_years.is_empty() {
        return;
    }
    warnings.push(SimulationWarning::ProvisionalForecastYears {
        forecast_years: forecast_years.clone(),
        baseline_statutory_year: LATEST_FINALIZED_YEAR,
        message: format!(
            "Forecast tax year(s) {forecast_years:?} exceed finalized statutory year {LATEST_FINALIZED_YEAR}: \
             enacted multi-year laws are applied alongside provisional {LATEST_FINALIZED_YEAR} pre-ISTAT social-security thresholds."
        ),
    });
}

#[derive(Debug, Clone, Copy, Default)]
struct PriorCashSocialSecurityState {
    /// Q4 of `Y - 1` Artisan/Merchant fixed minimum paid on Feb 16 of `Y`.
    inps_fixed_q4: Money,
    /// `Y - 1` whole-Euro *Quadro RR* variable IVS or Gestione Separata balance (*Saldo*) paid on June 30 of `Y`.
    inps_var_saldo: Money,
    /// Prior-year *Quadro RR* *INPS* credits compensated on F24 during calendar year `Y`
    /// (subtracted from `Y`'s deductible *INPS* under *Risposta AdE n. 400/E/2019*).
    inps_credit_compensated: Money,
    /// `Y - 1` professional *Cassa* autoliquidazione balance above minimum paid during `Y`.
    cassa_balance: Money,
}

/// Computes mandatory social-security contributions actually paid in cash during calendar year `Y`
/// (*Art. 10, c. 1, lett. e TUIR*, *Art. 1, c. 64, L. 190/2014*, & *Risposta AdE n. 400/E/2019*)
/// on a non-circular pensionable base.
fn compute_cash_social_security_in_year(
    profile: &TaxProfile,
    constants: &YearConstants,
    year_input: &YearInput,
    is_consecutive: bool,
    prior_ss: PriorCashSocialSecurityState,
    inps_adv_paid: Money,
) -> Money {
    let Some(ss_cfg) = profile.social_security else {
        return Money::ZERO;
    };
    if ss_cfg.fund == SocialSecurityFund::ComplementaryPension {
        return Money::ZERO;
    }

    let (default_base, is_active_fr) = match profile.regime {
        TaxRegime::FlatRate(settings) => {
            let immediate_exit = constants
                .flat_rate
                .immediate_exit_cap
                .is_some_and(|cap| year_input.revenue > cap);
            if immediate_exit {
                (
                    (year_input.revenue + year_input.additional_income)
                        .saturating_sub_zero(year_input.deductions),
                    false,
                )
            } else {
                (
                    year_input
                        .revenue
                        .max_amount(Money::ZERO)
                        .mul_rate(settings.sector.profitability_coefficient())
                        .round_euros(),
                    true,
                )
            }
        }
        TaxRegime::Ordinary => (
            (year_input.revenue + year_input.additional_income)
                .saturating_sub_zero(year_input.deductions),
            false,
        ),
        TaxRegime::InvestmentOnly => (Money::ZERO, false),
    };
    let base = year_input
        .social_security_base_override
        .unwrap_or(default_base);
    let curr_ss = compute_social_security(
        &constants.social_security,
        &ss_cfg,
        base,
        year_input.revenue,
        is_active_fr,
    );

    match ss_cfg.fund {
        SocialSecurityFund::InpsArtisans | SocialSecurityFund::InpsMerchants => {
            // Paid in calendar year Y: Q1 (May 16), Q2 (Aug 20), Q3 (Nov 16) of Y +
            // (if consecutive) Q4 of Y-1 (Feb 16 Y) + Y-1 variable Saldo (Jun 30 Y) + Y variable advances (Jun/Nov Y)
            // minus any prior-year INPS credit compensated on F24 in Y (Risposta AdE 400/E/2019).
            let curr_q1_q2_q3: Money = curr_ss
                .fixed_quarterly_installments
                .iter()
                .take(3)
                .copied()
                .sum();
            let (from_prev, comp) = if is_consecutive {
                (
                    prior_ss.inps_fixed_q4 + prior_ss.inps_var_saldo,
                    prior_ss.inps_credit_compensated,
                )
            } else {
                (Money::ZERO, Money::ZERO)
            };
            from_prev + curr_q1_q2_q3 + inps_adv_paid - comp
        }
        SocialSecurityFund::InpsSeparate => {
            let (from_prev, comp) = if is_consecutive {
                (prior_ss.inps_var_saldo, prior_ss.inps_credit_compensated)
            } else {
                (Money::ZERO, Money::ZERO)
            };
            from_prev + inps_adv_paid - comp
        }
        SocialSecurityFund::CassaForense
        | SocialSecurityFund::Inarcassa
        | SocialSecurityFund::Enpam
        | SocialSecurityFund::Cnpadc
        | SocialSecurityFund::Cipag
        | SocialSecurityFund::Enpacl
        | SocialSecurityFund::Enpap
        | SocialSecurityFund::Enpab => {
            // Paid in calendar year Y: current-year minimum/Quota A deductible contributions +
            // (if consecutive) Y-1 autoliquidazione deductible balance above minimum!
            let min_ss = compute_social_security(
                &constants.social_security,
                &ss_cfg,
                Money::ZERO,
                year_input.revenue,
                is_active_fr,
            );
            let curr_min_ded = curr_ss.deductible_amount.min_amount(min_ss.deductible_amount);
            let from_prev = if is_consecutive {
                prior_ss.cassa_balance
            } else {
                Money::ZERO
            };
            curr_min_ded + from_prev
        }
        SocialSecurityFund::InpsAgriculture
        | SocialSecurityFund::InpsEmployees
        | SocialSecurityFund::InpsPublicEmployees
        | SocialSecurityFund::InpsEntertainment => curr_ss.deductible_amount,
        SocialSecurityFund::ComplementaryPension => Money::ZERO,
    }
}

fn next_prior_cash_social_security_state(
    profile: &TaxProfile,
    constants: &YearConstants,
    tax_report: &TaxReport,
    f24_schedule: &F24Schedule,
) -> PriorCashSocialSecurityState {
    let (Some(ss_cfg), Some(ss_rep)) = (&profile.social_security, &tax_report.social_security)
    else {
        return PriorCashSocialSecurityState::default();
    };
    let is_active_fr = tax_report
        .flat_rate
        .as_ref()
        .is_some_and(|fr| !fr.immediate_ordinary_exit);

    match ss_cfg.fund {
        SocialSecurityFund::InpsArtisans | SocialSecurityFund::InpsMerchants => {
            PriorCashSocialSecurityState {
                inps_fixed_q4: ss_rep
                    .fixed_quarterly_installments
                    .get(3)
                    .copied()
                    .unwrap_or(Money::ZERO),
                inps_var_saldo: f24_schedule.current_year_inps_var_saldo,
                inps_credit_compensated: f24_schedule.inps_credit_compensated_in_next_year,
                cassa_balance: Money::ZERO,
            }
        }
        SocialSecurityFund::InpsSeparate => PriorCashSocialSecurityState {
            inps_fixed_q4: Money::ZERO,
            inps_var_saldo: f24_schedule.current_year_inps_var_saldo,
            inps_credit_compensated: f24_schedule.inps_credit_compensated_in_next_year,
            cassa_balance: Money::ZERO,
        },
        SocialSecurityFund::CassaForense
        | SocialSecurityFund::Inarcassa
        | SocialSecurityFund::Enpam
        | SocialSecurityFund::Cnpadc
        | SocialSecurityFund::Cipag
        | SocialSecurityFund::Enpacl
        | SocialSecurityFund::Enpap
        | SocialSecurityFund::Enpab => {
            let min_ss = compute_social_security(
                &constants.social_security,
                ss_cfg,
                Money::ZERO,
                tax_report.gross_revenue,
                is_active_fr,
            );
            let curr_min_ded = ss_rep
                .deductible_amount
                .min_amount(min_ss.deductible_amount);
            PriorCashSocialSecurityState {
                inps_fixed_q4: Money::ZERO,
                inps_var_saldo: Money::ZERO,
                inps_credit_compensated: Money::ZERO,
                cassa_balance: ss_rep.deductible_amount.saturating_sub_zero(curr_min_ded),
            }
        }
        _ => PriorCashSocialSecurityState::default(),
    }
}

impl TaxProfile {
    /// Runs a multi-year simulation across `entries` (`2016..=2027`), optionally slicing to the
    /// most recent `window_last_years` (e.g. `Some(5)` on a 10-year invoice archive).
    ///
    /// Automatically chains *RT*/*Crypto* loss carryovers, historical tax advances, *IVA* credits &
    /// `88%` Dec 27 *Acconto IVA*, *INPS* variable advances, and cash-principle mandatory social-security
    /// deductions (*Art. 10, c. 1, lett. e TUIR* & *Art. 1, c. 64, L. 190/2014*) across consecutive years,
    /// while emitting [`SimulationWarning::MissingIntermediateYears`] on gaps and
    /// [`SimulationWarning::ProvisionalForecastYears`] when `2027` is included.
    ///
    /// # Errors
    ///
    /// Returns [`crate::error::TaxError`] if any analyzed year is outside `2016..=2027` (e.g. `2028+`)
    /// or ledger ownership fails.
    pub fn calculate_multi_year(
        &self,
        entries: Vec<PersonalYearEntry>,
        window_last_years: Option<usize>,
    ) -> Result<PersonalMultiYearReport> {
        let mut warnings = Vec::new();
        let selected = slice_and_warn(entries, |e| e.year, window_last_years, &mut warnings);

        let mut outcomes = Vec::with_capacity(selected.len());
        let mut forecast_years = Vec::new();
        let mut running_ledger = selected
            .first()
            .map_or_else(TaxLedger::default, |first| first.input.ledger.clone());
        let mut prev_year_opt: Option<i32> = None;
        let mut auto_next_tax_advance = Money::ZERO;
        let mut auto_next_inps_advance = Money::ZERO;
        let mut prior_ss_state = PriorCashSocialSecurityState::default();
        let mut auto_vat_credit = Money::ZERO;
        let mut auto_vat_hist_base = Money::ZERO;
        let mut prev_stamp_duty_carried = Money::ZERO;

        for entry in selected {
            let constants = YearConstants::for_year(entry.year)?;
            if constants.is_provisional_forecast {
                forecast_years.push(entry.year);
            }

            let is_consecutive = match prev_year_opt {
                None => false,
                Some(prev_y) if entry.year == prev_y + 1 => true,
                Some(prev_y) => {
                    if entry.year > prev_y + 1 {
                        record_gap_warning(prev_y, entry.year, &mut warnings);
                    }
                    running_ledger.scheduled_advances.remove(&entry.year);
                    running_ledger.carried_tax_credit = Money::ZERO;
                    running_ledger.carried_inps_credits.clear();
                    auto_next_tax_advance = Money::ZERO;
                    auto_next_inps_advance = Money::ZERO;
                    prior_ss_state = PriorCashSocialSecurityState::default();
                    auto_vat_credit = Money::ZERO;
                    auto_vat_hist_base = Money::ZERO;
                    prev_stamp_duty_carried = Money::ZERO;
                    false
                }
            };

            let (inv_agg, vat_report) = compute_invoices_and_vat(
                entry.year,
                entry.vat_periodicity,
                &entry.active_invoices,
                &entry.passive_invoices,
                if is_consecutive {
                    auto_vat_credit
                } else {
                    Money::ZERO
                },
                if is_consecutive {
                    auto_vat_hist_base
                } else {
                    Money::ZERO
                },
            )?;

            let inps_adv_paid = entry
                .inps_variable_advances_paid
                .unwrap_or(if is_consecutive {
                    auto_next_inps_advance
                } else {
                    Money::ZERO
                })
                .max_amount(Money::ZERO);

            let stamp_duty_paid_in_year = (if is_consecutive {
                prev_stamp_duty_carried
            } else {
                Money::ZERO
            }) + vat_report.stamp_duty_paid_in_year;

            let mut year_input = entry.input.clone();
            year_input.revenue = year_input.revenue + inv_agg.net_revenue;
            let is_ordinary_business_regime = match self.regime {
                TaxRegime::Ordinary => true,
                TaxRegime::FlatRate(_) => constants
                    .flat_rate
                    .immediate_exit_cap
                    .is_some_and(|cap| year_input.revenue > cap),
                TaxRegime::InvestmentOnly => false,
            };
            // Art. 1 c. 64 L. 190/2014 & Risposta AdE n. 428/2022: analytical business costs & virtual
            // stamp duty are NOT deductible in active Regime Forfettario (even against concurrent Quadro RC
            // employment income); in Regime Ordinario / disqualified >100k Forfettario, both passive business
            // costs and F24 cash stamp duty are deductible under Art. 54 c. 1 & Art. 99 c. 1 TUIR!
            let auto_deducted_stamp_duty = if is_ordinary_business_regime {
                year_input.deductions = (year_input.deductions
                    + inv_agg.deductible_operating_costs
                    + stamp_duty_paid_in_year)
                    .max_amount(Money::ZERO);
                stamp_duty_paid_in_year
            } else {
                Money::ZERO
            };
            year_input.tax_credits.extend(inv_agg.personal_tax_credits);

            // Auto-populate cash-principle `deducted_contributions` (Art. 10 c. 1 lett. e TUIR /
            // Art. 1 c. 64 L. 190/2014 / Risposta AdE n. 400/E/2019) unless the caller supplied
            // an explicit non-zero value (positive or negative) or override!
            let auto_deducted_contributions = if entry.input.deducted_contributions_override.is_none()
                && entry.input.deducted_contributions.is_zero()
            {
                let auto_ss = compute_cash_social_security_in_year(
                    self,
                    &constants,
                    &year_input,
                    is_consecutive,
                    prior_ss_state,
                    inps_adv_paid,
                );
                year_input.deducted_contributions = auto_ss;
                auto_ss
            } else {
                Money::ZERO
            };

            let paid_tax_advances = match entry.input.advances_paid_override {
                Some(explicit) => explicit.max_amount(Money::ZERO),
                None if entry.input.advances_paid.is_positive() => entry.input.advances_paid,
                None => running_ledger
                    .advances_paid
                    .get(&entry.year)
                    .copied()
                    .unwrap_or(if is_consecutive {
                        auto_next_tax_advance
                    } else {
                        Money::ZERO
                    })
                    .max_amount(Money::ZERO),
            };
            let total_prepayments = paid_tax_advances + inv_agg.total_withholding_taxes;
            year_input.advances_paid = total_prepayments;
            year_input.advances_paid_override = Some(total_prepayments);
            year_input.ledger = running_ledger;

            let tax_report = self.calculate_with_constants(&constants, &year_input)?;
            let f24_schedule = build_personal_f24_schedule(
                self,
                &tax_report,
                Some(&vat_report),
                inps_adv_paid,
            );

            running_ledger = tax_report.updated_ledger.clone();
            running_ledger.carried_tax_credit = f24_schedule.uncompensated_tax_credit;
            running_ledger.carried_inps_credits = f24_schedule.remaining_inps_credits.clone();
            auto_next_tax_advance = tax_report.payment_schedule.next_year_advance_total;
            auto_next_inps_advance = f24_schedule.next_year_inps_variable_advance_total;
            prior_ss_state = next_prior_cash_social_security_state(
                self,
                &constants,
                &tax_report,
                &f24_schedule,
            );
            auto_vat_credit = vat_report.ending_vat_credit;
            auto_vat_hist_base = vat_report.next_year_historical_advance_base;
            prev_stamp_duty_carried = vat_report.stamp_duty_carried_to_next_year;
            prev_year_opt = Some(entry.year);

            outcomes.push(PersonalYearOutcome {
                year: entry.year,
                auto_deducted_contributions,
                stamp_duty_paid_in_year,
                auto_deducted_stamp_duty,
                tax_report,
                vat_report,
                f24_schedule,
            });
        }

        record_forecast_warning(forecast_years, &mut warnings);

        Ok(PersonalMultiYearReport {
            years: outcomes,
            final_ledger: running_ledger,
            warnings,
        })
    }
}

impl CorporateProfile {
    /// Runs a multi-year corporate/partnership simulation across `entries` (`2016..=2026`),
    /// optionally slicing to the most recent `window_last_years` (e.g. `Some(5)` out of 10 years).
    ///
    /// Automatically chains *Art. 84* `80%/100%` *IRES* losses, *Art. 96* *ROL* & interest pools
    /// (including the statutory 2018 -> 2019 *D.Lgs. 142/2018* accounting *ROL* sterilization),
    /// *IRES* & *IRAP* historical advances, cash *IRAP* paid for the dual *IRES* deduction, and
    /// periodic *IVA* credits/*Acconto IVA*, while emitting [`SimulationWarning::MissingIntermediateYears`]
    /// if any intermediate year is missing.
    ///
    /// # Errors
    ///
    /// Returns [`crate::error::TaxError`] if any analyzed year is outside `2016..=2026` or ledger
    /// ownership fails.
    pub fn calculate_multi_year(
        &self,
        entries: Vec<CorporateYearEntry>,
        window_last_years: Option<usize>,
    ) -> Result<CorporateMultiYearReport> {
        let mut warnings = Vec::new();
        let selected = slice_and_warn(entries, |e| e.year, window_last_years, &mut warnings);

        let mut outcomes = Vec::with_capacity(selected.len());
        let mut forecast_years = Vec::new();
        let mut running_ledger = selected
            .first()
            .map_or_else(CorporateLedger::default, |first| first.input.ledger.clone());
        let mut prev_year_opt: Option<i32> = None;
        let mut auto_next_ires_adv = Money::ZERO;
        let mut auto_next_irap_adv = Money::ZERO;
        let mut prev_irap_balance_due = Money::ZERO;
        let mut auto_vat_credit = Money::ZERO;
        let mut auto_vat_hist_base = Money::ZERO;
        let mut prev_stamp_duty_carried = Money::ZERO;

        for entry in selected {
            let constants = YearConstants::for_year(entry.year)?;
            if constants.is_provisional_forecast {
                forecast_years.push(entry.year);
            }

            let is_consecutive = match prev_year_opt {
                None => false,
                Some(prev_y) if entry.year == prev_y + 1 => true,
                Some(prev_y) => {
                    if entry.year > prev_y + 1 {
                        record_gap_warning(prev_y, entry.year, &mut warnings);
                    }
                    running_ledger.scheduled_ires_advances.remove(&entry.year);
                    running_ledger.scheduled_irap_advances.remove(&entry.year);
                    auto_next_ires_adv = Money::ZERO;
                    auto_next_irap_adv = Money::ZERO;
                    prev_irap_balance_due = Money::ZERO;
                    auto_vat_credit = Money::ZERO;
                    auto_vat_hist_base = Money::ZERO;
                    prev_stamp_duty_carried = Money::ZERO;
                    false
                }
            };

            // D.Lgs. 142/2018 art. 13 transitional rule: unused pre-2019 accounting ROL was sterilized entering 2019.
            if entry.year >= 2019 && prev_year_opt.is_some_and(|py| py <= 2018) {
                running_ledger.rol_carryovers.retain(|r| r.origin_year >= 2019);
            }

            let (inv_agg, vat_report) = compute_invoices_and_vat(
                entry.year,
                entry.vat_periodicity,
                &entry.active_invoices,
                &entry.passive_invoices,
                if is_consecutive {
                    auto_vat_credit
                } else {
                    Money::ZERO
                },
                if is_consecutive {
                    auto_vat_hist_base
                } else {
                    Money::ZERO
                },
            )?;

            // Art. 99, c. 1 TUIR: virtual stamp duty on e-invoices is 100% deductible in the fiscal year paid!
            let stamp_duty_paid_in_year = (if is_consecutive {
                prev_stamp_duty_carried
            } else {
                Money::ZERO
            }) + vat_report.stamp_duty_paid_in_year;

            let mut corp_input = entry.input.clone();
            corp_input.revenue = corp_input.revenue + inv_agg.net_revenue;
            corp_input.deductible_operating_costs = (corp_input.deductible_operating_costs
                + inv_agg.deductible_operating_costs
                + stamp_duty_paid_in_year)
                .max_amount(Money::ZERO);
            corp_input
                .partially_deductible_costs
                .extend(inv_agg.partially_deductible_costs);
            corp_input.client_withholding_taxes =
                corp_input.client_withholding_taxes + inv_agg.total_withholding_taxes;

            let paid_ires_adv = match entry.input.ires_advances_paid_override {
                Some(explicit) => explicit.max_amount(Money::ZERO),
                None if entry.input.ires_advances_paid.is_positive() => {
                    entry.input.ires_advances_paid
                }
                None => running_ledger
                    .ires_advances_paid
                    .get(&entry.year)
                    .copied()
                    .unwrap_or(if is_consecutive {
                        auto_next_ires_adv
                    } else {
                        Money::ZERO
                    })
                    .max_amount(Money::ZERO),
            };
            let paid_irap_adv = match entry.input.irap_advances_paid_override {
                Some(explicit) => explicit.max_amount(Money::ZERO),
                None if entry.input.irap_advances_paid.is_positive() => {
                    entry.input.irap_advances_paid
                }
                None => running_ledger
                    .irap_advances_paid
                    .get(&entry.year)
                    .copied()
                    .unwrap_or(if is_consecutive {
                        auto_next_irap_adv
                    } else {
                        Money::ZERO
                    })
                    .max_amount(Money::ZERO),
            };
            corp_input.ires_advances_paid = paid_ires_adv;
            corp_input.ires_advances_paid_override = Some(paid_ires_adv);
            corp_input.irap_advances_paid = paid_irap_adv;
            corp_input.irap_advances_paid_override = Some(paid_irap_adv);

            if is_consecutive && corp_input.irap_paid_in_year.is_none() {
                // Cash IRAP paid in year Y = Y-1 IRAP balance paid in June Y + Y IRAP advances actually paid in Y!
                corp_input.irap_paid_in_year = Some(prev_irap_balance_due + paid_irap_adv);
            }
            corp_input.ledger = running_ledger;

            let corporate_report = self.calculate_with_constants(&constants, &corp_input)?;
            let f24_schedule = build_corporate_f24_schedule(&corporate_report, Some(&vat_report));

            running_ledger = corporate_report.updated_ledger.clone();
            auto_next_ires_adv = corporate_report.ires_payment_schedule.next_year_advance_total;
            auto_next_irap_adv = corporate_report.irap_payment_schedule.next_year_advance_total;
            prev_irap_balance_due = corporate_report.irap_payment_schedule.balance_due;
            auto_vat_credit = vat_report.ending_vat_credit;
            auto_vat_hist_base = vat_report.next_year_historical_advance_base;
            prev_stamp_duty_carried = vat_report.stamp_duty_carried_to_next_year;
            prev_year_opt = Some(entry.year);

            outcomes.push(CorporateYearOutcome {
                year: entry.year,
                stamp_duty_paid_in_year,
                corporate_report,
                vat_report,
                f24_schedule,
            });
        }

        record_forecast_warning(forecast_years, &mut warnings);

        Ok(CorporateMultiYearReport {
            years: outcomes,
            final_ledger: running_ledger,
            warnings,
        })
    }
}

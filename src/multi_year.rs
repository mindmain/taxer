//! Multi-year historical tax simulation (`2016..=2026`), sliding recent-year windows
//! (e.g. evaluating the last 5 years out of 10 years of invoices), automatic propagation
//! of *Cassetto* ledgers, *Saldo e Acconto* advances, *IVA* credits/*Acconto IVA*, and *INPS*
//! advances, plus structured **gap warnings** whenever an intermediate year is missing.

use serde::{Deserialize, Serialize};

use crate::corporate::{CorporateInput, CorporateLedger, CorporateProfile, CorporateReport};
use crate::engine::{TaxLedger, TaxReport, YearInput};
use crate::error::Result;
use crate::money::Money;
use crate::profile::TaxProfile;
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
}

/// Single year input inside a personal/freelance multi-year run (supports direct [`YearInput`]
/// fields, raw [`ActiveInvoice`] / [`PassiveInvoice`] lists, or both).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PersonalYearEntry {
    /// Calendar tax year (`2016..=2026`).
    pub year: i32,
    /// Base annual input (any invoices below are added on top of `input`).
    pub input: YearInput,
    /// Optional VAT periodicity (`Exempt`, `Monthly`, or `QuarterlyByOption`).
    pub vat_periodicity: VatPeriodicity,
    /// Optional active sales invoices issued/collected in `year`.
    pub active_invoices: Vec<ActiveInvoice>,
    /// Optional passive purchase invoices/receipts in `year`.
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
    /// Personal income, investment, and social-security report.
    pub tax_report: TaxReport,
    /// Periodic & annual VAT report (`VatPeriodicity::Exempt` when not applicable).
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
    /// Corporate *IRES*, *IRAP*, director, and shareholder report.
    pub corporate_report: CorporateReport,
    /// Periodic & annual VAT report.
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

impl TaxProfile {
    /// Runs a multi-year simulation across `entries` (`2016..=2026`), optionally slicing to the
    /// most recent `window_last_years` (e.g. `Some(5)` on a 10-year invoice archive).
    ///
    /// Automatically chains *RT*/*Crypto* loss carryovers, historical tax advances, *IVA* credits &
    /// `88%` Dec 27 *Acconto IVA*, and *INPS* variable advances across consecutive years, while
    /// emitting a [`SimulationWarning::MissingIntermediateYears`] whenever an intermediate year is missing.
    ///
    /// # Errors
    ///
    /// Returns [`crate::error::TaxError`] if any analyzed year is outside `2016..=2026` or ledger
    /// ownership fails.
    pub fn calculate_multi_year(
        &self,
        entries: Vec<PersonalYearEntry>,
        window_last_years: Option<usize>,
    ) -> Result<PersonalMultiYearReport> {
        let mut warnings = Vec::new();
        let selected = slice_and_warn(entries, |e| e.year, window_last_years, &mut warnings);

        let mut outcomes = Vec::with_capacity(selected.len());
        let mut running_ledger = selected
            .first()
            .map_or_else(TaxLedger::default, |first| first.input.ledger.clone());
        let mut prev_year_opt: Option<i32> = None;
        let mut auto_next_tax_advance = Money::ZERO;
        let mut auto_next_inps_advance = Money::ZERO;
        let mut auto_vat_credit = Money::ZERO;
        let mut auto_vat_hist_base = Money::ZERO;

        for entry in selected {
            let is_consecutive = match prev_year_opt {
                None => false,
                Some(prev_y) if entry.year == prev_y + 1 => true,
                Some(prev_y) => {
                    if entry.year > prev_y + 1 {
                        record_gap_warning(prev_y, entry.year, &mut warnings);
                    }
                    running_ledger.scheduled_advances.remove(&entry.year);
                    auto_next_tax_advance = Money::ZERO;
                    auto_next_inps_advance = Money::ZERO;
                    auto_vat_credit = Money::ZERO;
                    auto_vat_hist_base = Money::ZERO;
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

            let mut year_input = entry.input.clone();
            year_input.revenue = year_input.revenue + inv_agg.net_revenue;
            year_input.deductions = year_input.deductions + inv_agg.deductible_operating_costs;
            year_input.tax_credits.extend(inv_agg.personal_tax_credits);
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

            let tax_report = self.calculate(entry.year, &year_input)?;
            let inps_adv_paid = entry.inps_variable_advances_paid.unwrap_or(if is_consecutive {
                auto_next_inps_advance
            } else {
                Money::ZERO
            });
            let f24_schedule = build_personal_f24_schedule(
                self,
                &tax_report,
                Some(&vat_report),
                inps_adv_paid,
            );

            running_ledger = tax_report.updated_ledger.clone();
            auto_next_tax_advance = tax_report.payment_schedule.next_year_advance_total;
            auto_next_inps_advance = f24_schedule.next_year_inps_variable_advance_total;
            auto_vat_credit = vat_report.ending_vat_credit;
            auto_vat_hist_base = vat_report.next_year_historical_advance_base;
            prev_year_opt = Some(entry.year);

            outcomes.push(PersonalYearOutcome {
                year: entry.year,
                tax_report,
                vat_report,
                f24_schedule,
            });
        }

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
        let mut running_ledger = selected
            .first()
            .map_or_else(CorporateLedger::default, |first| first.input.ledger.clone());
        let mut prev_year_opt: Option<i32> = None;
        let mut auto_next_ires_adv = Money::ZERO;
        let mut auto_next_irap_adv = Money::ZERO;
        let mut prev_irap_balance_due = Money::ZERO;
        let mut auto_vat_credit = Money::ZERO;
        let mut auto_vat_hist_base = Money::ZERO;

        for entry in selected {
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

            let mut corp_input = entry.input.clone();
            corp_input.revenue = corp_input.revenue + inv_agg.net_revenue;
            corp_input.deductible_operating_costs =
                corp_input.deductible_operating_costs + inv_agg.deductible_operating_costs;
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

            let corporate_report = self.calculate(entry.year, &corp_input)?;
            let f24_schedule = build_corporate_f24_schedule(&corporate_report, Some(&vat_report));

            running_ledger = corporate_report.updated_ledger.clone();
            auto_next_ires_adv = corporate_report.ires_payment_schedule.next_year_advance_total;
            auto_next_irap_adv = corporate_report.irap_payment_schedule.next_year_advance_total;
            prev_irap_balance_due = corporate_report.irap_payment_schedule.balance_due;
            auto_vat_credit = vat_report.ending_vat_credit;
            auto_vat_hist_base = vat_report.next_year_historical_advance_base;
            prev_year_opt = Some(entry.year);

            outcomes.push(CorporateYearOutcome {
                year: entry.year,
                corporate_report,
                vat_report,
                f24_schedule,
            });
        }

        Ok(CorporateMultiYearReport {
            years: outcomes,
            final_ledger: running_ledger,
            warnings,
        })
    }
}

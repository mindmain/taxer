//! Tax calculation engine: flat-rate (*forfettario* with `85k` / `100k` statutory caps),
//! progressive *IRPEF* (*ordinario* with statutory Art. 13 & healthcare credit helpers),
//! financial investments (*RT, Crypto RT, RM, RL, IVAFE, RW*), 4-year *Cassetto* FIFO loss
//! carryover, and exact *Saldo e Acconto* payment scheduling.

use std::collections::BTreeMap;

use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};

use crate::constants::{
    AdvanceConstants, FlatRateConstants, InvestmentConstants, IrpefBracket, IrpefCreditConstants,
    YearConstants, HEALTHCARE_FRANCHISE, STANDARD_CREDIT_RATE,
};
use crate::error::{Result, TaxError};
use crate::money::{Money, Rate};
use crate::profile::{
    ActivitySector, FlatRateSettings, ProfileId, SocialSecurityFund, TaxProfile, TaxRegime,
};
use crate::social_security::{compute_social_security, SocialSecurityBreakdown};

const fn default_true() -> bool {
    true
}

/// Tax credit (*detrazione*) reducing gross *IRPEF* under [`TaxRegime::Ordinary`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaxCredit {
    /// Qualifying expense (or fixed credit amount when `rate` is [`Rate::ZERO`]).
    pub expense: Money,
    /// Credit percentage (e.g. `19%`), or [`Rate::ZERO`] for fixed credits.
    pub rate: Rate,
    /// Whether the underlying expense was paid via traceable banking/electronic instruments
    /// (required from `2020` onwards for `19%` credits per *L. 160/2019 art. 1 cc. 679–680*).
    #[serde(default = "default_true")]
    pub traceable: bool,
    /// Whether this credit is exempt from the `2020+` traceability requirement (e.g. medicines,
    /// medical devices, NHS/accredited healthcare, or statutory *Art. 13* work credits).
    #[serde(default)]
    pub exempt_from_traceability: bool,
    /// Whether this credit is subject to the `120k..240k €` *Art. 15, c. 3-bis* phase-out (`2020+`)
    /// and high-income flat cuts (`-260 €` in `2024`; `-440 €` in `2026`).
    #[serde(default)]
    pub subject_to_art15_caps: bool,
}

impl TaxCredit {
    /// Creates a percentage-based *Art. 15* tax credit (`expense * rate`, traceable by default,
    /// subject to `2020+` traceability and high-income caps).
    #[must_use]
    pub const fn percentage(expense: Money, rate: Rate) -> Self {
        Self {
            expense,
            rate,
            traceable: true,
            exempt_from_traceability: false,
            subject_to_art15_caps: true,
        }
    }

    /// Creates a fixed-euro tax credit (not subject to `19%` payment traceability).
    #[must_use]
    pub const fn fixed(amount: Money) -> Self {
        Self {
            expense: amount,
            rate: Rate::ZERO,
            traceable: true,
            exempt_from_traceability: true,
            subject_to_art15_caps: false,
        }
    }

    /// Marks whether the expense was paid with traceable means (`false` = cash payment).
    #[must_use]
    pub const fn with_traceable(mut self, traceable: bool) -> Self {
        self.traceable = traceable;
        self
    }

    /// Overrides whether this credit is exempt from the `2020+` *L. 160/2019* traceability rule
    /// (e.g. pass `false` for a private unaccredited medical visit paid in cash).
    #[must_use]
    pub const fn with_traceability_exemption(mut self, exempt: bool) -> Self {
        self.exempt_from_traceability = exempt;
        self
    }

    /// Healthcare tax credit (*Art. 15, c. 1, lett. c TUIR*): `19%` on the excess above
    /// the statutory `129.11 €` franchise (`HEALTHCARE_FRANCHISE`).
    ///
    /// Exempt from high-income caps (`Art. 15 c. 3-bis`, `-260 €`, `-440 €`) and, by default,
    /// exempt from cash bar as NHS/pharmacy healthcare (call [`.with_traceability_exemption(false)`](Self::with_traceability_exemption)
    /// for private unaccredited visits).
    #[must_use]
    pub fn healthcare(gross_medical_expense: Money) -> Self {
        let qualifying = gross_medical_expense.saturating_sub_zero(HEALTHCARE_FRANCHISE);
        Self {
            expense: qualifying,
            rate: STANDARD_CREDIT_RATE,
            traceable: true,
            exempt_from_traceability: true,
            subject_to_art15_caps: false,
        }
    }

    /// Standard employment income tax credit (*Detrazione Lavoro Dipendente*, `2024..=2026` schedule).
    #[must_use]
    pub fn employment_income(
        overall_income: Money,
        work_days: u16,
        permanent_contract: bool,
    ) -> Self {
        Self::employment_income_for_year(2025, overall_income, work_days, permanent_contract)
    }

    /// Year-aware employment income tax credit (*Art. 13, cc. 1, 1.1 & 6 TUIR*) across `2016..=2026`:
    /// - `2016..=2021`: `1,880 €` (`<= 8k`), `978 + 902 * q` (`8k..=28k`), `978 * q` (`28k..=55k`)
    /// - `2022..=2023`: `1,880 €` (`<= 15k`), `1,910 + 1,190 * q` (`15k..=28k`), `1,910 * q` (`28k..=50k`) + `65 €` (`25k..=35k`)
    /// - `2024..=2026`: `1,955 €` (`<= 15k`), `1,910 + 1,190 * q` (`15k..=28k`), `1,910 * q` (`28k..=50k`) + `65 €` (`25k..=35k`)
    #[must_use]
    pub fn employment_income_for_year(
        year: i32,
        overall_income: Money,
        work_days: u16,
        permanent_contract: bool,
    ) -> Self {
        if work_days == 0 {
            return Self::fixed(Money::ZERO);
        }
        let days = Decimal::from(work_days.min(365));
        let day_ratio = days / Decimal::from(365);
        let inc = overall_income.max_amount(Money::ZERO).decimal();
        let floor = if permanent_contract {
            Decimal::from(690)
        } else {
            Decimal::from(1_380)
        };

        if year <= 2021 {
            let d8k = Decimal::from(8_000);
            let d28k = Decimal::from(28_000);
            let d55k = Decimal::from(55_000);
            let base = if inc <= d8k {
                (Decimal::from(1_880) * day_ratio)
                    .round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero)
                    .max(floor)
            } else if inc <= d28k {
                let q = trunc4((d28k - inc) / Decimal::from(20_000));
                ((Decimal::from(978) + Decimal::from(902) * q) * day_ratio)
                    .round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero)
            } else if inc <= d55k {
                let q = trunc4((d55k - inc) / Decimal::from(27_000));
                (Decimal::from(978) * q * day_ratio)
                    .round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero)
            } else {
                Decimal::ZERO
            };
            return Self::fixed(Money::from_decimal(base));
        }

        let d15k = Decimal::from(15_000);
        let d25k = Decimal::from(25_000);
        let d28k = Decimal::from(28_000);
        let d35k = Decimal::from(35_000);
        let d50k = Decimal::from(50_000);
        let top_band_1 = if year <= 2023 {
            Decimal::from(1_880)
        } else {
            Decimal::from(1_955)
        };

        let base = if inc <= d15k {
            (top_band_1 * day_ratio)
                .round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero)
                .max(floor)
        } else if inc <= d28k {
            let q = trunc4((d28k - inc) / Decimal::from(13_000));
            ((Decimal::from(1_910) + Decimal::from(1_190) * q) * day_ratio)
                .round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero)
        } else if inc <= d50k {
            let q = trunc4((d50k - inc) / Decimal::from(22_000));
            (Decimal::from(1_910) * q * day_ratio)
                .round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero)
        } else {
            Decimal::ZERO
        };

        let bonus = if inc > d25k && inc <= d35k {
            Decimal::from(65)
        } else {
            Decimal::ZERO
        };

        Self::fixed(Money::from_decimal(base + bonus))
    }

    /// Structural employee tax-wedge credit (*Taglio del Cuneo Fiscale — Ulteriore Detrazione*,
    /// *L. 207/2024 art. 1, cc. 6–7* & *Circ. AdE n. 4/E del 16 maggio 2025*, active in 2025 & 2026
    /// for `20,000 € < income <= 40,000 €` using the 4-decimal truncated quotient `trunc4`).
    #[must_use]
    pub fn employee_tax_wedge(overall_income: Money, work_days: u16) -> Self {
        if work_days == 0 {
            return Self::fixed(Money::ZERO);
        }
        let days = Decimal::from(work_days.min(365));
        let day_ratio = days / Decimal::from(365);
        let inc = overall_income.max_amount(Money::ZERO).decimal();

        let d20k = Decimal::from(20_000);
        let d32k = Decimal::from(32_000);
        let d40k = Decimal::from(40_000);

        let credit = if inc > d20k && inc <= d32k {
            Decimal::from(1_000) * day_ratio
        } else if inc > d32k && inc <= d40k {
            // Circ. AdE n. 4/E/2025: proportional phase-out ratio truncated to 4 decimal places.
            let q = trunc4((d40k - inc) / Decimal::from(8_000));
            Decimal::from(1_000) * q * day_ratio
        } else {
            Decimal::ZERO
        };

        Self::fixed(Money::from_decimal(credit).round_cents())
    }

    /// Self-employment tax credit (*Detrazione Lavoro Autonomo*, `2022..=2026` schedule).
    #[must_use]
    pub fn self_employment_income(overall_income: Money) -> Self {
        Self::self_employment_income_for_year(2025, overall_income)
    }

    /// Year-aware self-employment tax credit (*Art. 13, cc. 5 & 5-ter TUIR*) across `2016..=2026`:
    /// - `2016..=2021`: `1,104 €` (`<= 4,800 €`), `1,104 * trunc4((55,000 - R) / 50,200)` (`4,800..=55k €`)
    /// - `2022..=2026`: `1,265 €` (`<= 5,500 €`), `500 + 765 * q` (`5,500..=28k`), `500 * q` (`28k..=50k`) + `50 €` (`11k..=17k`)
    #[must_use]
    pub fn self_employment_income_for_year(year: i32, overall_income: Money) -> Self {
        let inc = overall_income.max_amount(Money::ZERO).decimal();
        if year <= 2021 {
            let d4_8k = Decimal::from(4_800);
            let d55k = Decimal::from(55_000);
            let base = if inc <= d4_8k {
                Decimal::from(1_104)
            } else if inc <= d55k {
                let q = trunc4((d55k - inc) / Decimal::from(50_200));
                (Decimal::from(1_104) * q)
                    .round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero)
            } else {
                Decimal::ZERO
            };
            return Self::fixed(Money::from_decimal(base));
        }

        let d5_5k = Decimal::from(5_500);
        let d11k = Decimal::from(11_000);
        let d17k = Decimal::from(17_000);
        let d28k = Decimal::from(28_000);
        let d50k = Decimal::from(50_000);

        let base = if inc <= d5_5k {
            Decimal::from(1_265)
        } else if inc <= d28k {
            let q = trunc4((d28k - inc) / Decimal::from(22_500));
            (Decimal::from(500) + Decimal::from(765) * q)
                .round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero)
        } else if inc <= d50k {
            let q = trunc4((d50k - inc) / Decimal::from(22_000));
            (Decimal::from(500) * q)
                .round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero)
        } else {
            Decimal::ZERO
        };

        let bonus = if inc > d11k && inc <= d17k {
            Decimal::from(50)
        } else {
            Decimal::ZERO
        };

        Self::fixed(Money::from_decimal(base + bonus))
    }

    /// Evaluates the raw credit amount before year-level traceability/income phase-outs.
    #[must_use]
    pub fn amount(self) -> Money {
        if self.rate.is_zero() {
            self.expense
        } else {
            self.expense.mul_rate(self.rate).round_cents()
        }
    }
}

pub(crate) fn apply_irpef_credit_rules(
    credits: &[TaxCredit],
    overall_income: Money,
    rules: &IrpefCreditConstants,
) -> Vec<TaxCredit> {
    let inc = overall_income.max_amount(Money::ZERO).decimal();
    let d120k = Decimal::from(120_000);
    let d240k = Decimal::from(240_000);

    let mut capped_pool = Money::ZERO;
    let mut uncapped_pool = Money::ZERO;

    for &c in credits {
        if rules.require_traceable_19pct && !c.exempt_from_traceability && !c.traceable {
            // L. 160/2019 art. 1 cc. 679-680: untraceable 19% expenses from 2020 onwards are 0% detractable.
            continue;
        }
        let raw = c.amount().max_amount(Money::ZERO);
        if c.subject_to_art15_caps {
            let scaled = if rules.phaseout_120k_240k_active && inc > d120k {
                if inc >= d240k {
                    Money::ZERO
                } else {
                    let q = trunc4((d240k - inc) / d120k);
                    Money::from_decimal(raw.decimal() * q).round_cents()
                }
            } else {
                raw
            };
            capped_pool = capped_pool + scaled;
        } else {
            uncapped_pool = uncapped_pool + raw;
        }
    }

    if let Some(thr) = rules.flat_cut_income_threshold {
        if overall_income > thr && capped_pool.is_positive() {
            capped_pool = capped_pool.saturating_sub_zero(rules.flat_cut_amount);
        }
    }

    let total = uncapped_pool + capped_pool;
    if total.is_positive() {
        vec![TaxCredit::fixed(total)]
    } else {
        Vec::new()
    }
}

fn trunc4(value: Decimal) -> Decimal {
    value.round_dp_with_strategy(4, RoundingStrategy::ToZero)
}

/// Optional financial investment item declared under *Regime Dichiarativo*.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InvestmentItem {
    /// Realized capital gain (`+`) or loss (`-`) under *Quadro RT Sez. II-A* (stocks, bonds, ETCs, derivatives).
    ///
    /// Setting `white_list: true` reduces the taxable/offsettable base to `48.08%`
    /// (effective ~`12.5%` tax rate on sovereign/white-list bonds).
    CapitalGainRt {
        /// Signed gain or loss amount.
        amount: Money,
        /// Whether the instrument is a white-list government/supranational bond.
        white_list: bool,
    },

    /// Realized crypto-asset gain (`+`) or loss (`-`) under *Quadro RT Sez. V-A*
    /// (`26%` in 2025, `33%` in 2026; isolated 4-year crypto loss basket).
    CryptoGainRt {
        /// Signed crypto gain or loss amount.
        amount: Money,
    },

    /// Realized gain (`+`) or loss (`-`) on a harmonized *UCITS* ETF/fund.
    ///
    /// Encodes the Italian *UCITS* asymmetry: positive gains are taxed as *Quadro RM*
    /// capital income (never offset by *RT* losses), while losses go to *Quadro RT*.
    UcitsEtf {
        /// Signed gain or loss amount.
        amount: Money,
        /// White-list government-bond flag.
        white_list: bool,
    },

    /// Non-harmonized (non-*UCITS*) ETF item:
    /// - Positive proceeds flow into *Quadro RL* (progressive *IRPEF*, eligible for Art. 165
    ///   foreign tax credit up to `15%`).
    /// - Negative realized capital losses flow into *Quadro RT* (4-year carryover).
    NonHarmonizedEtf {
        /// Signed proceeds (`+`) or realized capital loss (`-`).
        amount: Money,
        /// Foreign tax withheld on positive distributions (credited up to `15%` against *IRPEF*).
        foreign_withholding: Money,
    },

    /// Foreign dividends, bond coupons, or interest under *Quadro RM* (*Art. 18 TUIR*).
    ///
    /// Under *Regime Dichiarativo*, foreign dividends and coupons are subject to the flat
    /// substitute rate (`26%` standard, `12.5%` white-list) on the taxable border amount
    /// without *Art. 165 TUIR* foreign tax credit subtraction.
    CapitalIncomeRm {
        /// Taxable income amount.
        amount: Money,
        /// White-list bond coupon (`12.5%` instead of `26%`).
        white_list: bool,
    },

    /// Foreign bank or deposit account snapshot for fixed *IVAFE* (`34.20 €` if `average_balance > 5,000 €`)
    /// and *Quadro RW* monitoring (mandatory if `average_balance > 5,000 €` or aggregate bank peak `> 15,000 €`).
    ForeignBankAccount {
        /// Annual average balance (*giacenza media*).
        average_balance: Money,
        /// Peak balance reached during the year (*valore massimo*).
        peak_value: Money,
    },

    /// Foreign financial asset/portfolio snapshot for proportional *IVAFE* (`0.20%` standard,
    /// `0.40%` black-list) and mandatory *Quadro RW* monitoring (from `0.01 €`).
    ForeignFinancialAsset {
        /// End-of-period taxable value.
        value: Money,
        /// Peak value reached during the year.
        peak_value: Money,
        /// Whether the asset is held in a black-list jurisdiction (`0.40%` *IVAFE*).
        black_list: bool,
    },
}

/// Carry-forwardable *Quadro RT* capital loss entry (expressed in effective taxable base).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LossCarryover {
    /// Tax year in which the net loss originated.
    pub origin_year: i32,
    /// Remaining unused loss base.
    pub residual: Money,
    /// Last tax year in which this loss may be used (`origin_year + 4`).
    pub expiry_year: i32,
}

impl LossCarryover {
    /// Returns `true` if this loss has not expired in `year` and still has positive residual.
    #[must_use]
    pub fn is_usable_in(self, year: i32) -> bool {
        self.expiry_year >= year && self.residual.is_positive()
    }
}

/// Multi-year taxpayer ledger (*Cassetto Fiscale*) holding carry-forward *RT* capital losses
/// (separate baskets for standard financial instruments vs crypto-assets), confirmed paid advances,
/// declaration-forecast next-year advances, and uncompensated tax/*INPS* credits carried forward.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TaxLedger {
    /// Optional owner [`ProfileId`] preventing accidental cross-taxpayer ledger reuse.
    pub owner_id: Option<ProfileId>,
    /// *Quadro RT Sez. II-A* financial capital losses available for future offsetting.
    pub rt_losses: Vec<LossCarryover>,
    /// *Quadro RT Sez. V-A* crypto-asset capital losses (isolated from standard `rt_losses`).
    pub crypto_losses: Vec<LossCarryover>,
    /// Confirmed advance tax payments **actually remitted** via F24 per tax year
    /// (*Modello Redditi PF Quadro RN rigo RN38 / Quadro LM rigo LM45*; never auto-populated
    /// with unpaid forecasts so omitted or *metodo previsionale* `0 €` advances are never falsely deducted).
    pub advances_paid: BTreeMap<i32, Money>,
    /// Forecast next-year advances (*acconti dovuti da dichiarazione*) computed when closing `year - 1`.
    /// Call [`TaxLedger::confirm_scheduled_advance_paid`] once actually paid in F24.
    #[serde(default)]
    pub scheduled_advances: BTreeMap<i32, Money>,
    /// Uncompensated prior-year income/substitute tax credit carried forward in declaration
    /// (*Modello Redditi PF Quadro RX -> Quadro LM rigo LM43 / Quadro RN rigo RN36*).
    #[serde(default)]
    pub carried_tax_credit: Money,
    /// Uncompensated *Quadro RR* social-security credits keyed by origin tax year
    /// (usable in vertical/horizontal F24 compensation retaining their original `reference_year`).
    #[serde(default)]
    pub carried_inps_credits: BTreeMap<i32, Money>,
}

impl TaxLedger {
    /// Creates an empty ledger bound to `owner_id`.
    #[must_use]
    pub fn for_owner(owner_id: ProfileId) -> Self {
        Self {
            owner_id: Some(owner_id),
            rt_losses: Vec::new(),
            crypto_losses: Vec::new(),
            advances_paid: BTreeMap::new(),
            scheduled_advances: BTreeMap::new(),
            carried_tax_credit: Money::ZERO,
            carried_inps_credits: BTreeMap::new(),
        }
    }

    /// Records an actual F24 advance payment for `year` (replaces any prior entry, removing if `<= 0`).
    pub fn record_paid_advance(&mut self, year: i32, amount: Money) {
        let clean = amount.max_amount(Money::ZERO);
        if clean.is_positive() {
            self.advances_paid.insert(year, clean);
        } else {
            self.advances_paid.remove(&year);
        }
    }

    /// Promotes any forecast advance in [`Self::scheduled_advances`] for `year` into [`Self::advances_paid`].
    pub fn confirm_scheduled_advance_paid(&mut self, year: i32) {
        if let Some(&forecast) = self.scheduled_advances.get(&year) {
            self.record_paid_advance(year, forecast);
        }
    }

    /// Verifies that this ledger may be accessed by `expected_owner`.
    ///
    /// # Errors
    ///
    /// Returns [`TaxError::UnauthorizedProfile`] on owner mismatch.
    pub fn verify_owner(&self, expected_owner: Option<&ProfileId>) -> Result<()> {
        if let Some(expected) = expected_owner {
            match &self.owner_id {
                Some(actual) if actual != expected => {
                    return Err(TaxError::UnauthorizedProfile {
                        expected: expected.as_str().to_owned(),
                        actual: actual.as_str().to_owned(),
                    });
                }
                None => {
                    return Err(TaxError::UnauthorizedProfile {
                        expected: expected.as_str().to_owned(),
                        actual: "<unowned>".to_owned(),
                    });
                }
                Some(_) => {}
            }
        }
        Ok(())
    }

    /// Sums all standard *Quadro RT* capital losses usable in `year`.
    #[must_use]
    pub fn available_rt_losses(&self, year: i32) -> Money {
        self.rt_losses
            .iter()
            .copied()
            .filter(|l| l.is_usable_in(year))
            .map(|l| l.residual)
            .sum()
    }

    /// Sums all crypto *Quadro RT Sez. V-A* capital losses usable in `year`.
    #[must_use]
    pub fn available_crypto_losses(&self, year: i32) -> Money {
        self.crypto_losses
            .iter()
            .copied()
            .filter(|l| l.is_usable_in(year))
            .map(|l| l.residual)
            .sum()
    }
}

/// Annual financial and income inputs passed to [`TaxProfile::calculate`].
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct YearInput {
    /// Collected business turnover (*fatturato incassato* in `FlatRate`) or primary gross income (`Ordinary`).
    pub revenue: Money,
    /// Additional *IRPEF*-taxable income (used in `Ordinary`).
    pub additional_income: Money,
    /// Mandatory social-security contributions paid in cash during the year and deductible from taxable base
    /// (*Art. 10, c. 1, lett. e TUIR* & *Art. 1, c. 64, L. 190/2014*).
    pub deducted_contributions: Money,
    /// Optional explicit override for deductible social-security contributions paid in cash
    /// (e.g. `Some(Money::ZERO)` to disable automatic cash-principle deduction in [`TaxProfile::calculate_multi_year`]).
    #[serde(default)]
    pub deducted_contributions_override: Option<Money>,
    /// Voluntary supplementary pension contributions paid during the year (automatically capped at
    /// `5,164.57 €` in 2025 / `5,300.00 €` in 2026 under `Ordinary` *IRPEF*).
    pub complementary_pension_contributions: Money,
    /// Additional deductible charges or business expenses (*oneri deducibili* / *spese*, used in `Ordinary`).
    pub deductions: Money,
    /// Tax credits (*detrazioni*, used in `Ordinary`).
    pub tax_credits: Vec<TaxCredit>,
    /// Optional explicit override for the social-security contribution base.
    ///
    /// When `None`, the engine automatically uses `revenue * coefficient` in `FlatRate`,
    /// `max(revenue + additional_income - deductions, 0)` in `Ordinary`, or
    /// `complementary_pension_contributions` when enrolled in `ComplementaryPension`.
    pub social_security_base_override: Option<Money>,
    /// Tax advance payments (*acconti effettivamente versati*) already paid for this year.
    pub advances_paid: Money,
    /// Optional explicit override for paid advances (e.g. `Some(Money::ZERO)` to force `0.00 €` paid
    /// under *metodo previsionale* ex *D.L. 69/1989 art. 4* even if `ledger.advances_paid` holds an entry
    /// or inside a multi-year simulation).
    #[serde(default)]
    pub advances_paid_override: Option<Money>,
    /// Uncompensated prior-year income/substitute tax credit carried forward in declaration
    /// (*Modello Redditi PF Quadro LM rigo LM43 / Quadro RN rigo RN36*).
    #[serde(default)]
    pub prior_tax_credit: Money,
    /// Optional explicit override for uncompensated prior-year tax credit (`Rigo LM43 / RN36`).
    #[serde(default)]
    pub prior_tax_credit_override: Option<Money>,
    /// Optional financial investment items (*RT, Crypto, RM, RL, IVAFE, RW*).
    pub investments: Vec<InvestmentItem>,
    /// Incoming multi-year *Cassetto* ledger.
    pub ledger: TaxLedger,
}

impl YearInput {
    /// Creates a minimal [`YearInput`] from gross turnover/income (`revenue`) alone.
    #[must_use]
    pub fn from_revenue(revenue: Money) -> Self {
        Self {
            revenue,
            ..Default::default()
        }
    }

    /// Explicitly sets the exact tax advances paid for the year (including `Money::ZERO` when no
    /// advances were remitted, overriding any `ledger.advances_paid` or multi-year auto-chaining).
    #[must_use]
    pub const fn with_advances_paid(mut self, amount: Money) -> Self {
        self.advances_paid = amount;
        self.advances_paid_override = Some(amount);
        self
    }

    /// Explicitly sets the uncompensated prior-year declaration tax credit (*Rigo LM43 / RN36*).
    #[must_use]
    pub const fn with_prior_tax_credit(mut self, amount: Money) -> Self {
        self.prior_tax_credit = amount;
        self.prior_tax_credit_override = Some(amount);
        self
    }

    /// Explicitly sets the mandatory social-security contributions paid in cash during the year
    /// (including `Money::ZERO` to override automatic cash-principle deduction in multi-year runs,
    /// or a negative amount under *Risposta AdE n. 400/E/2019* when refunded/compensated prior-year
    /// *INPS* credits exceed contributions paid in the year).
    #[must_use]
    pub const fn with_deducted_contributions(mut self, amount: Money) -> Self {
        self.deducted_contributions = amount;
        self.deducted_contributions_override = Some(amount);
        self
    }
}

/// Breakdown of a single progressive *IRPEF* bracket applied to taxable income.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BracketBreakdown {
    /// Lower bound of the bracket.
    pub from: Money,
    /// Upper bound of the bracket (`None` for the top bracket).
    pub to: Option<Money>,
    /// Marginal rate applied.
    pub rate: Rate,
    /// Slice of income falling inside this bracket.
    pub taxable_slice: Money,
    /// Tax generated by this bracket.
    pub tax: Money,
}

/// Detailed breakdown of national progressive *IRPEF* (*IRPEF erariale*, *Regime Ordinario*).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IrpefBreakdown {
    /// Gross total income (`revenue + additional_income + rl_income`).
    pub gross_income: Money,
    /// Total deductions subtracted from `gross_income` (including capped supplementary pension).
    pub total_deductions: Money,
    /// Net *IRPEF* taxable base.
    pub taxable_base: Money,
    /// Gross *IRPEF* across all brackets.
    pub gross_tax: Money,
    /// Total tax credits (*detrazioni* + any *Quadro RL* foreign tax credit) applied.
    pub total_credits: Money,
    /// Net *IRPEF* due (`>= 0.00 €`).
    pub net_tax: Money,
    /// Per-bracket breakdown.
    pub brackets: Vec<BracketBreakdown>,
}

/// Detailed breakdown of the flat-rate substitute tax (*Regime Forfettario*).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlatRateBreakdown {
    /// Collected turnover (*ricavi/compensi incassati*).
    pub collected_revenue: Money,
    /// Statutory profitability coefficient (*coefficiente di redditività*).
    pub profitability_coefficient: Rate,
    /// Gross lump-sum base (`collected_revenue * profitability_coefficient`, rounded to cents).
    pub gross_profitability_base: Money,
    /// Deducted social-security contributions paid in the year.
    pub deducted_contributions: Money,
    /// Net taxable base (`max(gross_profitability_base - deducted_contributions, 0)`).
    pub taxable_base: Money,
    /// Applied substitute tax rate (`5%` startup or `15%` ordinary; `0%` if disqualified `> 100,000 €`).
    pub applied_rate: Rate,
    /// Whether the `5%` startup rate was applied.
    pub startup_applied: bool,
    /// `true` if `collected_revenue > 85,000 €` (triggers exit to *Ordinary* starting next year).
    pub exceeds_revenue_cap: bool,
    /// `true` if `collected_revenue > 100,000 €` (*Art. 1 c. 71 L. 190/2014*: triggers immediate
    /// retroactive taxation under progressive *Ordinary IRPEF* in the *current* year).
    pub immediate_ordinary_exit: bool,
    /// `true` if concurrent `additional_income` exceeds the statutory employment/pension cap
    /// (`30,000 €` in `2016..=2018` & `2020..=2024`; `35,000 €` in `2025..=2026` per
    /// *Art. 1, c. 57, lett. d-ter L. 190/2014*, *L. 207/2024 art. 1 c. 12* & *L. 199/2025*,
    /// causing exit from *Forfettario* in the following year).
    #[serde(default)]
    pub exceeds_employment_cap: bool,
    /// Flat-rate substitute tax (`taxable_base * applied_rate`, *Quadro LM*).
    pub substitute_tax: Money,
    /// Progressive *IRPEF* due on any concurrent ordinary/*Quadro RL* income (*Quadro RN*).
    pub rl_irpef_tax: Money,
}

/// Detailed breakdown of financial investment taxation (*RT, Crypto, RM, RL, IVAFE, RW*).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InvestmentBreakdown {
    /// Net taxable *Quadro RT Sez. II-A* capital gain after white-list reduction and loss offsetting.
    pub rt_taxable_base: Money,
    /// *Quadro RT Sez. II-A* substitute tax (`26%` on `rt_taxable_base`).
    pub rt_tax: Money,
    /// Net taxable *Quadro RT Sez. V-A* crypto gain after crypto loss offsetting.
    pub crypto_taxable_base: Money,
    /// *Quadro RT Sez. V-A* crypto substitute tax (`26%` in 2025, `33%` in 2026).
    pub crypto_tax: Money,
    /// *Quadro RM* substitute tax on dividends, coupons, and harmonized *UCITS* ETF gains.
    pub rm_tax: Money,
    /// Total *IVAFE* wealth tax on foreign accounts and financial assets.
    pub ivafe_tax: Money,
    /// *Quadro RL* income routed into progressive *IRPEF*.
    pub rl_taxable_income: Money,
    /// *Art. 165 TUIR* foreign withholding tax credit (`<= 15%`) recognized on *Quadro RL* income.
    pub rl_foreign_tax_credit: Money,
    /// Whether *Quadro RW* foreign-asset monitoring is mandatory.
    pub rw_monitoring_required: bool,
    /// Sum of peak values across all foreign holdings.
    pub rw_peak_value: Money,
}

/// Complete *Saldo e Acconto* (balance and next-year advance) payment schedule.
///
/// Reflects Italian statutory rules:
/// - *Quadro RT* and *Quadro RM* are **balance-only** (never generate next-year advances).
/// - Income tax (*Forfettario LM* / *Ordinary RN*) and *IVAFE* independently apply the
///   `51.65 €` *de minimis* exemption.
/// - *Forfettario* uses `50% / 50%` installments (`100%` in November if `<= 206.00 €`),
///   whereas *Ordinary IRPEF* and *IVAFE* use `40% / 60%` (`100%` in November if `< 257.52 €`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaymentSchedule {
    /// Total tax liability for the computed year (*imposta totale dovuta*).
    pub tax_due: Money,
    /// Uncompensated prior-year declaration tax credit applied (*Rigo LM43 / RN36*).
    #[serde(default)]
    pub prior_credit_applied: Money,
    /// Advance payments already made for the computed year (*acconti già versati*).
    pub advances_paid: Money,
    /// Remaining balance to pay (*saldo a debito*, `0.00 €` if overpaid).
    pub balance_due: Money,
    /// Overpayment credit (*credito d'imposta*, `0.00 €` if `tax_due >= prior_credit_applied + advances_paid`).
    pub tax_credit: Money,
    /// Total advance payment forecast for the following tax year (*acconto totale*, whole Euros).
    pub next_year_advance_total: Money,
    /// First advance installment due in June.
    pub first_advance_installment: Money,
    /// Second advance installment due in November.
    pub second_advance_installment: Money,
    /// Total tax cash payable at the June deadline (`balance_due + first_advance_installment`).
    pub june_tax_payment: Money,
    /// Total tax cash payable at the November deadline (`second_advance_installment`).
    pub november_tax_payment: Money,
}

/// Complete "ABC" tax and social-security report produced by a [`TaxProfile`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaxReport {
    /// Computed calendar tax year.
    pub year: i32,
    /// `true` when computed using provisional `+1` forecast constants (`year > LATEST_FINALIZED_YEAR`, e.g. `2027`).
    #[serde(default)]
    pub is_provisional_forecast: bool,
    /// Gross turnover/income passed in [`YearInput::revenue`].
    pub gross_revenue: Money,
    /// Primary net taxable income base (flat-rate base or *IRPEF* base).
    pub taxable_income: Money,
    /// Flat-rate (*forfettario*) breakdown, when the profile uses [`TaxRegime::FlatRate`].
    pub flat_rate: Option<FlatRateBreakdown>,
    /// Ordinary progressive-*IRPEF* breakdown (also populated on retroactive `> 100,000 €` exit).
    pub ordinary_irpef: Option<IrpefBreakdown>,
    /// Financial investment tax breakdown.
    pub investments: InvestmentBreakdown,
    /// Social-security contribution breakdown, when the profile has a fund configured.
    pub social_security: Option<SocialSecurityBreakdown>,

    /// Income tax due (flat-rate substitute tax or net *IRPEF*).
    pub income_tax: Money,
    /// Financial substitute & wealth taxes due (*RT + Crypto + RM + IVAFE*).
    pub investment_tax: Money,
    /// Total fiscal tax liability (`income_tax + investment_tax`).
    pub total_tax: Money,
    /// Total social-security contributions due (kept separate from fiscal taxes).
    pub social_security_due: Money,
    /// Portion of `social_security_due` deductible from future taxable income.
    pub deductible_social_security: Money,
    /// Combined fiscal + social-security burden (`total_tax + social_security_due`).
    pub total_burden: Money,
    /// Net economic income remaining after taxes and out-of-pocket social-security contributions
    /// (excludes client-reimbursed *Cassa* integrative *rivalsa* per *Art. 11 L. 576/1980* and
    /// accounts for `additional_income`, ordinary `deductions`, and positive investment proceeds).
    pub net_after_burden: Money,
    /// Effective fiscal tax rate on net economic income (`total_tax / economic_income`).
    pub effective_tax_rate: Rate,
    /// Effective out-of-pocket fiscal + social-security burden rate on net economic income.
    pub effective_burden_rate: Rate,
    /// *Saldo e Acconto* balance and advance payment schedule.
    pub payment_schedule: PaymentSchedule,
    /// Updated multi-year *Cassetto* ledger after consuming/recording *RT* & crypto losses
    /// and recording `year + 1` forecast advances.
    pub updated_ledger: TaxLedger,
}

/// Caps the *Art. 165, c. 1 TUIR* foreign tax credit to the Italian net *IRPEF* quota
/// attributable to foreign *Quadro RL* income (`italian_net_tax * rl_income / overall_income`).
fn cap_art165_foreign_tax_credit(
    treaty_capped_withholding: Money,
    rl_income: Money,
    overall_income: Money,
    italian_net_tax_before_foreign: Money,
) -> Money {
    if !treaty_capped_withholding.is_positive()
        || !rl_income.is_positive()
        || !overall_income.is_positive()
        || !italian_net_tax_before_foreign.is_positive()
    {
        return Money::ZERO;
    }
    let ratio = rl_income.min_amount(overall_income).ratio_to(overall_income);
    let italian_quota = italian_net_tax_before_foreign.mul_rate(ratio).round_cents();
    treaty_capped_withholding.min_amount(italian_quota)
}

#[allow(clippy::too_many_lines)]
pub(crate) fn compute_report(
    profile: &TaxProfile,
    constants: &YearConstants,
    input: &YearInput,
) -> Result<TaxReport> {
    input.ledger.verify_owner(profile.owner_id.as_ref())?;

    let mut updated_ledger = input.ledger.clone();
    if updated_ledger.owner_id.is_none() {
        updated_ledger.owner_id.clone_from(&profile.owner_id);
    }

    // 1. Financial investments (RT, Crypto RT, RM, RL, IVAFE, RW).
    let (mut investments, positive_investment_proceeds) = compute_investments(
        constants.year,
        &constants.investments,
        &input.investments,
        &mut updated_ledger,
    );
    let raw_treaty_credit = investments.rl_foreign_tax_credit;
    let investment_tax =
        investments.rt_tax + investments.crypto_tax + investments.rm_tax + investments.ivafe_tax;

    let raw_deducted_contributions = input
        .deducted_contributions_override
        .unwrap_or(input.deducted_contributions);
    let effective_deducted_contributions = raw_deducted_contributions.max_amount(Money::ZERO);
    let capped_pension_deduction = input
        .complementary_pension_contributions
        .max_amount(Money::ZERO)
        .min_amount(constants.social_security.complementary_deductibility_cap);

    // 2. Non-financial income regime + default social-security base.
    // Note: Art. 15 c. 3-bis TUIR, D.Lgs. 216/2023 (-260 € > 50k in 2024), and L. 199/2025 art. 1 c. 4
    // (-440 € > 200k in 2026) test *Reddito Complessivo* (gross income BEFORE Art. 10 deductions,
    // including Forfettario income per Art. 1 c. 75 L. 190/2014).
    let (
        taxable_income,
        income_tax,
        lm_substitute_tax,
        rn_irpef_tax,
        default_ss_base,
        is_active_flat_rate,
        uses_isa_advance_split,
        recognized_rl_credit,
        flat_rate_detail,
        ordinary_detail,
    ) = match profile.regime {
        TaxRegime::FlatRate(settings) => {
            let exceeds_emp_cap = constants
                .flat_rate
                .employment_income_cap
                .is_some_and(|cap| input.additional_income > cap);
            let immediate_exit = constants
                .flat_rate
                .immediate_exit_cap
                .is_some_and(|cap| input.revenue > cap);
            if immediate_exit {
                // Statutory > €100,000 immediate retroactive disqualification (Art. 1 c. 71 L. 190/2014).
                let fr_disqualified = FlatRateBreakdown {
                    collected_revenue: input.revenue,
                    profitability_coefficient: settings.sector.profitability_coefficient(),
                    gross_profitability_base: Money::ZERO,
                    deducted_contributions: effective_deducted_contributions,
                    taxable_base: Money::ZERO,
                    applied_rate: Rate::ZERO,
                    startup_applied: false,
                    exceeds_revenue_cap: true,
                    immediate_ordinary_exit: true,
                    exceeds_employment_cap: exceeds_emp_cap,
                    substitute_tax: Money::ZERO,
                    rl_irpef_tax: Money::ZERO,
                };
                let total_deductions =
                    effective_deducted_contributions + input.deductions + capped_pension_deduction;
                let overall_inc = (input.revenue
                    + input.additional_income
                    + investments.rl_taxable_income)
                    .max_amount(Money::ZERO);
                let mut credits = apply_irpef_credit_rules(
                    &input.tax_credits,
                    overall_inc,
                    &constants.irpef_credits,
                );
                let pre_foreign = compute_irpef(
                    constants.irpef_brackets,
                    input.revenue + input.additional_income,
                    investments.rl_taxable_income,
                    total_deductions,
                    &credits,
                );
                let art165_credit = cap_art165_foreign_tax_credit(
                    raw_treaty_credit,
                    investments.rl_taxable_income,
                    overall_inc,
                    pre_foreign.net_tax,
                );
                let irpef = if art165_credit.is_positive() {
                    credits.push(TaxCredit::fixed(art165_credit));
                    compute_irpef(
                        constants.irpef_brackets,
                        input.revenue + input.additional_income,
                        investments.rl_taxable_income,
                        total_deductions,
                        &credits,
                    )
                } else {
                    pre_foreign
                };
                let net_activity_income =
                    (input.revenue + input.additional_income).saturating_sub_zero(input.deductions);
                let tax = irpef.net_tax;
                (
                    irpef.taxable_base,
                    tax,
                    Money::ZERO,
                    tax,
                    net_activity_income,
                    false,
                    profile.isa_subject,
                    art165_credit,
                    Some(fr_disqualified),
                    Some(irpef),
                )
            } else {
                // Concurrent Quadro RC/RL income alongside Quadro LM (Art. 1 c. 75 L. 190/2014):
                // ordinary deductions and Art. 15/13 credits apply to the ordinary IRPEF basket,
                // while overall income for threshold checks includes the Forfettario base.
                let pre_detail = compute_flat_rate(
                    constants.year,
                    &constants.flat_rate,
                    &settings,
                    input.revenue,
                    raw_deducted_contributions,
                    exceeds_emp_cap,
                    Money::ZERO,
                );
                let net_fr_base = pre_detail.taxable_base;
                let rn_gross_inc =
                    (input.additional_income + investments.rl_taxable_income).max_amount(Money::ZERO);
                let (rn_irpef_opt, art165_credit) = if rn_gross_inc.is_positive() {
                    let overall_for_thresholds = net_fr_base + rn_gross_inc;
                    let ord_deductions = input.deductions + capped_pension_deduction;
                    let mut credits = apply_irpef_credit_rules(
                        &input.tax_credits,
                        overall_for_thresholds,
                        &constants.irpef_credits,
                    );
                    let pre_foreign = compute_irpef(
                        constants.irpef_brackets,
                        input.additional_income,
                        investments.rl_taxable_income,
                        ord_deductions,
                        &credits,
                    );
                    let f_cred = cap_art165_foreign_tax_credit(
                        raw_treaty_credit,
                        investments.rl_taxable_income,
                        rn_gross_inc,
                        pre_foreign.net_tax,
                    );
                    let final_rn = if f_cred.is_positive() {
                        credits.push(TaxCredit::fixed(f_cred));
                        compute_irpef(
                            constants.irpef_brackets,
                            input.additional_income,
                            investments.rl_taxable_income,
                            ord_deductions,
                            &credits,
                        )
                    } else {
                        pre_foreign
                    };
                    (Some(final_rn), f_cred)
                } else {
                    (None, Money::ZERO)
                };
                let rn_tax = rn_irpef_opt.as_ref().map_or(Money::ZERO, |i| i.net_tax);
                let detail = FlatRateBreakdown {
                    rl_irpef_tax: rn_tax,
                    ..pre_detail
                };
                let tax = detail.substitute_tax + detail.rl_irpef_tax;
                (
                    detail.taxable_base,
                    tax,
                    detail.substitute_tax,
                    detail.rl_irpef_tax,
                    detail.gross_profitability_base,
                    true,
                    true,
                    art165_credit,
                    Some(detail),
                    rn_irpef_opt,
                )
            }
        }
        TaxRegime::Ordinary => {
            let total_deductions =
                effective_deducted_contributions + input.deductions + capped_pension_deduction;
            let overall_inc = (input.revenue
                + input.additional_income
                + investments.rl_taxable_income)
                .max_amount(Money::ZERO);
            let mut credits = apply_irpef_credit_rules(
                &input.tax_credits,
                overall_inc,
                &constants.irpef_credits,
            );
            let pre_foreign = compute_irpef(
                constants.irpef_brackets,
                input.revenue + input.additional_income,
                investments.rl_taxable_income,
                total_deductions,
                &credits,
            );
            let art165_credit = cap_art165_foreign_tax_credit(
                raw_treaty_credit,
                investments.rl_taxable_income,
                overall_inc,
                pre_foreign.net_tax,
            );
            let detail = if art165_credit.is_positive() {
                credits.push(TaxCredit::fixed(art165_credit));
                compute_irpef(
                    constants.irpef_brackets,
                    input.revenue + input.additional_income,
                    investments.rl_taxable_income,
                    total_deductions,
                    &credits,
                )
            } else {
                pre_foreign
            };
            let net_activity_income =
                (input.revenue + input.additional_income).saturating_sub_zero(input.deductions);
            let tax = detail.net_tax;
            (
                detail.taxable_base,
                tax,
                Money::ZERO,
                tax,
                net_activity_income,
                false,
                profile.isa_subject,
                art165_credit,
                None,
                Some(detail),
            )
        }
        TaxRegime::InvestmentOnly => {
            if investments.rl_taxable_income.is_positive() {
                let overall_inc = investments.rl_taxable_income;
                // Quadro RL is subject to ordinary progressive IRPEF, so Art. 15 personal credits
                // (e.g. healthcare) and Art. 165 foreign tax credit (quota-capped) apply.
                let mut credits = apply_irpef_credit_rules(
                    &input.tax_credits,
                    overall_inc,
                    &constants.irpef_credits,
                );
                let pre_foreign = compute_irpef(
                    constants.irpef_brackets,
                    Money::ZERO,
                    investments.rl_taxable_income,
                    capped_pension_deduction + input.deductions,
                    &credits,
                );
                let art165_credit = cap_art165_foreign_tax_credit(
                    raw_treaty_credit,
                    investments.rl_taxable_income,
                    overall_inc,
                    pre_foreign.net_tax,
                );
                let detail = if art165_credit.is_positive() {
                    credits.push(TaxCredit::fixed(art165_credit));
                    compute_irpef(
                        constants.irpef_brackets,
                        Money::ZERO,
                        investments.rl_taxable_income,
                        capped_pension_deduction + input.deductions,
                        &credits,
                    )
                } else {
                    pre_foreign
                };
                let tax = detail.net_tax;
                (
                    detail.taxable_base,
                    tax,
                    Money::ZERO,
                    tax,
                    Money::ZERO,
                    false,
                    false,
                    art165_credit,
                    None,
                    Some(detail),
                )
            } else {
                (
                    Money::ZERO,
                    Money::ZERO,
                    Money::ZERO,
                    Money::ZERO,
                    Money::ZERO,
                    false,
                    false,
                    Money::ZERO,
                    None,
                    None,
                )
            }
        }
    };
    investments.rl_foreign_tax_credit = recognized_rl_credit;

    // 3. Social security (INPS / Cassa), kept separate from fiscal taxes.
    let social_security = profile.social_security.map(|ss_settings| {
        let fallback_base = if ss_settings.fund == SocialSecurityFund::ComplementaryPension {
            input.complementary_pension_contributions
        } else {
            default_ss_base
        };
        let base = input.social_security_base_override.unwrap_or(fallback_base);
        compute_social_security(
            &constants.social_security,
            &ss_settings,
            base,
            input.revenue,
            is_active_flat_rate,
        )
    });

    let social_security_due = social_security
        .as_ref()
        .map_or(Money::ZERO, |s| s.total_due);
    let client_billed_rivalsa = social_security
        .as_ref()
        .map_or(Money::ZERO, |s| s.client_billed_integrative);
    let out_of_pocket_social_security =
        social_security_due.saturating_sub_zero(client_billed_rivalsa);
    let deductible_social_security = social_security
        .as_ref()
        .map_or(Money::ZERO, |s| s.deductible_amount);

    // 4. Totals & effective rates on true net economic income (accounting for additional_income,
    //    ordinary expenses, positive investment proceeds, and client-reimbursed Cassa rivalsa).
    let total_tax = income_tax + investment_tax;
    let total_burden = total_tax + social_security_due;
    let out_of_pocket_burden = total_tax + out_of_pocket_social_security;
    let non_fin_economic_income = if is_active_flat_rate {
        input.revenue.max_amount(Money::ZERO) + input.additional_income.max_amount(Money::ZERO)
    } else {
        (input.revenue.max_amount(Money::ZERO) + input.additional_income.max_amount(Money::ZERO))
            .saturating_sub_zero(input.deductions.max_amount(Money::ZERO))
    };
    let economic_income = non_fin_economic_income + positive_investment_proceeds;
    let net_after_burden = economic_income - out_of_pocket_burden;
    let effective_tax_rate = total_tax.ratio_to(economic_income);
    let effective_burden_rate = out_of_pocket_burden.ratio_to(economic_income);

    // 5. Statutory Saldo e Acconto schedule (Quadro RN rigo RN38 / Quadro LM rigo LM45; D.L. 69/1989 art. 4):
    //    - Quadro RT, Crypto, and Quadro RM are balance-only.
    //    - Quadro LM (substitute_tax), Quadro RN (rn_irpef_tax), and Quadro RW (ivafe_tax)
    //      independently apply the €51.65 L. 97/1977 exemption threshold.
    //    - Only ACTUALLY PAID advances (`advances_paid_override`, `input.advances_paid`, or confirmed
    //      `ledger.advances_paid`) are deducted at Saldo; forecast next-year advances are stored
    //      separately in `updated_ledger.scheduled_advances` so unpaid/previsionale €0 advances
    //      never zero out a subsequent year's Saldo or fabricate an Art. 36-bis D.P.R. 600/1973 error.
    let ledger_advance = updated_ledger
        .advances_paid
        .get(&constants.year)
        .copied()
        .unwrap_or(Money::ZERO);
    let raw_advances_paid = match input.advances_paid_override {
        Some(explicit) => explicit.max_amount(Money::ZERO),
        None if input.advances_paid.is_positive() => input.advances_paid,
        None => ledger_advance.max_amount(Money::ZERO),
    };
    let raw_prior_credit = match input.prior_tax_credit_override {
        Some(explicit) => explicit.max_amount(Money::ZERO),
        None if input.prior_tax_credit.is_positive() => input.prior_tax_credit,
        None => updated_ledger.carried_tax_credit.max_amount(Money::ZERO),
    };
    // Modello Redditi PF Quadro LM (Art. 1 c. 137 L. 266/2005): Rigo LM43 & Rigo LM45 are whole Euros.
    let (total_prior_credit, total_advances_paid) = if is_active_flat_rate {
        (raw_prior_credit.round_euros(), raw_advances_paid.round_euros())
    } else {
        (raw_prior_credit, raw_advances_paid)
    };
    updated_ledger.carried_tax_credit = Money::ZERO;

    let payment_schedule = compute_payment_schedule(
        total_tax,
        lm_substitute_tax,
        rn_irpef_tax,
        investments.ivafe_tax,
        uses_isa_advance_split,
        total_prior_credit,
        total_advances_paid,
        &constants.advances,
    );
    if payment_schedule.next_year_advance_total.is_positive() {
        updated_ledger
            .scheduled_advances
            .insert(constants.year + 1, payment_schedule.next_year_advance_total);
    } else {
        updated_ledger.scheduled_advances.remove(&(constants.year + 1));
    }

    Ok(TaxReport {
        year: constants.year,
        is_provisional_forecast: constants.is_provisional_forecast,
        gross_revenue: input.revenue,
        taxable_income,
        flat_rate: flat_rate_detail,
        ordinary_irpef: ordinary_detail,
        investments,
        social_security,
        income_tax,
        investment_tax,
        total_tax,
        social_security_due,
        deductible_social_security,
        total_burden,
        net_after_burden,
        effective_tax_rate,
        effective_burden_rate,
        payment_schedule,
        updated_ledger,
    })
}

fn compute_flat_rate(
    year: i32,
    constants: &FlatRateConstants,
    settings: &FlatRateSettings,
    revenue: Money,
    deducted_contributions: Money,
    exceeds_employment_cap: bool,
    rn_irpef_tax: Money,
) -> FlatRateBreakdown {
    let coeff = settings.sector.profitability_coefficient();
    // Modello Redditi PF Quadro LM (Art. 1, c. 137, L. 266/2005 & Risposta AdE n. 400/E/2019):
    // - Rigo LM34 (gross profitability base), Rigo LM35 (deducted contributions), Rigo LM36 (net base),
    //   and Rigo LM39 (substitute tax) are rounded to whole Euros.
    // - When refunded/compensated prior-year deducted INPS exceeds current-year INPS paid, LM35 is
    //   negative and increases LM36 without altering LM34 (or Quadro RR pensionable income).
    let gross_base = revenue.max_amount(Money::ZERO).mul_rate(coeff).round_euros();
    let ded_rounded = deducted_contributions.round_euros();
    let effective_lm35 = if ded_rounded.is_negative() {
        ded_rounded
    } else {
        ded_rounded.min_amount(gross_base)
    };
    let taxable_base = (gross_base - effective_lm35).max_amount(Money::ZERO);

    let startup_applied = is_startup_eligible(year, settings, constants.startup_years);
    let applied_rate = if startup_applied {
        constants.startup_rate
    } else {
        constants.ordinary_rate
    };
    let substitute_tax = taxable_base.mul_rate(applied_rate).round_euros();
    let sector_cap = effective_sector_cap(constants, settings.sector);

    FlatRateBreakdown {
        collected_revenue: revenue,
        profitability_coefficient: coeff,
        gross_profitability_base: gross_base,
        deducted_contributions: effective_lm35,
        taxable_base,
        applied_rate,
        startup_applied,
        exceeds_revenue_cap: revenue > sector_cap,
        immediate_ordinary_exit: false,
        exceeds_employment_cap,
        substitute_tax,
        rl_irpef_tax: rn_irpef_tax,
    }
}

fn effective_sector_cap(constants: &FlatRateConstants, sector: ActivitySector) -> Money {
    match (constants.sector_revenue_caps, sector.sector_index()) {
        (Some(caps), Some(idx)) => caps[idx],
        _ => constants.revenue_cap,
    }
}

fn is_startup_eligible(year: i32, settings: &FlatRateSettings, startup_years: i32) -> bool {
    if !settings.startup {
        return false;
    }
    match settings.activity_start_year {
        Some(start) if startup_years > 0 => year >= start && (year - start) < startup_years,
        _ => true,
    }
}

/// Computes progressive *IRPEF* over `base_income + rl_income`, applying deductions and credits.
#[must_use]
pub fn compute_irpef(
    brackets: &[IrpefBracket],
    base_income: Money,
    rl_income: Money,
    total_deductions: Money,
    credits: &[TaxCredit],
) -> IrpefBreakdown {
    let gross_income = (base_income + rl_income).max_amount(Money::ZERO);
    let taxable_base = gross_income.saturating_sub_zero(total_deductions);
    let (gross_tax, bracket_details) = apply_irpef_brackets(brackets, taxable_base);
    let total_credits: Money = credits.iter().copied().map(TaxCredit::amount).sum();
    let net_tax = gross_tax.saturating_sub_zero(total_credits);

    IrpefBreakdown {
        gross_income,
        total_deductions,
        taxable_base,
        gross_tax,
        total_credits,
        net_tax,
        brackets: bracket_details,
    }
}

fn apply_irpef_brackets(
    brackets: &[IrpefBracket],
    taxable_base: Money,
) -> (Money, Vec<BracketBreakdown>) {
    let mut total_tax = Money::ZERO;
    let mut details = Vec::new();
    let mut previous_bound = Money::ZERO;

    for b in brackets {
        if taxable_base <= previous_bound {
            break;
        }
        let upper = match b.upper_bound {
            Some(limit) => limit.min_amount(taxable_base),
            None => taxable_base,
        };
        let slice = upper - previous_bound;
        if slice.is_positive() {
            let tax = slice.mul_rate(b.rate).round_cents();
            total_tax = total_tax + tax;
            details.push(BracketBreakdown {
                from: previous_bound,
                to: b.upper_bound,
                rate: b.rate,
                taxable_slice: slice,
                tax,
            });
        }
        previous_bound = upper;
    }

    (total_tax, details)
}

fn compute_investments(
    year: i32,
    constants: &InvestmentConstants,
    items: &[InvestmentItem],
    ledger: &mut TaxLedger,
) -> (InvestmentBreakdown, Money) {
    let mut has_rt_items = false;
    let mut rt_net_effective = Money::ZERO;
    let mut rt_cash_net = Money::ZERO;
    let mut has_crypto_items = false;
    let mut crypto_net = Money::ZERO;

    let mut rm_tax = Money::ZERO;
    let mut rm_cash_income = Money::ZERO;
    let mut ivafe_tax = Money::ZERO;
    let mut rl_taxable_income = Money::ZERO;
    let mut rl_foreign_tax_credit = Money::ZERO;

    let mut has_foreign_financial_asset = false;
    let mut has_ivafe_bank_account = false;
    let mut bank_peak_total = Money::ZERO;
    let mut rw_peak_value = Money::ZERO;

    for &item in items {
        match item {
            InvestmentItem::CapitalGainRt { amount, white_list } => {
                has_rt_items = true;
                rt_cash_net = rt_cash_net + amount;
                let effective = if white_list {
                    amount.mul_rate(constants.white_list_base_ratio)
                } else {
                    amount
                };
                rt_net_effective = rt_net_effective + effective;
            }
            InvestmentItem::CryptoGainRt { amount } => {
                has_crypto_items = true;
                crypto_net = crypto_net + amount;
            }
            InvestmentItem::UcitsEtf { amount, white_list } => {
                if amount.is_negative() {
                    has_rt_items = true;
                    rt_cash_net = rt_cash_net + amount;
                    let effective = if white_list {
                        amount.mul_rate(constants.white_list_base_ratio)
                    } else {
                        amount
                    };
                    rt_net_effective = rt_net_effective + effective;
                } else if amount.is_positive() {
                    rm_cash_income = rm_cash_income + amount;
                    let rate = if white_list {
                        constants.white_list_rate
                    } else {
                        constants.standard_rate
                    };
                    rm_tax = rm_tax + amount.mul_rate(rate).round_cents();
                }
            }
            InvestmentItem::NonHarmonizedEtf {
                amount,
                foreign_withholding,
            } => {
                if amount.is_negative() {
                    // Statutory rule: realized losses on non-harmonized ETFs flow to Quadro RT.
                    has_rt_items = true;
                    rt_cash_net = rt_cash_net + amount;
                    rt_net_effective = rt_net_effective + amount;
                } else if amount.is_positive() {
                    rl_taxable_income = rl_taxable_income + amount;
                    if foreign_withholding.is_positive() {
                        let treaty_cap = amount
                            .mul_rate(constants.foreign_credit_cap_rate)
                            .round_cents();
                        rl_foreign_tax_credit =
                            rl_foreign_tax_credit + foreign_withholding.min_amount(treaty_cap);
                    }
                }
            }
            InvestmentItem::CapitalIncomeRm { amount, white_list } => {
                if amount.is_positive() {
                    rm_cash_income = rm_cash_income + amount;
                    let rate = if white_list {
                        constants.white_list_rate
                    } else {
                        constants.standard_rate
                    };
                    rm_tax = rm_tax + amount.mul_rate(rate).round_cents();
                }
            }
            InvestmentItem::ForeignBankAccount {
                average_balance,
                peak_value,
            } => {
                if average_balance > constants.ivafe_account_threshold {
                    has_ivafe_bank_account = true;
                    ivafe_tax = ivafe_tax + constants.ivafe_fixed_account_tax;
                }
                let peak = if peak_value.is_positive() {
                    peak_value
                } else {
                    average_balance.max_amount(Money::ZERO)
                };
                bank_peak_total = bank_peak_total + peak;
                rw_peak_value = rw_peak_value + peak;
            }
            InvestmentItem::ForeignFinancialAsset {
                value,
                peak_value,
                black_list,
            } => {
                if value.is_positive() || peak_value.is_positive() {
                    has_foreign_financial_asset = true;
                }
                if value.is_positive() {
                    let rate = if black_list {
                        constants.ivafe_black_list_rate
                    } else {
                        constants.ivafe_product_rate
                    };
                    ivafe_tax = ivafe_tax + value.mul_rate(rate).round_cents();
                }
                let peak = if peak_value.is_positive() {
                    peak_value
                } else {
                    value.max_amount(Money::ZERO)
                };
                rw_peak_value = rw_peak_value + peak;
            }
        }
    }

    // Purge expired carryovers in both baskets.
    ledger.rt_losses.retain(|l| l.is_usable_in(year));
    ledger.crypto_losses.retain(|l| l.is_usable_in(year));

    let (rt_taxable_base, rt_tax) = settle_loss_basket(
        year,
        has_rt_items,
        rt_net_effective,
        Money::ZERO,
        constants.standard_rate,
        constants.loss_carryover_years,
        &mut ledger.rt_losses,
    );

    let (crypto_taxable_base, crypto_tax) = settle_loss_basket(
        year,
        has_crypto_items,
        crypto_net,
        constants.crypto_exemption_franchise,
        constants.crypto_rate,
        constants.loss_carryover_years,
        &mut ledger.crypto_losses,
    );

    let rw_monitoring_required = has_foreign_financial_asset
        || has_ivafe_bank_account
        || bank_peak_total > constants.rw_bank_monitoring_threshold;

    let positive_proceeds = rt_cash_net.max_amount(Money::ZERO)
        + crypto_net.max_amount(Money::ZERO)
        + rm_cash_income
        + rl_taxable_income;

    (
        InvestmentBreakdown {
            rt_taxable_base,
            rt_tax,
            crypto_taxable_base,
            crypto_tax,
            rm_tax,
            ivafe_tax,
            rl_taxable_income,
            rl_foreign_tax_credit,
            rw_monitoring_required,
            rw_peak_value,
        },
        positive_proceeds,
    )
}

fn settle_loss_basket(
    year: i32,
    has_items: bool,
    raw_net: Money,
    exemption_franchise: Money,
    tax_rate: Rate,
    carryover_years: i32,
    basket: &mut Vec<LossCarryover>,
) -> (Money, Money) {
    if !has_items {
        return (Money::ZERO, Money::ZERO);
    }
    let net = raw_net.round_cents();
    let franchise = exemption_franchise.max_amount(Money::ZERO);
    if net.is_negative() {
        let carry_loss = (-net).saturating_sub_zero(franchise);
        if carry_loss.is_positive() {
            basket.push(LossCarryover {
                origin_year: year,
                residual: carry_loss,
                expiry_year: year + carryover_years,
            });
        }
        (Money::ZERO, Money::ZERO)
    } else if net.is_positive() {
        let used = consume_fifo(year, net, basket);
        let taxable = (net - used).saturating_sub_zero(franchise);
        let tax = if taxable.is_positive() {
            taxable.mul_rate(tax_rate).round_cents()
        } else {
            Money::ZERO
        };
        (taxable, tax)
    } else {
        (Money::ZERO, Money::ZERO)
    }
}

fn consume_fifo(year: i32, gain: Money, basket: &mut Vec<LossCarryover>) -> Money {
    basket.sort_by_key(|l| l.origin_year);
    let mut remaining = gain;
    let mut consumed = Money::ZERO;

    for loss in basket.iter_mut() {
        if !remaining.is_positive() {
            break;
        }
        if !loss.is_usable_in(year) {
            continue;
        }
        let take = loss.residual.min_amount(remaining);
        loss.residual = loss.residual - take;
        remaining = remaining - take;
        consumed = consumed + take;
    }

    basket.retain(|l| l.is_usable_in(year));
    consumed
}

pub(crate) fn compute_single_tax_advance(
    reference_tax: Money,
    is_flat_rate_or_isa: bool,
    constants: &AdvanceConstants,
) -> (Money, Money, Money) {
    // Law 97/1977 & D.L. 69/1989: no advance is due if reference tax <= exemption_threshold
    // (€51.65 for individuals/partnerships; €20.66 for corporations).
    if reference_tax <= constants.exemption_threshold {
        return (Money::ZERO, Money::ZERO, Money::ZERO);
    }

    let total_rate = if is_flat_rate_or_isa {
        constants.flat_rate_total_advance_rate
    } else {
        constants.total_advance_rate
    };
    let advance_total = reference_tax.mul_rate(total_rate).round_euros();
    if advance_total.is_zero() {
        return (Money::ZERO, Money::ZERO, Money::ZERO);
    }

    if is_flat_rate_or_isa && constants.isa_uses_50_50_split {
        // 2019..=2026 Regime Forfettario / ISA (D.L. 124/2019 art. 58 c. 1 & Ris. AdE 93/E/2019):
        // <= €206.00 -> 100% single installment in November; > €206.00 -> 50% June + 50% Nov.
        if advance_total <= constants.flat_rate_single_installment_max {
            (advance_total, Money::ZERO, advance_total)
        } else {
            let first = advance_total
                .mul_rate(constants.flat_rate_first_share)
                .round_cents();
            let second = advance_total.saturating_sub_zero(first);
            (advance_total, first, second)
        }
    } else {
        // Non-ISA Ordinary IRPEF, IRES, IRAP & IVAFE — AND 2016..=2018 pre-reform Forfettario / ISA
        // (including 2018->2019 transitional 40% June + 50% Nov = 90% under D.L. 124/2019 art. 58 c. 2):
        // D.P.R. 435/2001 art. 17 c. 3 & Modello Redditi (Rigo RN34 / RN17 whole-Euro Differenza):
        // tested on the rounded whole-Euro reference (`full_rounded < €257.52` -> single Nov installment).
        let full_rounded = reference_tax
            .mul_rate(constants.total_advance_rate)
            .round_euros();
        if full_rounded < constants.ordinary_single_installment_threshold {
            (advance_total, Money::ZERO, advance_total)
        } else {
            let first = full_rounded
                .mul_rate(constants.ordinary_first_share)
                .round_cents();
            let second = advance_total.saturating_sub_zero(first);
            (advance_total, first, second)
        }
    }
}

pub(crate) fn build_single_tax_schedule(
    tax_due: Money,
    advance_reference_tax: Money,
    is_isa_or_flat_rate: bool,
    advances_paid: Money,
    constants: &AdvanceConstants,
) -> PaymentSchedule {
    let clean_advances = advances_paid.max_amount(Money::ZERO);
    let balance_due = tax_due.saturating_sub_zero(clean_advances);
    let tax_credit = clean_advances.saturating_sub_zero(tax_due);

    let (next_year_advance_total, first_advance_installment, second_advance_installment) =
        compute_single_tax_advance(advance_reference_tax, is_isa_or_flat_rate, constants);

    PaymentSchedule {
        tax_due,
        prior_credit_applied: Money::ZERO,
        advances_paid: clean_advances,
        balance_due,
        tax_credit,
        next_year_advance_total,
        first_advance_installment,
        second_advance_installment,
        june_tax_payment: balance_due + first_advance_installment,
        november_tax_payment: second_advance_installment,
    }
}

#[allow(clippy::too_many_arguments)]
fn compute_payment_schedule(
    total_tax: Money,
    lm_substitute_tax: Money,
    rn_irpef_tax: Money,
    ivafe_tax: Money,
    uses_isa_advance_split: bool,
    prior_credit: Money,
    advances_paid: Money,
    constants: &AdvanceConstants,
) -> PaymentSchedule {
    let clean_prior = prior_credit.max_amount(Money::ZERO);
    let clean_advances = advances_paid.max_amount(Money::ZERO);
    let total_prepayments = clean_prior + clean_advances;
    let balance_due = total_tax.saturating_sub_zero(total_prepayments);
    let tax_credit = total_prepayments.saturating_sub_zero(total_tax);

    // Modello Redditi PF (L. 97/1977, D.P.R. 435/2001 art. 17 & D.L. 124/2019 art. 58):
    // - Quadro RT, Crypto RT, and Quadro RM are strictly balance-only.
    // - Quadro LM (Forfettario Rigo LM42), Quadro RN (IRPEF Rigo RN34), and Quadro RW (IVAFE)
    //   independently test the €51.65 exemption threshold BEFORE Rigo LM43/RN36 prior credits!
    let (lm_adv, lm_first, lm_second) =
        compute_single_tax_advance(lm_substitute_tax, true, constants);
    let (rn_adv, rn_first, rn_second) =
        compute_single_tax_advance(rn_irpef_tax, uses_isa_advance_split, constants);
    let (ivafe_adv, ivafe_first, ivafe_second) =
        compute_single_tax_advance(ivafe_tax, false, constants);

    let next_year_advance_total = lm_adv + rn_adv + ivafe_adv;
    let first_advance_installment = lm_first + rn_first + ivafe_first;
    let second_advance_installment = lm_second + rn_second + ivafe_second;

    PaymentSchedule {
        tax_due: total_tax,
        prior_credit_applied: clean_prior,
        advances_paid: clean_advances,
        balance_due,
        tax_credit,
        next_year_advance_total,
        first_advance_installment,
        second_advance_installment,
        june_tax_payment: balance_due + first_advance_installment,
        november_tax_payment: second_advance_installment,
    }
}

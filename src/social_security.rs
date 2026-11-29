//! Social-security contribution calculators (*INPS* schemes, private professional *Casse*,
//! and supplementary pensions).

use serde::{Deserialize, Serialize};

use crate::constants::{
    InpsIvsConstants, InpsSeparateConstants, ProfessionalFundConstants, SingleRateFundConstants,
    SocialSecurityConstants,
};
use crate::money::Money;
use crate::profile::{InpsDiscount, SocialSecurityFund, SocialSecuritySettings};

/// Detailed breakdown of social-security contributions due for a tax year.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SocialSecurityBreakdown {
    /// Social-security fund that produced this breakdown.
    pub fund: SocialSecurityFund,
    /// Net/profitability income base used to compute subjective/pension contributions.
    pub pensionable_income: Money,
    /// Fixed annual contribution due on the statutory minimum income (*minimale*) or *Quota A*.
    pub fixed_contribution: Money,
    /// Four quarterly installments of `fixed_contribution` (empty when `fixed_contribution` is zero
    /// or not paid in *INPS* quarterly installments).
    pub fixed_quarterly_installments: Vec<Money>,
    /// Percentage contribution due above the minimum (or subjective + integrative for *Casse*).
    pub variable_contribution: Money,
    /// Total contribution payable (`fixed_contribution + variable_contribution`).
    pub total_due: Money,
    /// Client-billed *contributo integrativo* collected on top of `gross_turnover` via statutory
    /// *rivalsa* (*Art. 11 L. 576/1980*, *Art. 10 L. 21/1986*, *Art. 4 L. 6/1981*; `0.00 €` for *INPS*).
    #[serde(default)]
    pub client_billed_integrative: Money,
    /// Portion of `total_due` deductible from taxable income (excludes client-billed *rivalsa*,
    /// includes any unrecovered minimum integrative excess per *AdE Ris. 69/E/2006*).
    pub deductible_amount: Money,
}

/// Trait implemented by social-security contribution calculators.
pub trait SocialSecurityCalculator {
    /// Computes the social-security breakdown for `pensionable_income` and `gross_turnover`.
    fn calculate(&self, pensionable_income: Money, gross_turnover: Money)
        -> SocialSecurityBreakdown;
}

/// Computes social-security contributions for `settings` using `constants`.
///
/// `allow_flat_rate_discount` ensures [`InpsDiscount::FlatRate35Percent`] is only applied
/// when the taxpayer actually qualifies under *Regime Forfettario*.
#[must_use]
pub fn compute_social_security(
    constants: &SocialSecurityConstants,
    settings: &SocialSecuritySettings,
    pensionable_income: Money,
    gross_turnover: Money,
    allow_flat_rate_discount: bool,
) -> SocialSecurityBreakdown {
    let effective_discount = match settings.inps_discount {
        InpsDiscount::FlatRate35Percent if !allow_flat_rate_discount => InpsDiscount::None,
        other => other,
    };

    match settings.fund {
        SocialSecurityFund::InpsArtisans => InpsIvsCalculator {
            fund: SocialSecurityFund::InpsArtisans,
            params: constants.artisans,
            discount: effective_discount,
            pre_1996_seniority: settings.pre_1996_seniority,
        }
        .calculate(pensionable_income, gross_turnover),

        SocialSecurityFund::InpsMerchants => InpsIvsCalculator {
            fund: SocialSecurityFund::InpsMerchants,
            params: constants.merchants,
            discount: effective_discount,
            pre_1996_seniority: settings.pre_1996_seniority,
        }
        .calculate(pensionable_income, gross_turnover),

        SocialSecurityFund::InpsSeparate => InpsSeparateCalculator {
            params: constants.separate_scheme,
            other_mandatory_coverage: settings.other_mandatory_coverage,
        }
        .calculate(pensionable_income, gross_turnover),

        SocialSecurityFund::InpsAgriculture => SingleRateCalculator {
            fund: SocialSecurityFund::InpsAgriculture,
            params: constants.agriculture,
        }
        .calculate(pensionable_income, gross_turnover),

        SocialSecurityFund::InpsEmployees => SingleRateCalculator {
            fund: SocialSecurityFund::InpsEmployees,
            params: constants.employees_fpld,
        }
        .calculate(pensionable_income, gross_turnover),

        SocialSecurityFund::InpsPublicEmployees => SingleRateCalculator {
            fund: SocialSecurityFund::InpsPublicEmployees,
            params: constants.public_employees,
        }
        .calculate(pensionable_income, gross_turnover),

        SocialSecurityFund::InpsEntertainment => SingleRateCalculator {
            fund: SocialSecurityFund::InpsEntertainment,
            params: constants.entertainment,
        }
        .calculate(pensionable_income, gross_turnover),

        SocialSecurityFund::CassaForense => ProfessionalFundCalculator {
            fund: SocialSecurityFund::CassaForense,
            params: constants.cassa_forense,
        }
        .calculate(pensionable_income, gross_turnover),

        SocialSecurityFund::Inarcassa => ProfessionalFundCalculator {
            fund: SocialSecurityFund::Inarcassa,
            params: constants.inarcassa,
        }
        .calculate(pensionable_income, gross_turnover),

        SocialSecurityFund::Enpam => ProfessionalFundCalculator {
            fund: SocialSecurityFund::Enpam,
            params: constants.enpam,
        }
        .calculate(pensionable_income, gross_turnover),

        SocialSecurityFund::Cnpadc => ProfessionalFundCalculator {
            fund: SocialSecurityFund::Cnpadc,
            params: constants.cnpadc,
        }
        .calculate(pensionable_income, gross_turnover),

        SocialSecurityFund::Cipag => ProfessionalFundCalculator {
            fund: SocialSecurityFund::Cipag,
            params: constants.cipag,
        }
        .calculate(pensionable_income, gross_turnover),

        SocialSecurityFund::Enpacl => ProfessionalFundCalculator {
            fund: SocialSecurityFund::Enpacl,
            params: constants.enpacl,
        }
        .calculate(pensionable_income, gross_turnover),

        SocialSecurityFund::Enpap => ProfessionalFundCalculator {
            fund: SocialSecurityFund::Enpap,
            params: constants.enpap,
        }
        .calculate(pensionable_income, gross_turnover),

        SocialSecurityFund::Enpab => ProfessionalFundCalculator {
            fund: SocialSecurityFund::Enpab,
            params: constants.enpab,
        }
        .calculate(pensionable_income, gross_turnover),

        SocialSecurityFund::ComplementaryPension => ComplementaryCalculator {
            deductibility_cap: constants.complementary_deductibility_cap,
        }
        .calculate(pensionable_income, gross_turnover),
    }
}

/// Calculator for *INPS Artigiani* and *INPS Commercianti* (*IVS*).
#[derive(Debug, Clone, Copy)]
pub struct InpsIvsCalculator {
    /// Target *IVS* fund (`InpsArtisans` or `InpsMerchants`).
    pub fund: SocialSecurityFund,
    /// Statutory *IVS* thresholds and rates.
    pub params: InpsIvsConstants,
    /// Mutually exclusive *IVS* discount.
    pub discount: InpsDiscount,
    /// Uses pre-1996 contribution cap when `true`.
    pub pre_1996_seniority: bool,
}

impl SocialSecurityCalculator for InpsIvsCalculator {
    fn calculate(&self, pensionable_income: Money, _gross_turnover: Money) -> SocialSecurityBreakdown {
        let p = &self.params;
        let cap = if self.pre_1996_seniority {
            p.cap_pre_1996
        } else {
            p.cap_post_1996
        };

        let capped = pensionable_income.max_amount(Money::ZERO).min_amount(cap);

        let (mut fixed, mut variable, mut total) = match self.discount {
            InpsDiscount::FirstEnrollment2025FiftyPercent
                if p.allow_2025_first_enrollment_discount =>
            {
                // L. 207/2024 art. 1 c. 186 & Circ. INPS n. 83/2025 (active from 2025 onwards):
                // -50% applies strictly to the pure 24% IVS share; the extra merchant indennizzo
                // (base_rate - pure_ivs_rate = 0.48%) stays 100%.
                let extra_rate = crate::money::Rate::from_fraction(
                    p.base_rate.decimal() - p.pure_ivs_rate.decimal(),
                );
                let ivs_fixed = p.minimum_income.mul_rate(p.pure_ivs_rate).round_cents();
                let discounted_ivs_fixed =
                    (ivs_fixed - ivs_fixed.mul_rate(p.fifty_percent_discount)).round_cents();
                let extra_fixed = p.minimum_income.mul_rate(extra_rate).round_cents();
                let fixed_amt = discounted_ivs_fixed + extra_fixed;

                let mut var_amt = Money::ZERO;
                if capped > p.minimum_income {
                    let low_top = capped.min_amount(p.surcharge_threshold);
                    let low_excess = low_top.saturating_sub_zero(p.minimum_income);
                    if low_excess.is_positive() {
                        let ivs_low = low_excess.mul_rate(p.pure_ivs_rate).round_cents();
                        let disc_low =
                            (ivs_low - ivs_low.mul_rate(p.fifty_percent_discount)).round_cents();
                        let extra_low = low_excess.mul_rate(extra_rate).round_cents();
                        var_amt = var_amt + disc_low + extra_low;
                    }
                    let high_excess = capped.saturating_sub_zero(p.surcharge_threshold);
                    if high_excess.is_positive() {
                        let ivs_high = high_excess
                            .mul_rate(p.pure_ivs_rate)
                            .round_cents()
                            + high_excess.mul_rate(p.surcharge_rate).round_cents();
                        let disc_high =
                            (ivs_high - ivs_high.mul_rate(p.fifty_percent_discount)).round_cents();
                        let extra_high = high_excess.mul_rate(extra_rate).round_cents();
                        var_amt = var_amt + disc_high + extra_high;
                    }
                }
                (fixed_amt, var_amt, fixed_amt + var_amt)
            }
            _ => {
                let fixed_raw = p.minimum_income.mul_rate(p.base_rate).round_cents();
                let mut var_raw = Money::ZERO;
                if capped > p.minimum_income {
                    let low_top = capped.min_amount(p.surcharge_threshold);
                    let low_excess = low_top.saturating_sub_zero(p.minimum_income);
                    if low_excess.is_positive() {
                        var_raw = var_raw + low_excess.mul_rate(p.base_rate).round_cents();
                    }
                    let high_excess = capped.saturating_sub_zero(p.surcharge_threshold);
                    if high_excess.is_positive() {
                        let base_part = high_excess.mul_rate(p.base_rate).round_cents();
                        let surcharge_part = high_excess.mul_rate(p.surcharge_rate).round_cents();
                        var_raw = var_raw + base_part + surcharge_part;
                    }
                }
                (fixed_raw, var_raw, fixed_raw + var_raw)
            }
        };

        match self.discount {
            InpsDiscount::FlatRate35Percent if !p.flat_rate_discount.is_zero() => {
                fixed = (fixed - fixed.mul_rate(p.flat_rate_discount)).round_cents();
                total = (total - total.mul_rate(p.flat_rate_discount)).round_cents();
                variable = total.saturating_sub_zero(fixed);
            }
            InpsDiscount::SeniorOver65FiftyPercent if !p.fifty_percent_discount.is_zero() => {
                fixed = (fixed - fixed.mul_rate(p.fifty_percent_discount)).round_cents();
                total = (total - total.mul_rate(p.fifty_percent_discount)).round_cents();
                variable = total.saturating_sub_zero(fixed);
            }
            InpsDiscount::None
            | InpsDiscount::FlatRate35Percent
            | InpsDiscount::SeniorOver65FiftyPercent
            | InpsDiscount::FirstEnrollment2025FiftyPercent => {}
        }

        // Art. 84 D.Lgs. 151/2001, Circ. INPS n. 38/2025 & Circ. INPS n. 14/2026:
        // The fixed annual maternity contribution (€7.44 = €0.62/mo * 12) is added on top of the
        // minimale and is NEVER reduced by -35% or -50% discounts (Circ. INPS n. 29/2015 § 5,
        // Circ. INPS n. 83/2025). Mandatory INPS contributions remain 100% deductible (Art. 10 c. 1 lett. e TUIR).
        let maternity = p.fixed_maternity_contribution.max_amount(Money::ZERO);
        fixed = fixed + maternity;
        total = total + maternity;

        let installments = split_into_four_installments(fixed);

        SocialSecurityBreakdown {
            fund: self.fund,
            pensionable_income,
            fixed_contribution: fixed,
            fixed_quarterly_installments: installments,
            variable_contribution: variable,
            total_due: total,
            client_billed_integrative: Money::ZERO,
            deductible_amount: total,
        }
    }
}

fn split_into_four_installments(total: Money) -> Vec<Money> {
    if total.is_zero() {
        return Vec::new();
    }
    let q = total.div_u32_cents(4);
    let last = total - (q + q + q);
    vec![q, q, q, last]
}

/// Calculator for *INPS Gestione Separata*.
#[derive(Debug, Clone, Copy)]
pub struct InpsSeparateCalculator {
    /// Statutory *Gestione Separata* parameters.
    pub params: InpsSeparateConstants,
    /// Selects the reduced rate when covered by another mandatory scheme.
    pub other_mandatory_coverage: bool,
}

impl SocialSecurityCalculator for InpsSeparateCalculator {
    fn calculate(&self, pensionable_income: Money, _gross_turnover: Money) -> SocialSecurityBreakdown {
        let rate = if self.other_mandatory_coverage {
            self.params.reduced_rate
        } else {
            self.params.full_rate
        };
        let base = pensionable_income
            .max_amount(Money::ZERO)
            .min_amount(self.params.income_cap);
        let total = base.mul_rate(rate).round_cents();

        SocialSecurityBreakdown {
            fund: SocialSecurityFund::InpsSeparate,
            pensionable_income,
            fixed_contribution: Money::ZERO,
            fixed_quarterly_installments: Vec::new(),
            variable_contribution: total,
            total_due: total,
            client_billed_integrative: Money::ZERO,
            deductible_amount: total,
        }
    }
}

/// Calculator for private professional funds (*Casse Professionali*).
///
/// Computes *contributo soggettivo* on `pensionable_income` (net/profitability income,
/// above any `quota_a_covered_income` and capped at `income_cap`, plus any compulsory
/// `excess_solidarity_rate` above `income_cap`) and *contributo integrativo*
/// on `gross_turnover` (`100%` of invoiced revenue). Any unrecovered `minimum_integrative`
/// excess paid out of pocket is included in `deductible_amount` (*AdE Ris. 69/E/2006*).
#[derive(Debug, Clone, Copy)]
pub struct ProfessionalFundCalculator {
    /// Target professional fund.
    pub fund: SocialSecurityFund,
    /// Statutory fund rates, caps, and minimums.
    pub params: ProfessionalFundConstants,
}

impl SocialSecurityCalculator for ProfessionalFundCalculator {
    fn calculate(&self, pensionable_income: Money, gross_turnover: Money) -> SocialSecurityBreakdown {
        let p = &self.params;
        let clean_income = pensionable_income.max_amount(Money::ZERO);
        let (capped_income, excess_above_cap) = match p.income_cap {
            Some(cap) => (
                clean_income.min_amount(cap),
                clean_income.saturating_sub_zero(cap),
            ),
            None => (clean_income, Money::ZERO),
        };
        let subj_base = capped_income.saturating_sub_zero(p.quota_a_covered_income);

        let base_subjective = subj_base
            .mul_rate(p.subjective_rate)
            .round_cents()
            .max_amount(p.minimum_subjective);

        // Compulsory solidarity contribution on income above the ordinary ceiling
        // (Art. 26 Reg. Unico Cassa Forense: 3%; Art. 4 Reg. FPG ENPAM: 1%; Tabella A Reg. CIPAG: 3.50%);
        // 100% deductible under Art. 10, c. 1, lett. e TUIR (Circ. AdE n. 55/E/2002).
        let solidarity = if excess_above_cap.is_positive() && !p.excess_solidarity_rate.is_zero() {
            excess_above_cap
                .mul_rate(p.excess_solidarity_rate)
                .round_cents()
        } else {
            Money::ZERO
        };
        let subjective = base_subjective + solidarity;

        let turnover_base = if gross_turnover.is_positive() {
            gross_turnover
        } else {
            clean_income
        };
        let billed_integrative = turnover_base.mul_rate(p.integrative_rate).round_cents();
        let integrative = billed_integrative.max_amount(p.minimum_integrative);
        let unrecovered_integrative = integrative.saturating_sub_zero(billed_integrative);

        let deductible = p.fixed_quota_a + subjective + unrecovered_integrative;
        let total = p.fixed_quota_a + subjective + integrative;

        SocialSecurityBreakdown {
            fund: self.fund,
            pensionable_income,
            fixed_contribution: p.fixed_quota_a,
            fixed_quarterly_installments: Vec::new(),
            variable_contribution: subjective + integrative,
            total_due: total,
            client_billed_integrative: billed_integrative,
            deductible_amount: deductible,
        }
    }
}

/// Calculator for single-rate schemes (employees, agriculture, entertainment).
#[derive(Debug, Clone, Copy)]
pub struct SingleRateCalculator {
    /// Target fund.
    pub fund: SocialSecurityFund,
    /// Rate and optional cap.
    pub params: SingleRateFundConstants,
}

impl SocialSecurityCalculator for SingleRateCalculator {
    fn calculate(&self, pensionable_income: Money, _gross_turnover: Money) -> SocialSecurityBreakdown {
        let clean_income = pensionable_income.max_amount(Money::ZERO);
        let base = match self.params.income_cap {
            Some(cap) => clean_income.min_amount(cap),
            None => clean_income,
        };
        let total = base.mul_rate(self.params.rate).round_cents();

        SocialSecurityBreakdown {
            fund: self.fund,
            pensionable_income,
            fixed_contribution: Money::ZERO,
            fixed_quarterly_installments: Vec::new(),
            variable_contribution: total,
            total_due: total,
            client_billed_integrative: Money::ZERO,
            deductible_amount: total,
        }
    }
}

/// Calculator for voluntary supplementary pension contributions (*Previdenza Complementare*).
#[derive(Debug, Clone, Copy)]
pub struct ComplementaryCalculator {
    /// Statutory annual deductibility ceiling (`5,164.57 €` in 2025; `5,300.00 €` in 2026).
    pub deductibility_cap: Money,
}

impl SocialSecurityCalculator for ComplementaryCalculator {
    fn calculate(&self, contributed_amount: Money, _gross_turnover: Money) -> SocialSecurityBreakdown {
        let clean = contributed_amount.max_amount(Money::ZERO);
        let deductible = clean.min_amount(self.deductibility_cap);

        SocialSecurityBreakdown {
            fund: SocialSecurityFund::ComplementaryPension,
            pensionable_income: clean,
            fixed_contribution: Money::ZERO,
            fixed_quarterly_installments: Vec::new(),
            variable_contribution: clean,
            total_due: clean,
            client_billed_integrative: Money::ZERO,
            deductible_amount: deductible,
        }
    }
}

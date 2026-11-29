//! Invoice classification (*Art. 19-bis1 D.P.R. 633/1972* objective VAT detractability +
//! *Art. 99, c. 1 TUIR* non-detracted VAT cost capitalization), electronic-invoice virtual stamp duty
//! (*Imposta di bollo sulle fatture elettroniche*, *D.P.R. 642/1972*, *Art. 6 D.M. 17/06/2014*,
//! *Ris. AdE n. 42/E/2019*, *D.L. 73/2022 art. 3 c. 4*, & *Risposta AdE n. 428/2022*), periodic VAT
//! liquidations (*Mensile* vs *Trimestrale per opzione* with `25.82 €` `2016..=2023` and `100.00 €` + Dec 16
//! `2024..=2027` *LIPE* rules, `+1%` quarterly interest, and `88%` Dec 27 *Acconto IVA*), and
//! unified chronological **Modello F24** payment scheduling across taxes, VAT, stamp duty, and *INPS*.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::constants::{StampDutyScheduleRegime, VatConstants, YearConstants, CONSTANTS_2027};
use crate::corporate::{BusinessCostItem, CorporateReport, VehicleCategory};
use crate::engine::{TaxCredit, TaxReport};
use crate::error::Result;
use crate::money::{Money, Rate};
use crate::profile::{InpsDiscount, SocialSecurityFund, SocialSecuritySettings, TaxProfile, TaxRegime};
use crate::social_security::compute_social_security;

/// Statutory VAT (*IVA*) rate tier (*Art. 16 D.P.R. 633/1972*).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum VatRate {
    /// Ordinary `22%` VAT rate.
    #[default]
    Standard22,
    /// Reduced `10%` VAT rate (hotels, restaurants, residential renovation, utilities).
    Reduced10,
    /// Super-reduced `5%` Tabella A II-bis VAT rate.
    SuperReduced5,
    /// Minimum `4%` Tabella A II VAT rate (staple food, books, medical aids).
    Minimum4,
    /// `0%` VAT (exempt *Art. 10*, non-taxable export *Art. 8*, reverse charge, or *Regime Forfettario*).
    ZeroExempt,
    /// Explicit custom VAT rate.
    Custom(Rate),
}

impl VatRate {
    /// Resolves the numerical [`Rate`] using `constants`.
    #[must_use]
    pub const fn resolve(self, constants: &VatConstants) -> Rate {
        match self {
            Self::Standard22 => constants.standard_rate,
            Self::Reduced10 => constants.reduced_rate,
            Self::SuperReduced5 => constants.super_reduced_rate,
            Self::Minimum4 => constants.minimum_rate,
            Self::ZeroExempt => Rate::ZERO,
            Self::Custom(r) => r,
        }
    }
}

/// Taxpayer VAT liquidation periodicity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum VatPeriodicity {
    /// Exempt from VAT liquidations (e.g. *Regime Forfettario* or *Art. 10* exempt).
    #[default]
    Exempt,
    /// Monthly VAT liquidations (*Contribuente Mensile*, *D.P.R. 100/1998*: codes `6001`..`6012` + `6013`).
    Monthly,
    /// Quarterly VAT by option (*Contribuente Trimestrale per Opzione*, *Art. 7 D.P.R. 542/1999*:
    /// `+1.00%` interest on `6031`..`6033` & `6099`, plus `6035` Dec 27 advance).
    QuarterlyByOption,
}

/// Fiscal category of a passive purchase invoice determining both objective VAT detractability
/// (*Art. 19 & Art. 19-bis1 D.P.R. 633/1972*) and *TUIR* income-tax deductibility (*Art. 99 c. 1*).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ExpenseCategory {
    /// Fully inherent business goods or services (`100%` VAT detractable, `100%` net cost deductible).
    #[default]
    OrdinaryBusiness,
    /// Owned company vehicle purchase (*Art. 19-bis1 lett. c*: `40%` VAT detractable for unassigned/fringe
    /// without recharge, `100%` for commercial agent/instrumental; `60%` non-detracted VAT is capitalized
    /// into purchase cost before applying the *Art. 164 TUIR* cap & depreciation).
    VehiclePurchase {
        /// Statutory *Art. 164* vehicle category.
        category: VehicleCategory,
        /// Annual depreciation rate (e.g. `25%`, or `12.5%` first year).
        depreciation_rate: Rate,
    },
    /// Vehicle fuel, maintenance, insurance, or tolls (`40%` or `100%` VAT detractable; `0%` if untraceable
    /// fuel from `2018` onwards per *L. 205/2017*).
    VehicleRunningOrFuel {
        /// Statutory *Art. 164* vehicle category.
        category: VehicleCategory,
    },
    /// Long-term rental / pure hire invoice (*noleggio*: `40%` or `100%` VAT detractable, prorated hire cap).
    VehicleRental {
        /// Statutory *Art. 164* vehicle category.
        category: VehicleCategory,
        /// Active rental days covered (`1..=365`).
        contract_days: u16,
    },
    /// Landline, fiber, mobile telephony, or smartphone (`100%` analytical or `50%` presumptive VAT;
    /// `80%` *Art. 102 c. 9 TUIR* on `net + non_detracted_vat`).
    Telephony {
        /// Uses the `50%` mixed-use presumptive VAT detractability when `true` (`100%` when `false`).
        presumptive_50_percent_vat: bool,
    },
    /// Hotel or restaurant expense (*vitto e alloggio*, non-representation: `100%` VAT detractable with
    /// formal invoice, `0%` VAT + gross cost deductible at `75%` when documented by receipt only per *Circ. 25/E/2010*).
    Hospitality {
        /// Whether incurred outside Italy (*D.L. 84/2025* exempts foreign hospitality from `2025+` cash bar).
        incurred_abroad: bool,
    },
    /// Representation / PR / client entertainment (*Art. 19-bis1 lett. h*: `0%` VAT detractable -> `100%`
    /// VAT added to cost entering the *Art. 108 c. 2* progressive plafond).
    Representation {
        /// Whether this representation expense consists of meals/lodging (`75%` pre-cut before plafond).
        is_hospitality: bool,
    },
    /// Client gift batch (*omaggi*: if `net_amount / quantity <= 50.00 €`, `100%` VAT detractable and
    /// `100%` deductible outside plafond; if `> 50.00 €`, `0%` VAT detractable and gross enters plafond).
    ClientGift {
        /// Number of gift units in the invoice (`>= 1`).
        quantity: u32,
    },
    /// Personal `19%` *IRPEF* tax-credit expense (*Art. 15 TUIR*, e.g. medical, education, mortgage).
    PersonalTaxCredit19Percent {
        /// `true` for healthcare (`129.11 €` franchise applied across annual medical total, exempt from caps).
        is_healthcare: bool,
        /// `true` if exempt from `2020+` traceability (NHS/accredited healthcare, medicines, medical devices).
        exempt_from_traceability: bool,
    },
    /// `0%` non-inherent / personal / non-deductible expense (`0%` VAT detractable, `0%` cost deductible).
    NonDeductible,
}

/// Virtual stamp-duty mode (*Imposta di bollo sulle fatture elettroniche*, *Art. 13, Nota 2-bis,
/// Tariffa Parte I allegata al D.P.R. 642/1972* & *Art. 6 D.M. 17 giugno 2014*) on an [`ActiveInvoice`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StampDutyMode {
    /// No virtual stamp duty tracked on this invoice (default for backwards compatibility).
    #[default]
    None,
    /// Automatically applies `constants.vat.stamp_duty_amount` (`2.00 €`) when the invoice carries
    /// `0%` VAT (`VatRate::ZeroExempt`, `VatRate::Custom(Rate::ZERO)`, or `VatPeriodicity::Exempt`)
    /// per the VAT/stamp-duty alternativity principle (*Art. 6 Tabella allegata al D.P.R. 642/1972*)
    /// AND `(net_amount + cassa_integrative_amount).abs() > 77.47 €`.
    ///
    /// Note: on a VAT-exempt `TD04` credit note exceeding `77.47 €`, stamp duty is still `+2.00 €`
    /// (`>= 0.00 €`), never negative.
    Auto,
    /// Explicit virtual stamp-duty amount (`>= 0.00 €`, e.g. parsed directly from FatturaPA
    /// `<DatiBollo><ImportoBollo>` or on mixed invoices containing both VAT-taxable lines and
    /// VAT-exempt/*Art. 15* lines exceeding `77.47 €`).
    Explicit(Money),
}

/// Active sales invoice (*fattura emessa*) issued in a calendar `month` (`1..=12`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveInvoice {
    /// Calendar month of issue/collection (`1..=12`).
    pub month: u8,
    /// Net taxable revenue (*imponibile*).
    pub net_amount: Money,
    /// Optional social-security *rivalsa* (`4%` *Gestione Separata* counts as revenue; *Cassa* integrative
    /// is pass-through for income tax but subject to VAT!).
    pub cassa_integrative_amount: Money,
    /// Applicable VAT tier (ignored / forced to `0%` when the issuer is under *Regime Forfettario*).
    pub vat_rate: VatRate,
    /// Withholding tax rate suffered (*ritenuta d'acconto*, e.g. `Rate::from_percent(20)` for professionals).
    pub withholding_rate: Rate,
    /// Split-payment (*scissione dei pagamenti*, *Art. 17-ter*): VAT is remitted directly by the PA buyer,
    /// so it does not increase the issuer's periodic VAT payable.
    pub split_payment: bool,
    /// Electronic-invoice virtual stamp duty (*Imposta di bollo*, `2.00 €` above `77.47 €`, *D.P.R. 642/1972*).
    #[serde(default)]
    pub stamp_duty: StampDutyMode,
    /// Whether the stamp duty on this invoice is recharged to the client AND NOT already included inside
    /// `net_amount`.
    ///
    /// Under **Risposta a interpello AdE n. 428 del 12 agosto 2022** (*Art. 22 D.P.R. 642/1972* joint
    /// liability rather than *Art. 15 D.P.R. 633/1972* advance in the name and on behalf of the client),
    /// client-recharged stamp duty concurs to taxable `ricavi/compensi` (including the *Forfettario*
    /// `85k`/`100k` thresholds and ATECO profitability base!). Set to `false` when the issuer absorbs the
    /// stamp duty out of pocket OR when the caller already included the `2.00 €` line inside `net_amount`.
    #[serde(default)]
    pub stamp_duty_recharged_to_client: bool,
}

impl ActiveInvoice {
    /// Standard sales invoice (`TD01`/`TD06`) in `month` (`1..=12`) with `net_amount` and `vat_rate`.
    /// Passing a negative `net_amount` is also supported and treated as an active credit note (`TD04`/`TD08`).
    #[must_use]
    pub const fn new(month: u8, net_amount: Money, vat_rate: VatRate) -> Self {
        Self {
            month,
            net_amount,
            cassa_integrative_amount: Money::ZERO,
            vat_rate,
            withholding_rate: Rate::ZERO,
            split_payment: false,
            stamp_duty: StampDutyMode::None,
            stamp_duty_recharged_to_client: false,
        }
    }

    /// Active credit note (*Nota di credito emessa*, FatturaPA **`TD04` / `TD08`**, *Art. 26, c. 2 D.P.R. 633/1972*):
    /// reduces taxable revenue, periodic active VAT, and any client withholding in `month` (`1..=12`).
    /// Accepts either a positive or already-negative `net_reduction` and normalizes it to `<= 0.00 €`.
    #[must_use]
    pub fn credit_note(month: u8, net_reduction: Money, vat_rate: VatRate) -> Self {
        Self::new(month, -net_reduction.abs(), vat_rate)
    }

    /// Adds a client withholding tax rate (e.g. `20%` professional *ritenuta d'acconto*).
    #[must_use]
    pub const fn with_withholding(mut self, rate: Rate) -> Self {
        self.withholding_rate = rate;
        self
    }

    /// Sets the client-billed professional *Cassa* integrative *rivalsa* amount (negated automatically if negative).
    #[must_use]
    pub const fn with_cassa_integrative(mut self, amount: Money) -> Self {
        self.cassa_integrative_amount = amount;
        self
    }

    /// Marks the invoice as subject to PA *Split Payment* (*Art. 17-ter D.P.R. 633/1972*).
    #[must_use]
    pub const fn with_split_payment(mut self, split: bool) -> Self {
        self.split_payment = split;
        self
    }

    /// Enables automatic `2.00 €` virtual stamp-duty evaluation above `77.47 €` on VAT-exempt invoices
    /// (*D.P.R. 642/1972* & *Art. 6 D.M. 17/06/2014*).
    ///
    /// Pass `recharged_to_client = true` when the `2.00 €` bollo is recharged to the client AND is not
    /// already included in `net_amount` (adds `+2.00 €` to `net_revenue` per *Risposta AdE n. 428/2022*);
    /// pass `false` when absorbed by the issuer OR when `net_amount` already includes the `2.00 €` recharge.
    #[must_use]
    pub const fn with_auto_stamp_duty(mut self, recharged_to_client: bool) -> Self {
        self.stamp_duty = StampDutyMode::Auto;
        self.stamp_duty_recharged_to_client = recharged_to_client;
        self
    }

    /// Sets an explicit virtual stamp-duty `amount` (`>= 0.00 €`, e.g. from FatturaPA `<DatiBollo>`).
    ///
    /// Pass `add_to_revenue = true` only when recharged to the client AND not already included in `net_amount`.
    #[must_use]
    pub const fn with_stamp_duty(mut self, amount: Money, add_to_revenue: bool) -> Self {
        self.stamp_duty = StampDutyMode::Explicit(amount);
        self.stamp_duty_recharged_to_client = add_to_revenue;
        self
    }
}

/// Evaluates the virtual stamp duty (*Imposta di bollo*, `>= 0.00 €`) accrued on a single [`ActiveInvoice`]
/// under `constants` (`vat_exempt_regime = true` when `VatPeriodicity::Exempt`, e.g. *Regime Forfettario*).
#[must_use]
pub fn evaluate_active_stamp_duty(
    invoice: &ActiveInvoice,
    constants: &YearConstants,
    vat_exempt_regime: bool,
) -> Money {
    match invoice.stamp_duty {
        StampDutyMode::None => Money::ZERO,
        StampDutyMode::Explicit(amount) => amount.max_amount(Money::ZERO),
        StampDutyMode::Auto => {
            let is_vat_free =
                vat_exempt_regime || invoice.vat_rate.resolve(&constants.vat).is_zero();
            let doc_base = (invoice.net_amount + invoice.cassa_integrative_amount).abs();
            if is_vat_free && doc_base > constants.vat.stamp_duty_exemption_threshold {
                constants.vat.stamp_duty_amount
            } else {
                Money::ZERO
            }
        }
    }
}

/// Passive purchase invoice or receipt (*fattura ricevuta / documento di spesa*) in `month` (`1..=12`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PassiveInvoice {
    /// Calendar month of registration/payment (`1..=12`).
    pub month: u8,
    /// Net taxable cost (*imponibile* before VAT).
    pub net_amount: Money,
    /// VAT rate charged by the supplier.
    pub vat_rate: VatRate,
    /// Statutory expense category governing VAT detractability & income-tax deductibility.
    pub category: ExpenseCategory,
    /// `true` for a formal VAT invoice (*fattura elettronica*); `false` for a receipt (*scontrino/ricevuta*,
    /// where `0%` VAT is detractable and gross `net + VAT` enters cost deductibility).
    pub has_formal_invoice: bool,
    /// `true` if paid via traceable banking/card means; `false` if paid in cash.
    pub traceable: bool,
}

impl PassiveInvoice {
    /// Standard traceable electronic purchase invoice (`has_formal_invoice: true`, `traceable: true`).
    /// Passing a negative `net_amount` is also supported and treated as a supplier credit note (`TD04`/`TD08`).
    #[must_use]
    pub const fn new(
        month: u8,
        net_amount: Money,
        vat_rate: VatRate,
        category: ExpenseCategory,
    ) -> Self {
        Self {
            month,
            net_amount,
            vat_rate,
            category,
            has_formal_invoice: true,
            traceable: true,
        }
    }

    /// Passive credit note received from a supplier (*Nota di credito ricevuta*, FatturaPA **`TD04` / `TD08`**,
    /// *Art. 26, c. 2 D.P.R. 633/1972*): reduces detractable passive VAT and deductible cost in `month`.
    #[must_use]
    pub fn credit_note(
        month: u8,
        net_reduction: Money,
        vat_rate: VatRate,
        category: ExpenseCategory,
    ) -> Self {
        Self::new(month, -net_reduction.abs(), vat_rate, category)
    }

    /// Marks whether the document is a formal VAT invoice (`false` = receipt/scontrino).
    #[must_use]
    pub const fn with_formal_invoice(mut self, has_invoice: bool) -> Self {
        self.has_formal_invoice = has_invoice;
        self
    }

    /// Marks whether payment was made via traceable instruments (`false` = cash).
    #[must_use]
    pub const fn with_traceable(mut self, traceable: bool) -> Self {
        self.traceable = traceable;
        self
    }
}

/// Evaluated VAT and accounting-cost breakdown of a single [`PassiveInvoice`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvaluatedPassiveInvoice {
    /// Net amount before VAT.
    pub net_amount: Money,
    /// Total VAT charged on the document.
    pub gross_vat: Money,
    /// Objective detractable VAT (*IVA detraibile* in periodic liquidation).
    pub detractable_vat: Money,
    /// Non-detractable VAT (*IVA indetraibile* capitalized into `accounting_cost` per *Art. 99 c. 1 TUIR*).
    pub non_detractable_vat: Money,
    /// Total cost entering civil accounting & *TUIR* deductibility (`net_amount + non_detractable_vat`).
    pub accounting_cost: Money,
}

/// Evaluates a single [`PassiveInvoice`] under `constants` (`vat_exempt_regime = true` for *Forfettario*).
///
/// Preserves negative signs on supplier credit notes (`TD04`/`TD08`, *Art. 26, c. 2 D.P.R. 633/1972*)
/// so detractable VAT and deductible costs are reversed symmetrically.
#[must_use]
pub fn evaluate_passive_invoice(
    invoice: &PassiveInvoice,
    constants: &YearConstants,
    vat_exempt_regime: bool,
) -> EvaluatedPassiveInvoice {
    let is_credit_note = invoice.net_amount.is_negative();
    let net = invoice.net_amount.abs();
    let vat_r = invoice.vat_rate.resolve(&constants.vat);
    let gross_vat = net.mul_rate(vat_r).round_cents();
    let sign = |m: Money| if is_credit_note { -m } else { m };

    if vat_exempt_regime || !invoice.has_formal_invoice || gross_vat.is_zero() {
        return EvaluatedPassiveInvoice {
            net_amount: sign(net),
            gross_vat: sign(gross_vat),
            detractable_vat: Money::ZERO,
            non_detractable_vat: sign(gross_vat),
            accounting_cost: sign(net + gross_vat),
        };
    }

    let det_rate = match invoice.category {
        ExpenseCategory::OrdinaryBusiness => Rate::ONE_HUNDRED_PERCENT,
        ExpenseCategory::VehiclePurchase { category, .. }
        | ExpenseCategory::VehicleRental { category, .. } => match category {
            VehicleCategory::UnassignedCorporate | VehicleCategory::EmployeeFringeBenefit => {
                constants.vat.mixed_vehicle_detractable_rate
            }
            VehicleCategory::CommercialAgent | VehicleCategory::InstrumentalExclusive => {
                Rate::ONE_HUNDRED_PERCENT
            }
        },
        ExpenseCategory::VehicleRunningOrFuel { category } => {
            if constants.corporate.cost_deductibility.require_fuel_traceability
                && !invoice.traceable
            {
                Rate::ZERO
            } else {
                match category {
                    VehicleCategory::UnassignedCorporate
                    | VehicleCategory::EmployeeFringeBenefit => {
                        constants.vat.mixed_vehicle_detractable_rate
                    }
                    VehicleCategory::CommercialAgent | VehicleCategory::InstrumentalExclusive => {
                        Rate::ONE_HUNDRED_PERCENT
                    }
                }
            }
        }
        ExpenseCategory::Telephony {
            presumptive_50_percent_vat,
        } => {
            if presumptive_50_percent_vat {
                constants.vat.presumptive_telephony_detractable_rate
            } else {
                Rate::ONE_HUNDRED_PERCENT
            }
        }
        ExpenseCategory::Hospitality { .. } => Rate::ONE_HUNDRED_PERCENT,
        ExpenseCategory::Representation { .. }
        | ExpenseCategory::PersonalTaxCredit19Percent { .. }
        | ExpenseCategory::NonDeductible => Rate::ZERO,
        ExpenseCategory::ClientGift { quantity } => {
            let qty = quantity.max(1);
            let unit_net = net.div_u32_cents(qty);
            if unit_net <= constants.corporate.cost_deductibility.gift_exempt_unit_cap {
                Rate::ONE_HUNDRED_PERCENT
            } else {
                Rate::ZERO
            }
        }
    };

    let detractable_vat = gross_vat.mul_rate(det_rate).round_cents();
    let non_detractable_vat = gross_vat - detractable_vat;

    EvaluatedPassiveInvoice {
        net_amount: sign(net),
        gross_vat: sign(gross_vat),
        detractable_vat: sign(detractable_vat),
        non_detractable_vat: sign(non_detractable_vat),
        accounting_cost: sign(net + non_detractable_vat),
    }
}

/// Summary of active & passive invoices aggregated for corporate/partnership or personal engines.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct InvoiceAggregation {
    /// Total net taxable revenue (`A` / collected fees, including any client-recharged stamp duty
    /// not already in `net_amount` per *Risposta AdE n. 428 del 12 agosto 2022*).
    pub net_revenue: Money,
    /// Total active VAT collected on non-split-payment invoices.
    pub total_active_vat: Money,
    /// Total detractable passive VAT.
    pub total_detractable_vat: Money,
    /// Total client withholding taxes suffered (*ritenute d'acconto*).
    pub total_withholding_taxes: Money,
    /// Total `100%`-deductible ordinary passive-invoice operating costs (`net + non_detracted_vat`).
    pub deductible_operating_costs: Money,
    /// Mapped [`BusinessCostItem`]s (including capitalized non-detracted VAT per *Art. 99 c. 1 TUIR*).
    pub partially_deductible_costs: Vec<BusinessCostItem>,
    /// Mapped personal `19%` [`TaxCredit`]s (for [`TaxProfile`]).
    pub personal_tax_credits: Vec<TaxCredit>,
    /// Total virtual stamp duty (*Imposta di bollo*, *D.P.R. 642/1972*) accrued on active invoices.
    #[serde(default)]
    pub total_stamp_duty: Money,
    /// Portion of `total_stamp_duty` recharged to clients and added to `net_revenue` (*Risposta AdE n. 428/2022*).
    #[serde(default)]
    pub recharged_stamp_duty: Money,
    /// Portion of `total_stamp_duty` paid in cash via F24 during the same calendar year (`due_date.0 == year`).
    ///
    /// Deductible by cash principle in *Regime Ordinario* (*Art. 54, c. 1 TUIR*) and corporate/partnership
    /// regimes (*Art. 99, c. 1 TUIR*), whereas **non-deductible** in *Regime Forfettario* (*Art. 1, c. 64,
    /// L. 190/2014* & *Risposta AdE n. 428/2022*).
    #[serde(default)]
    pub stamp_duty_paid_in_year: Money,
}

/// Periodic or annual electronic-invoice virtual stamp-duty payment (*Imposta di bollo sulle fatture
/// elettroniche*, *Art. 6, c. 2, D.M. 17 giugno 2014*, *Ris. AdE n. 42/E/2019*, & *D.L. 73/2022 art. 3 c. 4*).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StampDutyLiquidation {
    /// Period label (`"Q1"`..`"Q4"`, or `"Annual"` in `2016..=2018`).
    pub label: String,
    /// Official F24 *Sezione Erario* tribute code (`"2521"`..`"2524"` from `2019` per *Ris. AdE n. 42/E/2019*;
    /// `"2501"` in `2016..=2018` per original *Art. 6 D.M. 17/06/2014*).
    pub f24_code: String,
    /// Reference tax year printed on the F24 row (`year`).
    pub reference_year: i32,
    /// Statutory F24 payment deadline `(year, month, day)` after applying any cumulative Q1 / Q1+Q2 deferral.
    pub due_date: (i32, u8, u8),
    /// Accrued stamp-duty amount (`> 0.00 €`) due for this period.
    pub accrued_amount: Money,
    /// `true` when Q1 or Q2 payment was shifted forward under the `250.00 €` (`2020..=2022`) or
    /// `5,000.00 €` (`2023..=2027`, *Art. 3, c. 4, D.L. 73/2022*) cumulative deferral rule.
    pub deferred: bool,
}

/// Single periodic VAT liquidation (*LIPE*: Monthly `M1..=M12` or Quarterly `Q1..=Q4`/Annual).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VatPeriodLiquidation {
    /// Period label (`"M01"`..`"M12"` or `"Q1"`..`"Q3"`, `"Q4/Annual"`).
    pub label: String,
    /// F24 tribute code (`"6001"`..`"6012"`, `"6031"`..`"6033"`, or `"6099"`).
    pub f24_code: String,
    /// Statutory payment date `(year, month, day)`.
    pub due_date: (i32, u8, u8),
    /// Active VAT in the period.
    pub active_vat: Money,
    /// Detractable VAT in the period.
    pub detractable_vat: Money,
    /// `+1.00%` quarterly option interest (*VP12* / *VL36*).
    pub quarterly_interest: Money,
    /// December 27 VAT advance credited in this period (*VP13* in `M12` or `Q4/Annual`).
    pub advance_credited: Money,
    /// Actual F24 cash payment due on `due_date` (`0.00 €` if in credit or carried forward below threshold).
    pub payment_due: Money,
    /// Small debt (`<= 25.82 €` in `2016..=2023`; `<= 100.00 €` in `2024..=2026`) carried forward to next period.
    pub carried_small_debt: Money,
    /// VAT credit carried forward to next period.
    pub carried_credit: Money,
}

/// Complete annual VAT (*IVA*), December 27 *Acconto IVA*, and electronic-invoice virtual stamp-duty
/// (*Imposta di bollo*) report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VatAnnualReport {
    /// Tax year.
    pub year: i32,
    /// `true` when computed using provisional `+1` forecast constants (`year > LATEST_FINALIZED_YEAR`, e.g. `2027`).
    #[serde(default)]
    pub is_provisional_forecast: bool,
    /// Liquidation periodicity.
    pub periodicity: VatPeriodicity,
    /// Period-by-period liquidations (`12` monthly or `4` quarterly/annual).
    pub periods: Vec<VatPeriodLiquidation>,
    /// December 27 *Acconto IVA* (`88%` historical, exempt if `< 103.29 €`; code `6013` monthly / `6035` quarterly).
    pub december_advance_due: Money,
    /// F24 code for `december_advance_due` (`"6013"` or `"6035"`).
    pub december_advance_code: String,
    /// Total VAT + quarterly interest paid across the year's liquidations and Dec 27 advance.
    pub total_vat_payments: Money,
    /// Ending VAT credit carried forward into `year + 1`.
    pub ending_vat_credit: Money,
    /// Historical reference base exported to compute `year + 1`'s `88%` December 27 *Acconto IVA*.
    pub next_year_historical_advance_base: Money,
    /// Electronic-invoice virtual stamp-duty liquidations (`2521`..`2524` or `2501`), populated even
    /// when `periodicity == VatPeriodicity::Exempt` (e.g. *Regime Forfettario*).
    #[serde(default)]
    pub stamp_duty_liquidations: Vec<StampDutyLiquidation>,
    /// Total virtual stamp duty accrued on `year`'s active invoices.
    #[serde(default)]
    pub total_stamp_duty_accrued: Money,
    /// Virtual stamp duty paid in cash during calendar `year` (`Q1`..`Q3` in `2019..=2027`).
    #[serde(default)]
    pub stamp_duty_paid_in_year: Money,
    /// Virtual stamp duty accrued in `year` whose statutory F24 deadline falls in `year + 1`
    /// (`Q4` `2524` due in Jan/Feb of `year + 1`, or annual `2501` in `2016..=2018` due in April of `year + 1`).
    #[serde(default)]
    pub stamp_duty_carried_to_next_year: Money,
}

/// Computes invoice aggregation AND full periodic VAT + virtual stamp-duty liquidations for `year` (`2016..=2027`).
///
/// Active and passive credit notes (`TD04`/`TD08`, negative `net_amount` or [`ActiveInvoice::credit_note`] /
/// [`PassiveInvoice::credit_note`]) reverse taxable revenue/costs, periodic VAT, and withholdings
/// under *Art. 26, cc. 2–3, D.P.R. 633/1972*.
///
/// # Errors
///
/// Returns [`crate::error::TaxError::UnsupportedYear`] if `year` is outside `2016..=2027`.
pub fn compute_invoices_and_vat(
    year: i32,
    periodicity: VatPeriodicity,
    active_invoices: &[ActiveInvoice],
    passive_invoices: &[PassiveInvoice],
    prior_vat_credit: Money,
    prior_year_advance_base: Money,
) -> Result<(InvoiceAggregation, VatAnnualReport)> {
    let constants = YearConstants::for_year(year)?;
    Ok(compute_invoices_and_vat_with_constants(
        &constants,
        periodicity,
        active_invoices,
        passive_invoices,
        prior_vat_credit,
        prior_year_advance_base,
    ))
}

/// Computes invoice aggregation AND full periodic VAT + virtual stamp-duty liquidations using explicit [`YearConstants`].
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn compute_invoices_and_vat_with_constants(
    constants: &YearConstants,
    periodicity: VatPeriodicity,
    active_invoices: &[ActiveInvoice],
    passive_invoices: &[PassiveInvoice],
    prior_vat_credit: Money,
    prior_year_advance_base: Money,
) -> (InvoiceAggregation, VatAnnualReport) {
    let vat_exempt = periodicity == VatPeriodicity::Exempt;

    let mut monthly_active_vat = [Money::ZERO; 12];
    let mut monthly_detractable_vat = [Money::ZERO; 12];
    let mut quarterly_stamp_duty = [Money::ZERO; 4];
    let mut agg = InvoiceAggregation::default();
    let mut telephony_net_cost = Money::ZERO;
    // Keyed by `(incurred_abroad, traceable)`:
    let mut hospitality_pools: BTreeMap<(bool, bool), Money> = BTreeMap::new();
    // Keyed by `(is_hospitality, traceable)`:
    let mut representation_pools: BTreeMap<(bool, bool), Money> = BTreeMap::new();
    let mut healthcare_gross_total = Money::ZERO;
    let mut healthcare_all_traceable = true;
    let mut healthcare_all_exempt = true;

    for inv in active_invoices {
        let idx = usize::from(inv.month.clamp(1, 12) - 1);
        // Art. 26, c. 2 D.P.R. 633/1972 & FatturaPA TD04/TD08: preserve negative amounts on credit notes!
        let net = inv.net_amount;
        let cassa_int = inv.cassa_integrative_amount;
        agg.net_revenue = agg.net_revenue + net;
        agg.total_withholding_taxes =
            agg.total_withholding_taxes + net.mul_rate(inv.withholding_rate).round_cents();

        let bollo = evaluate_active_stamp_duty(inv, constants, vat_exempt);
        if bollo.is_positive() {
            quarterly_stamp_duty[idx / 3] = quarterly_stamp_duty[idx / 3] + bollo;
            agg.total_stamp_duty = agg.total_stamp_duty + bollo;
            // Risposta AdE n. 428/2022 (Art. 22 D.P.R. 642/1972): client-recharged stamp duty on active
            // invoices concurs to taxable ricavi/compensi (both in Forfettario and Ordinary/IRES).
            if inv.stamp_duty_recharged_to_client && !net.is_negative() {
                agg.recharged_stamp_duty = agg.recharged_stamp_duty + bollo;
                agg.net_revenue = agg.net_revenue + bollo;
            }
        }

        if !vat_exempt && !inv.split_payment {
            let vat_base = net + cassa_int;
            let vat = vat_base
                .mul_rate(inv.vat_rate.resolve(&constants.vat))
                .round_cents();
            monthly_active_vat[idx] = monthly_active_vat[idx] + vat;
            agg.total_active_vat = agg.total_active_vat + vat;
        }
    }
    agg.total_withholding_taxes = agg.total_withholding_taxes.max_amount(Money::ZERO);

    for inv in passive_invoices {
        let idx = usize::from(inv.month.clamp(1, 12) - 1);
        let eval = evaluate_passive_invoice(inv, constants, vat_exempt);
        monthly_detractable_vat[idx] = monthly_detractable_vat[idx] + eval.detractable_vat;
        agg.total_detractable_vat = agg.total_detractable_vat + eval.detractable_vat;

        match inv.category {
            ExpenseCategory::OrdinaryBusiness => {
                agg.deductible_operating_costs =
                    agg.deductible_operating_costs + eval.accounting_cost;
            }
            ExpenseCategory::VehiclePurchase {
                category,
                depreciation_rate,
            } => {
                if eval.accounting_cost.is_positive() {
                    agg.partially_deductible_costs
                        .push(BusinessCostItem::OwnedVehicle {
                            category,
                            purchase_cost: eval.accounting_cost,
                            depreciation_rate,
                            running_costs: Money::ZERO,
                            fuel_traceable: inv.traceable,
                        });
                }
            }
            ExpenseCategory::VehicleRunningOrFuel { category } => {
                if eval.accounting_cost.is_positive() {
                    agg.partially_deductible_costs
                        .push(BusinessCostItem::OwnedVehicle {
                            category,
                            purchase_cost: Money::ZERO,
                            depreciation_rate: Rate::ZERO,
                            running_costs: eval.accounting_cost,
                            fuel_traceable: inv.traceable,
                        });
                }
            }
            ExpenseCategory::VehicleRental {
                category,
                contract_days,
            } => {
                if eval.accounting_cost.is_positive() {
                    agg.partially_deductible_costs
                        .push(BusinessCostItem::RentedVehicle {
                            category,
                            pure_hire_cost: eval.accounting_cost,
                            service_cost: Money::ZERO,
                            contract_days,
                            traceable: inv.traceable,
                        });
                }
            }
            ExpenseCategory::Telephony { .. } => {
                telephony_net_cost = telephony_net_cost + eval.accounting_cost;
            }
            ExpenseCategory::Hospitality { incurred_abroad } => {
                let entry = hospitality_pools
                    .entry((incurred_abroad, inv.traceable))
                    .or_insert(Money::ZERO);
                *entry = *entry + eval.accounting_cost;
            }
            ExpenseCategory::Representation { is_hospitality } => {
                let entry = representation_pools
                    .entry((is_hospitality, inv.traceable))
                    .or_insert(Money::ZERO);
                *entry = *entry + eval.accounting_cost;
            }
            ExpenseCategory::ClientGift { quantity } => {
                if eval.accounting_cost.is_positive() {
                    let qty = quantity.max(1);
                    let unit_val = eval.accounting_cost.div_u32_cents(qty);
                    agg.partially_deductible_costs
                        .push(BusinessCostItem::ClientGift {
                            total_amount: eval.accounting_cost,
                            unit_value: unit_val,
                            traceable: inv.traceable,
                        });
                }
            }
            ExpenseCategory::PersonalTaxCredit19Percent {
                is_healthcare,
                exempt_from_traceability,
            } => {
                if is_healthcare {
                    healthcare_gross_total = healthcare_gross_total + eval.accounting_cost;
                    if eval.accounting_cost.is_positive() {
                        healthcare_all_traceable &= inv.traceable;
                        healthcare_all_exempt &= exempt_from_traceability;
                    }
                } else if eval.accounting_cost.is_positive() {
                    agg.personal_tax_credits.push(
                        TaxCredit::percentage(eval.accounting_cost, Rate::from_percent(19))
                            .with_traceable(inv.traceable)
                            .with_traceability_exemption(exempt_from_traceability),
                    );
                }
            }
            ExpenseCategory::NonDeductible => {}
        }
    }

    if telephony_net_cost.is_positive() {
        agg.partially_deductible_costs
            .push(BusinessCostItem::Telephony {
                amount: telephony_net_cost,
            });
    }
    for ((incurred_abroad, traceable), amount) in hospitality_pools {
        if amount.is_positive() {
            agg.partially_deductible_costs
                .push(BusinessCostItem::Hospitality {
                    amount,
                    incurred_abroad,
                    traceable,
                });
        }
    }
    for ((is_hospitality, traceable), amount) in representation_pools {
        if amount.is_positive() {
            agg.partially_deductible_costs
                .push(BusinessCostItem::RepresentationExpense {
                    amount,
                    is_hospitality,
                    traceable,
                });
        }
    }

    if healthcare_gross_total.is_positive() {
        agg.personal_tax_credits.push(
            TaxCredit::healthcare(healthcare_gross_total)
                .with_traceable(healthcare_all_traceable)
                .with_traceability_exemption(healthcare_all_exempt),
        );
    }

    let mut vat_report = compute_vat_liquidations(
        constants.year,
        constants.is_provisional_forecast,
        periodicity,
        &monthly_active_vat,
        &monthly_detractable_vat,
        prior_vat_credit,
        prior_year_advance_base,
        &constants.vat,
    );
    let (sd_liquidations, sd_total, sd_in_year, sd_next_year) =
        compute_stamp_duty_liquidations(constants.year, &quarterly_stamp_duty, &constants.vat);
    agg.stamp_duty_paid_in_year = sd_in_year;
    vat_report.stamp_duty_liquidations = sd_liquidations;
    vat_report.total_stamp_duty_accrued = sd_total;
    vat_report.stamp_duty_paid_in_year = sd_in_year;
    vat_report.stamp_duty_carried_to_next_year = sd_next_year;

    (agg, vat_report)
}

const fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

/// Computes electronic-invoice virtual stamp-duty liquidations (*Art. 6, c. 2, D.M. 17 giugno 2014*,
/// *Risoluzione AdE n. 42/E del 9 febbraio 2019*, *D.M. 4 dicembre 2020*, & *Art. 3, c. 4, D.L. 73/2022*).
fn compute_stamp_duty_liquidations(
    year: i32,
    quarterly_bollo: &[Money; 4],
    c: &VatConstants,
) -> (Vec<StampDutyLiquidation>, Money, Money, Money) {
    let q1 = quarterly_bollo[0];
    let q2 = quarterly_bollo[1];
    let q3 = quarterly_bollo[2];
    let q4 = quarterly_bollo[3];
    let total = q1 + q2 + q3 + q4;
    if !total.is_positive() {
        return (Vec::new(), Money::ZERO, Money::ZERO, Money::ZERO);
    }

    match c.stamp_duty_schedule_regime {
        StampDutyScheduleRegime::Annual120Days2501 => {
            // Original Art. 6 c. 2 D.M. 17/06/2014 (2016..=2018): 120th day of year + 1 (Apr 30, or Apr 29 leap year), code 2501.
            let apr_day = if is_leap_year(year + 1) { 29 } else { 30 };
            let liq = StampDutyLiquidation {
                label: "Annual".to_owned(),
                f24_code: "2501".to_owned(),
                reference_year: year,
                due_date: (year + 1, 4, apr_day),
                accrued_amount: total,
                deferred: false,
            };
            (vec![liq], total, Money::ZERO, total)
        }
        StampDutyScheduleRegime::Quarterly20thDay | StampDutyScheduleRegime::ModernQuarterly => {
            let (q1_base, q2_base, q3_base, q4_base) = match c.stamp_duty_schedule_regime {
                StampDutyScheduleRegime::Quarterly20thDay => {
                    ((year, 4, 20), (year, 7, 20), (year, 10, 20), (year + 1, 1, 20))
                }
                _ => {
                    // D.M. 4 dicembre 2020 + D.L. 73/2022 art. 3 c. 4: Q4 due last day of February (28 or 29).
                    let feb_last = if is_leap_year(year + 1) { 29 } else { 28 };
                    (
                        (year, 5, 31),
                        (year, 9, 30),
                        (year, 11, 30),
                        (year + 1, 2, feb_last),
                    )
                }
            };

            let thr = c.stamp_duty_deferral_threshold;
            let q1_plus_q2 = q1 + q2;
            let (q1_due, q1_def) = if q1.is_positive() && q1 <= thr {
                if q1_plus_q2 <= thr {
                    (q3_base, true)
                } else {
                    (q2_base, true)
                }
            } else {
                (q1_base, false)
            };
            let (q2_due, q2_def) = if q2.is_positive() && q1_plus_q2 <= thr {
                (q3_base, true)
            } else {
                (q2_base, false)
            };

            // Risoluzione AdE n. 42/E del 9 febbraio 2019: dedicated e-invoice F24 codes 2521..2524!
            let candidates = [
                ("Q1", "2521", q1, q1_due, q1_def),
                ("Q2", "2522", q2, q2_due, q2_def),
                ("Q3", "2523", q3, q3_base, false),
                ("Q4", "2524", q4, q4_base, false),
            ];
            let mut liquidations = Vec::new();
            let mut paid_in_year = Money::ZERO;
            let mut paid_next_year = Money::ZERO;
            for (label, code, amt, due_date, deferred) in candidates {
                if amt.is_positive() {
                    if due_date.0 == year {
                        paid_in_year = paid_in_year + amt;
                    } else {
                        paid_next_year = paid_next_year + amt;
                    }
                    liquidations.push(StampDutyLiquidation {
                        label: label.to_owned(),
                        f24_code: code.to_owned(),
                        reference_year: year,
                        due_date,
                        accrued_amount: amt,
                        deferred,
                    });
                }
            }
            (liquidations, total, paid_in_year, paid_next_year)
        }
    }
}

#[allow(clippy::too_many_lines, clippy::too_many_arguments)]
fn compute_vat_liquidations(
    year: i32,
    is_provisional_forecast: bool,
    periodicity: VatPeriodicity,
    monthly_active: &[Money; 12],
    monthly_detractable: &[Money; 12],
    prior_vat_credit: Money,
    prior_year_advance_base: Money,
    c: &VatConstants,
) -> VatAnnualReport {
    if periodicity == VatPeriodicity::Exempt {
        return unreachable_exempt_vat(year, is_provisional_forecast);
    }

    let raw_adv = prior_year_advance_base
        .max_amount(Money::ZERO)
        .mul_rate(c.advance_rate)
        .round_cents();
    let december_advance_due = if raw_adv < c.advance_exemption_threshold {
        Money::ZERO
    } else {
        raw_adv
    };

    let mut periods = Vec::new();
    let mut prev_credit = prior_vat_credit.max_amount(Money::ZERO);
    let mut prev_small_debt = Money::ZERO;
    let mut total_payments = december_advance_due;
    let mut next_year_hist_base = Money::ZERO;

    match periodicity {
        VatPeriodicity::Monthly => {
            for m in 1_u8..=12_u8 {
                let idx = usize::from(m - 1);
                let act = monthly_active[idx];
                let det = monthly_detractable[idx];
                let delta = (act - det) + prev_small_debt - prev_credit;
                let adv_cred = if m == 12 {
                    december_advance_due
                } else {
                    Money::ZERO
                };
                if m == 12 {
                    next_year_hist_base = delta.max_amount(Money::ZERO);
                }
                let net_bal = delta - adv_cred;

                let due_date = match m {
                    7 => (year, 8, 20), // Ferragosto structural deferral
                    12 => (year + 1, 1, 16),
                    other => (year, other + 1, 16),
                };
                let (payment_due, next_small_debt, next_credit) = if net_bal.is_negative() {
                    (Money::ZERO, Money::ZERO, -net_bal)
                } else if net_bal.is_zero() {
                    (Money::ZERO, Money::ZERO, Money::ZERO)
                } else if m == 11 && c.december_16_small_debt_settlement {
                    // D.Lgs. 1/2024 art. 9: November LIPE due Dec 16 must settle any <= €100 debt!
                    (net_bal, Money::ZERO, Money::ZERO)
                } else if m == 12 {
                    if net_bal <= c.annual_balance_exemption_threshold {
                        (Money::ZERO, Money::ZERO, Money::ZERO)
                    } else {
                        (net_bal, Money::ZERO, Money::ZERO)
                    }
                } else if net_bal <= c.periodic_payment_threshold {
                    (Money::ZERO, net_bal, Money::ZERO)
                } else {
                    (net_bal, Money::ZERO, Money::ZERO)
                };

                prev_small_debt = next_small_debt;
                prev_credit = next_credit;
                total_payments = total_payments + payment_due;

                periods.push(VatPeriodLiquidation {
                    label: format!("M{m:02}"),
                    f24_code: format!("60{m:02}"),
                    due_date,
                    active_vat: act,
                    detractable_vat: det,
                    quarterly_interest: Money::ZERO,
                    advance_credited: adv_cred,
                    payment_due,
                    carried_small_debt: prev_small_debt,
                    carried_credit: prev_credit,
                });
            }

            VatAnnualReport {
                year,
                is_provisional_forecast,
                periodicity,
                periods,
                december_advance_due,
                december_advance_code: "6013".to_owned(),
                total_vat_payments: total_payments,
                ending_vat_credit: prev_credit,
                next_year_historical_advance_base: next_year_hist_base,
                stamp_duty_liquidations: Vec::new(),
                total_stamp_duty_accrued: Money::ZERO,
                stamp_duty_paid_in_year: Money::ZERO,
                stamp_duty_carried_to_next_year: Money::ZERO,
            }
        }
        VatPeriodicity::QuarterlyByOption => {
            for q in 1_u8..=4_u8 {
                let start = usize::from((q - 1) * 3);
                let act =
                    monthly_active[start] + monthly_active[start + 1] + monthly_active[start + 2];
                let det = monthly_detractable[start]
                    + monthly_detractable[start + 1]
                    + monthly_detractable[start + 2];

                let delta = (act - det) + prev_small_debt - prev_credit;
                let adv_cred = if q == 4 {
                    december_advance_due
                } else {
                    Money::ZERO
                };
                if q == 4 {
                    // Ris. AdE 157/E/2004: annual historical base ex-1% interest BEFORE subtracting Dec 27 advance!
                    next_year_hist_base = delta.max_amount(Money::ZERO);
                }

                let net_before_int = delta - adv_cred;
                let q_int = if net_before_int.is_positive() {
                    net_before_int.mul_rate(c.quarterly_interest_rate).round_cents()
                } else {
                    Money::ZERO
                };
                let net_bal = net_before_int + q_int;

                let mut due_date = match q {
                    1 => (year, 5, 16),
                    2 => (year, 8, 20),
                    3 => (year, 11, 16),
                    _ => (year + 1, 3, 16),
                };

                let (payment_due, next_small_debt, next_credit) = if net_before_int.is_negative() {
                    (Money::ZERO, Money::ZERO, -net_before_int)
                } else if net_bal.is_zero() {
                    (Money::ZERO, Money::ZERO, Money::ZERO)
                } else if q == 3
                    && net_bal <= c.periodic_payment_threshold
                    && c.december_16_small_debt_settlement
                {
                    // D.Lgs. 1/2024 art. 9: Q3 <= €100 deferred past Nov 16 MUST be paid by Dec 16!
                    due_date = (year, 12, 16);
                    (net_bal, Money::ZERO, Money::ZERO)
                } else if q == 4 {
                    if net_before_int <= c.annual_balance_exemption_threshold {
                        (Money::ZERO, Money::ZERO, Money::ZERO)
                    } else {
                        (net_bal, Money::ZERO, Money::ZERO)
                    }
                } else if net_bal <= c.periodic_payment_threshold {
                    (Money::ZERO, net_bal, Money::ZERO)
                } else {
                    (net_bal, Money::ZERO, Money::ZERO)
                };

                prev_small_debt = next_small_debt;
                prev_credit = next_credit;
                total_payments = total_payments + payment_due;

                let (label, code) = if q < 4 {
                    (format!("Q{q}"), format!("603{q}"))
                } else {
                    ("Q4/Annual".to_owned(), "6099".to_owned())
                };

                periods.push(VatPeriodLiquidation {
                    label,
                    f24_code: code,
                    due_date,
                    active_vat: act,
                    detractable_vat: det,
                    quarterly_interest: q_int,
                    advance_credited: adv_cred,
                    payment_due,
                    carried_small_debt: prev_small_debt,
                    carried_credit: prev_credit,
                });
            }

            VatAnnualReport {
                year,
                is_provisional_forecast,
                periodicity,
                periods,
                december_advance_due,
                december_advance_code: "6035".to_owned(),
                total_vat_payments: total_payments,
                ending_vat_credit: prev_credit,
                next_year_historical_advance_base: next_year_hist_base,
                stamp_duty_liquidations: Vec::new(),
                total_stamp_duty_accrued: Money::ZERO,
                stamp_duty_paid_in_year: Money::ZERO,
                stamp_duty_carried_to_next_year: Money::ZERO,
            }
        }
        VatPeriodicity::Exempt => unreachable_exempt_vat(year, is_provisional_forecast),
    }
}

fn unreachable_exempt_vat(year: i32, is_provisional_forecast: bool) -> VatAnnualReport {
    VatAnnualReport {
        year,
        is_provisional_forecast,
        periodicity: VatPeriodicity::Exempt,
        periods: Vec::new(),
        december_advance_due: Money::ZERO,
        december_advance_code: String::new(),
        total_vat_payments: Money::ZERO,
        ending_vat_credit: Money::ZERO,
        next_year_historical_advance_base: Money::ZERO,
        stamp_duty_liquidations: Vec::new(),
        total_stamp_duty_accrued: Money::ZERO,
        stamp_duty_paid_in_year: Money::ZERO,
        stamp_duty_carried_to_next_year: Money::ZERO,
    }
}

// =============================================================================
// Unified Chronological Modello F24 Scheduler (Erario, Regioni & INPS)
// =============================================================================

fn push_vat_and_stamp_duty_f24(
    map: &mut BTreeMap<(i32, u8, u8), Vec<F24LineItem>>,
    vat: Option<&VatAnnualReport>,
    year: i32,
) {
    let Some(v) = vat else {
        return;
    };
    for p in &v.periods {
        push_f24(
            map,
            p.due_date,
            F24Section::Erario,
            &p.f24_code,
            year,
            format!("VAT periodic/annual liquidation ({})", p.label),
            p.payment_due,
        );
    }
    if v.december_advance_due.is_positive() {
        push_f24(
            map,
            (year, 12, 27),
            F24Section::Erario,
            &v.december_advance_code,
            year,
            "VAT December 27 historical advance (88%)",
            v.december_advance_due,
        );
    }
    for sd in &v.stamp_duty_liquidations {
        let desc = if sd.deferred {
            format!(
                "Electronic-invoice virtual stamp duty ({}, deferred)",
                sd.label
            )
        } else {
            format!("Electronic-invoice virtual stamp duty ({})", sd.label)
        };
        push_f24(
            map,
            sd.due_date,
            F24Section::Erario,
            &sd.f24_code,
            sd.reference_year,
            desc,
            sd.accrued_amount,
        );
    }
}

/// Section of *Modello F24*.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum F24Section {
    /// *Sezione Erario* (IRPEF, Forfettario, IRES, IVA, Bollo `2521..2524`/`2501`, IVAFE, RT/RM/Crypto).
    Erario,
    /// *Sezione Regioni* (IRAP).
    Regioni,
    /// *Sezione INPS* (`AF`/`CF`, `AP`/`CP`, `PXX`/`P10`).
    Inps,
}

/// Single tribute or contribution line inside an [`F24PaymentEvent`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct F24LineItem {
    /// F24 section (`Erario`, `Regioni`, `Inps`).
    pub section: F24Section,
    /// Official *Agenzia delle Entrate* / *INPS* tribute or causale code (e.g. `"1792"`, `"2003"`, `"6032"`, `"CP"`).
    pub code: String,
    /// Reference tax year printed on the F24 row.
    pub reference_year: i32,
    /// Clear English description of the tax/installment.
    pub description: String,
    /// Payable amount (`> 0.00 €`).
    pub amount: Money,
}

/// Aggregated F24 payment deadline grouping all rows due on `due_date`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct F24PaymentEvent {
    /// Statutory deadline `(year, month, day)`.
    pub due_date: (i32, u8, u8),
    /// Individual tribute/contribution rows due on this date.
    pub items: Vec<F24LineItem>,
    /// Total F24 cash outlay on `due_date`.
    pub total_amount: Money,
}

/// Complete chronological *Modello F24* payment schedule associated with a tax year.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct F24Schedule {
    /// Ordered payment deadlines `(year, month, day)`.
    pub events: Vec<F24PaymentEvent>,
    /// Grand total across all scheduled F24 deadlines.
    pub total_scheduled_payments: Money,
    /// Next-year variable *INPS* advance total forecast (*Quadro RR*: `100%` `50%+50%` for IVS excess;
    /// `80%` `40%+40%` for *Gestione Separata*).
    pub next_year_inps_variable_advance_total: Money,
}

fn push_f24(
    map: &mut BTreeMap<(i32, u8, u8), Vec<F24LineItem>>,
    due_date: (i32, u8, u8),
    section: F24Section,
    code: &str,
    reference_year: i32,
    description: impl Into<String>,
    amount: Money,
) {
    if amount.is_positive() {
        map.entry(due_date).or_default().push(F24LineItem {
            section,
            code: code.to_owned(),
            reference_year,
            description: description.into(),
            amount,
        });
    }
}

fn finalize_f24(
    map: BTreeMap<(i32, u8, u8), Vec<F24LineItem>>,
    inps_var_adv_total: Money,
) -> F24Schedule {
    let mut events = Vec::with_capacity(map.len());
    let mut grand_total = Money::ZERO;
    for (due_date, items) in map {
        let total_amount: Money = items.iter().map(|i| i.amount).sum();
        grand_total = grand_total + total_amount;
        events.push(F24PaymentEvent {
            due_date,
            items,
            total_amount,
        });
    }
    F24Schedule {
        events,
        total_scheduled_payments: grand_total,
        next_year_inps_variable_advance_total: inps_var_adv_total,
    }
}

/// Builds the complete chronological **Modello F24** schedule for a personal/freelance [`TaxReport`]
/// (including periodic/annual VAT when `vat` is `Some`, fixed quarterly *INPS* `AF`/`CF`, and
/// *Quadro RR* variable *INPS* balance + `50%+50%` IVS / `40%+40%` *Gestione Separata* advances!).
///
/// Automatically uses [`YearConstants::for_year_or_latest`] when `report.year >= MAX_SUPPORTED_YEAR`
/// (e.g. `2027` -> `2028` advances, or custom `calculate_with_constants` runs) so F24 advance rows
/// are never dropped.
#[must_use]
pub fn build_personal_f24_schedule(
    profile: &TaxProfile,
    report: &TaxReport,
    vat: Option<&VatAnnualReport>,
    inps_variable_advances_paid: Money,
) -> F24Schedule {
    let curr_c = YearConstants::for_year_or_latest(report.year).unwrap_or(CONSTANTS_2027);
    let next_c = YearConstants::for_year_or_latest(report.year + 1).unwrap_or(curr_c);
    build_personal_f24_schedule_with_constants(
        profile,
        report,
        vat,
        inps_variable_advances_paid,
        &curr_c,
        &next_c,
    )
}

/// Builds the complete chronological **Modello F24** schedule for a personal/freelance [`TaxReport`]
/// using explicit `current_constants` (`report.year`) and `next_year_constants` (`report.year + 1`).
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn build_personal_f24_schedule_with_constants(
    profile: &TaxProfile,
    report: &TaxReport,
    vat: Option<&VatAnnualReport>,
    inps_variable_advances_paid: Money,
    current_constants: &YearConstants,
    next_year_constants: &YearConstants,
) -> F24Schedule {
    let mut map: BTreeMap<(i32, u8, u8), Vec<F24LineItem>> = BTreeMap::new();
    let y = report.year;
    let next_y = y + 1;
    // D.L. 193/2016 art. 7-quater moved June 16 Saldo+1st Adv deadline to June 30 from 2017 onwards.
    let june_day: u8 = if next_y <= 2016 { 16 } else { 30 };
    let june_date = (next_y, 6, june_day);
    let nov_date = (next_y, 11, 30);

    // 1. Periodic VAT, Dec 27 Acconto IVA, & electronic-invoice virtual stamp duty (2521..2524 / 2501).
    push_vat_and_stamp_duty_f24(&mut map, vat, y);

    // 2. Direct Income Tax, IVAFE & Substitute Capital Gains (June Y+1 Saldo + 1st Adv, Nov Y+1 2nd Adv).
    //    Modello F24 separates Quadro LM (1792/1790/1791) and Quadro RN IRPEF (4001/4033/4034),
    //    and honors `profile.isa_subject` (Art. 58 D.L. 124/2019: 50%/50% ISA split).
    let is_active_fr = report
        .flat_rate
        .as_ref()
        .is_some_and(|fr| !fr.immediate_ordinary_exit);
    let uses_isa_split = is_active_fr || profile.isa_subject;
    let (lm_tax, rn_tax) = if is_active_fr {
        let fr = report.flat_rate.as_ref();
        (
            fr.map_or(Money::ZERO, |f| f.substitute_tax),
            fr.map_or(Money::ZERO, |f| f.rl_irpef_tax),
        )
    } else {
        (Money::ZERO, report.income_tax)
    };

    // Art. 17 D.Lgs. 241/1997 horizontal F24 compensation: cascade any excess prepayment credit
    // across Quadro LM (1792) -> Quadro RN (4001) -> IVAFE (4043) -> RT (1100) -> Crypto (1715) -> RM (1242)
    // so June F24 balance rows always sum identically to `report.payment_schedule.balance_due`.
    let clean_tax_adv = report.payment_schedule.advances_paid;
    let lm_saldo = lm_tax.saturating_sub_zero(clean_tax_adv);
    let rem_after_lm = clean_tax_adv.saturating_sub_zero(lm_tax);
    let rn_saldo = rn_tax.saturating_sub_zero(rem_after_lm);
    let rem_adv_after_inc = rem_after_lm.saturating_sub_zero(rn_tax);
    let ivafe_saldo = report
        .investments
        .ivafe_tax
        .saturating_sub_zero(rem_adv_after_inc);
    let rem_after_ivafe = rem_adv_after_inc.saturating_sub_zero(report.investments.ivafe_tax);
    let rt_saldo = report.investments.rt_tax.saturating_sub_zero(rem_after_ivafe);
    let rem_after_rt = rem_after_ivafe.saturating_sub_zero(report.investments.rt_tax);
    let crypto_saldo = report
        .investments
        .crypto_tax
        .saturating_sub_zero(rem_after_rt);
    let rem_after_crypto = rem_after_rt.saturating_sub_zero(report.investments.crypto_tax);
    let rm_saldo = report
        .investments
        .rm_tax
        .saturating_sub_zero(rem_after_crypto);

    push_f24(
        &mut map,
        june_date,
        F24Section::Erario,
        "1792",
        y,
        "Regime Forfettario substitute tax balance (Saldo)",
        lm_saldo,
    );
    push_f24(
        &mut map,
        june_date,
        F24Section::Erario,
        "4001",
        y,
        "IRPEF income tax balance (Saldo)",
        rn_saldo,
    );
    push_f24(
        &mut map,
        june_date,
        F24Section::Erario,
        "4043",
        y,
        "IVAFE foreign wealth tax balance (Saldo)",
        ivafe_saldo,
    );
    push_f24(
        &mut map,
        june_date,
        F24Section::Erario,
        "1100",
        y,
        "Quadro RT financial capital gains substitute tax",
        rt_saldo,
    );
    let crypto_code = if y >= 2023 { "1715" } else { "1100" };
    push_f24(
        &mut map,
        june_date,
        F24Section::Erario,
        crypto_code,
        y,
        "Quadro RT crypto-asset substitute tax",
        crypto_saldo,
    );
    push_f24(
        &mut map,
        june_date,
        F24Section::Erario,
        "1242",
        y,
        "Quadro RM foreign capital income substitute tax",
        rm_saldo,
    );

    let (_, lm_adv1, lm_adv2) =
        crate::engine::compute_single_tax_advance(lm_tax, true, &current_constants.advances);
    let (_, rn_adv1, rn_adv2) = crate::engine::compute_single_tax_advance(
        rn_tax,
        uses_isa_split,
        &current_constants.advances,
    );
    let (_, iv_adv1, iv_adv2) = crate::engine::compute_single_tax_advance(
        report.investments.ivafe_tax,
        false,
        &current_constants.advances,
    );
    push_f24(
        &mut map,
        june_date,
        F24Section::Erario,
        "1790",
        next_y,
        "Regime Forfettario substitute tax 1st advance",
        lm_adv1,
    );
    push_f24(
        &mut map,
        nov_date,
        F24Section::Erario,
        "1791",
        next_y,
        "Regime Forfettario substitute tax 2nd/single advance",
        lm_adv2,
    );
    push_f24(
        &mut map,
        june_date,
        F24Section::Erario,
        "4033",
        next_y,
        "IRPEF income tax 1st advance",
        rn_adv1,
    );
    push_f24(
        &mut map,
        nov_date,
        F24Section::Erario,
        "4034",
        next_y,
        "IRPEF income tax 2nd/single advance",
        rn_adv2,
    );
    push_f24(
        &mut map,
        june_date,
        F24Section::Erario,
        "4047",
        next_y,
        "IVAFE 1st advance",
        iv_adv1,
    );
    push_f24(
        &mut map,
        nov_date,
        F24Section::Erario,
        "4048",
        next_y,
        "IVAFE 2nd/single advance",
        iv_adv2,
    );

    // 3. INPS Fixed Quarterly Installments (AF/CF) & Quadro RR Variable Saldo + Advances!
    let mut inps_var_adv_total = Money::ZERO;
    if let (Some(ss_cfg), Some(ss_rep)) = (&profile.social_security, &report.social_security) {
        match ss_cfg.fund {
            SocialSecurityFund::InpsArtisans | SocialSecurityFund::InpsMerchants => {
                let is_art = ss_cfg.fund == SocialSecurityFund::InpsArtisans;
                let fixed_code = if is_art { "AF" } else { "CF" };
                let var_code = if is_art { "AP" } else { "CP" };

                let q_dates = [(y, 5, 16), (y, 8, 20), (y, 11, 16), (next_y, 2, 16)];
                for (q_idx, (&q_amt, &q_date)) in ss_rep
                    .fixed_quarterly_installments
                    .iter()
                    .zip(q_dates.iter())
                    .enumerate()
                {
                    push_f24(
                        &mut map,
                        q_date,
                        F24Section::Inps,
                        fixed_code,
                        y,
                        format!("INPS fixed minimum contribution Q{}", q_idx + 1),
                        q_amt,
                    );
                }

                let var_saldo = ss_rep
                    .variable_contribution
                    .saturating_sub_zero(inps_variable_advances_paid.max_amount(Money::ZERO));
                push_f24(
                    &mut map,
                    june_date,
                    F24Section::Inps,
                    var_code,
                    y,
                    "INPS variable excess contribution balance (Saldo)",
                    var_saldo,
                );

                // Quadro RR Sez. I: 100% variable advance (50% June + 50% Nov) recalculated with next_y thresholds.
                let allow_fr_disc = matches!(profile.regime, TaxRegime::FlatRate(_)) && is_active_fr;
                let next_ss = compute_social_security(
                    &next_year_constants.social_security,
                    ss_cfg,
                    ss_rep.pensionable_income,
                    report.gross_revenue,
                    allow_fr_disc,
                );
                inps_var_adv_total = next_ss.variable_contribution;
                if inps_var_adv_total.is_positive() {
                    let first = inps_var_adv_total
                        .mul_rate(Rate::from_percent(50))
                        .round_cents();
                    let second = inps_var_adv_total - first;
                    push_f24(
                        &mut map,
                        june_date,
                        F24Section::Inps,
                        var_code,
                        next_y,
                        "INPS variable excess 1st advance (50%)",
                        first,
                    );
                    push_f24(
                        &mut map,
                        nov_date,
                        F24Section::Inps,
                        var_code,
                        next_y,
                        "INPS variable excess 2nd advance (50%)",
                        second,
                    );
                }
            }
            SocialSecurityFund::InpsSeparate => {
                let code = if ss_cfg.other_mandatory_coverage {
                    "P10"
                } else {
                    "PXX"
                };
                let gs_saldo = ss_rep
                    .total_due
                    .saturating_sub_zero(inps_variable_advances_paid.max_amount(Money::ZERO));
                push_f24(
                    &mut map,
                    june_date,
                    F24Section::Inps,
                    code,
                    y,
                    "INPS Gestione Separata balance (Saldo)",
                    gs_saldo,
                );

                // Art. 1 c. 212 L. 662/1996 (Quadro RR Sez. II): 80% advance = 40% June + 40% November!
                let next_ss = compute_social_security(
                    &next_year_constants.social_security,
                    &SocialSecuritySettings {
                        inps_discount: InpsDiscount::None,
                        ..*ss_cfg
                    },
                    ss_rep.pensionable_income,
                    report.gross_revenue,
                    false,
                );
                inps_var_adv_total = next_ss
                    .total_due
                    .mul_rate(Rate::from_percent(80))
                    .round_cents();
                if inps_var_adv_total.is_positive() {
                    let first = inps_var_adv_total
                        .mul_rate(Rate::from_percent(50))
                        .round_cents();
                    let second = inps_var_adv_total - first;
                    push_f24(
                        &mut map,
                        june_date,
                        F24Section::Inps,
                        code,
                        next_y,
                        "INPS Gestione Separata 1st advance (40%)",
                        first,
                    );
                    push_f24(
                        &mut map,
                        nov_date,
                        F24Section::Inps,
                        code,
                        next_y,
                        "INPS Gestione Separata 2nd advance (40%)",
                        second,
                    );
                }
            }
            _ => {}
        }
    }

    finalize_f24(map, inps_var_adv_total)
}

/// Builds the complete chronological **Modello F24** schedule for a corporate/partnership [`CorporateReport`]
/// (entity *IRES* `2003/2001/2002`, entity *IRAP* `3800/3812/3813`, and periodic/annual *IVA*).
#[must_use]
pub fn build_corporate_f24_schedule(
    report: &CorporateReport,
    vat: Option<&VatAnnualReport>,
) -> F24Schedule {
    let mut map: BTreeMap<(i32, u8, u8), Vec<F24LineItem>> = BTreeMap::new();
    let y = report.year;
    let next_y = y + 1;
    let june_day: u8 = if next_y <= 2016 { 16 } else { 30 };
    let june_date = (next_y, 6, june_day);
    let nov_date = (next_y, 11, 30);

    push_vat_and_stamp_duty_f24(&mut map, vat, y);

    // IRES (2003 Saldo, 2001 1st Adv, 2002 2nd/Single Adv)
    push_f24(
        &mut map,
        june_date,
        F24Section::Erario,
        "2003",
        y,
        "IRES corporate income tax balance (Saldo)",
        report.ires_payment_schedule.balance_due,
    );
    push_f24(
        &mut map,
        june_date,
        F24Section::Erario,
        "2001",
        next_y,
        "IRES 1st advance",
        report.ires_payment_schedule.first_advance_installment,
    );
    push_f24(
        &mut map,
        nov_date,
        F24Section::Erario,
        "2002",
        next_y,
        "IRES 2nd/single advance",
        report.ires_payment_schedule.second_advance_installment,
    );

    // IRAP (3800 Saldo, 3812 1st Adv, 3813 2nd/Single Adv)
    push_f24(
        &mut map,
        june_date,
        F24Section::Regioni,
        "3800",
        y,
        "IRAP regional production tax balance (Saldo)",
        report.irap_payment_schedule.balance_due,
    );
    push_f24(
        &mut map,
        june_date,
        F24Section::Regioni,
        "3812",
        next_y,
        "IRAP 1st advance",
        report.irap_payment_schedule.first_advance_installment,
    );
    push_f24(
        &mut map,
        nov_date,
        F24Section::Regioni,
        "3813",
        next_y,
        "IRAP 2nd/single advance",
        report.irap_payment_schedule.second_advance_installment,
    );

    finalize_f24(map, Money::ZERO)
}

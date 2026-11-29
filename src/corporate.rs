//! Corporate and partnership taxation engine:
//! - Corporations (`SRL`, `SPA`, Holdings, and *Art. 115/116* Transparent `SRL`)
//! - Commercial partnerships (`SNC`, `SAS` with *Art. 8 c. 2* limited-partner loss reallocation)
//! - Professional associations (*Studi Associati*, *Art. 5 c. 3 lett. c TUIR*)
//! - *IRES* (`24%`, 2025 *IRES Premiale* `20%` with virtual `24%` *acconto*, `34.50%` shell-company surtax)
//! - *Art. 84 TUIR* `80%` ordinary + `100%` startup tax loss carryovers
//! - *Art. 96 TUIR* `30%` fiscal *ROL* interest deductibility and 5-year FIFO carryover
//! - *IRAP* 2025/2026 sector rates (incl. `6.65%` bank & `7.90%` insurance 2026 hike), *Art. 11* labor &
//!   lump-sum deductions (`8k` corporations / `13k` partnerships), and dual *IRES* deduction
//! - *PEX* (`95%` corporate dividend & capital-gain exemption vs `100%` non-deductible *PEX* losses)
//! - Corporate director compensation (`35.03%` / `24.00%` *Gestione Separata*) & *Doppia Contribuzione INPS*
//! - *TUIR* partial cost deductibility (*variazioni in aumento* for vehicles, telephony, hospitality,
//!   representation progressive ceilings, `50 €` client gifts, and 2025/2026 traceability rules)

use std::collections::BTreeMap;

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::constants::{
    CostDeductibilityConstants, DirectorConstants, IrapConstants, IresConstants, IrpefBracket,
    IrpefCreditConstants, ShellAssetCoefficients, ShellCompanyConstants, SocialSecurityConstants,
    YearConstants,
};
use crate::engine::{
    apply_irpef_credit_rules, build_single_tax_schedule, compute_irpef, IrpefBreakdown,
    PaymentSchedule, TaxCredit,
};
use crate::error::{Result, TaxError};
use crate::money::{Money, Rate};
use crate::profile::{InpsDiscount, ProfileId, SocialSecurityFund, SocialSecuritySettings};
use crate::social_security::{compute_social_security, SocialSecurityBreakdown};

/// Legal and fiscal entity form modeled by a [`CorporateProfile`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CorporateEntityKind {
    /// Limited liability company (*Società a responsabilità limitata — S.r.l.*, opaque *IRES*).
    #[default]
    Srl,
    /// Joint-stock company (*Società per azioni — S.p.A.*, opaque *IRES*).
    Spa,
    /// *S.r.l.* opting for fiscal transparency (*Art. 115 / Art. 116 TUIR*): `0%` *IRES* at entity
    /// level, *IRAP* at entity level, income imputed pro-quota to shareholders, losses capped at
    /// each shareholder's accounting net-equity share.
    TransparentSrl,
    /// General commercial partnership (*Società in nome collettivo — S.n.c.*, *Art. 5 TUIR*).
    PartnershipSnc,
    /// Limited commercial partnership (*Società in accomandita semplice — S.a.s.*, *Art. 5 & Art. 8 c. 2 TUIR*).
    PartnershipSas,
    /// Professional association (*Studio Associato*, *Art. 5, c. 3, lett. c TUIR*).
    ProfessionalAssociation,
}

impl CorporateEntityKind {
    /// Returns `true` for capital companies (`Srl`, `Spa`, `TransparentSrl`).
    #[must_use]
    pub const fn is_corporation(self) -> bool {
        matches!(self, Self::Srl | Self::Spa | Self::TransparentSrl)
    }

    /// Returns `true` for opaque *IRES*-paying corporations (`Srl`, `Spa`).
    #[must_use]
    pub const fn is_opaque_ires(self) -> bool {
        matches!(self, Self::Srl | Self::Spa)
    }

    /// Returns `true` for fiscally transparent entities whose income passes through to owners.
    #[must_use]
    pub const fn is_transparent(self) -> bool {
        matches!(
            self,
            Self::TransparentSrl
                | Self::PartnershipSnc
                | Self::PartnershipSas
                | Self::ProfessionalAssociation
        )
    }
}

/// *IRAP* activity sector (*Art. 16 D.Lgs. 446/1997* & *L. 199/2025 art. 1 cc. 74–75*).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum IrapSector {
    /// Ordinary commercial, industrial, service, partnership, or *Studio Associato* (`3.90%`).
    #[default]
    OrdinaryCommercial,
    /// Public-works / service concessionaire other than motorways (`4.20%`).
    Concessionaire,
    /// Industrial / financial holding under *Art. 6, c. 9 D.Lgs. 446/1997* (`4.65%` in 2025 & 2026;
    /// base includes `100%` interest income minus `96%` interest expense; `0%` on dividends & *PEX*).
    IndustrialHolding,
    /// Bank or financial intermediary (`4.65%` in 2025 -> **`6.65%` in 2026** per *L. 199/2025*;
    /// exempt from the *Art. 96* `30%` *ROL* cap under *Art. 96, c. 12 TUIR*).
    BankOrFinancial,
    /// Insurance company (`5.90%` in 2025 -> **`7.90%` in 2026** per *L. 199/2025*).
    Insurance,
    /// Entity exempt from *IRAP* (`0.00%`, e.g. pure passive holding with zero organization).
    Exempt,
    /// Explicit custom baseline *IRAP* rate.
    Custom(Rate),
}

/// Policy governing the *INPS Artigiani / Commercianti* base of a working *S.r.l.* shareholder
/// (*socio lavoratore di S.r.l.*).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum InpsSrlBasePolicy {
    /// Administrative *INPS* rule (*Circ. INPS n. 102/2003*): *INPS IVS* is calculated on the
    /// shareholder's pro-quota share of the *S.r.l.*'s accrued fiscal *IRES* income, even if retained.
    #[default]
    InpsCircularPrassi,
    /// Supreme Court orientation (*Cass. Civ. Sez. Lav. n. 25377/2026*): *INPS IVS* above the
    /// statutory *minimale* is due only on dividends actually distributed to the working shareholder.
    CassazioneDistributedOnly,
}

/// Vehicle usage classification under *Art. 164 TUIR*.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum VehicleCategory {
    /// Generic corporate vehicle not assigned to an employee (`20%` deductible; `18,075.99 €` purchase cap;
    /// `3,615.20 €` annual pure-hire cap).
    #[default]
    UnassignedCorporate,
    /// Vehicle assigned in mixed use to an employee for the majority of the tax period (`70%` uncapped).
    EmployeeFringeBenefit,
    /// Vehicle used by a commercial agent or representative (`80%` deductible; `25,822.84 €` purchase cap;
    /// `5,164.57 €` annual pure-hire cap).
    CommercialAgent,
    /// Exclusively instrumental vehicle (e.g. taxi, NCC, rental fleet, driving school: `100%` uncapped).
    InstrumentalExclusive,
}

/// Accounting expense item subject to *TUIR* partial deductibility rules (*variazioni in aumento*).
///
/// Pass these items in [`CorporateInput::partially_deductible_costs`] **instead of** including them
/// in [`CorporateInput::deductible_operating_costs`]: the engine automatically deducts `100%` of
/// the accounting cost for civil P&L and *IRAP* (`A - B`), deducts only the *TUIR*-permitted share
/// for *IRES* / partnership income, and records the exact upward fiscal adjustment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BusinessCostItem {
    /// Owned company vehicle (*Art. 164 TUIR*): purchase depreciation + running/fuel expenses.
    OwnedVehicle {
        /// Statutory vehicle category.
        category: VehicleCategory,
        /// Historical vehicle purchase cost.
        purchase_cost: Money,
        /// Annual accounting/ministerial depreciation rate (e.g. `25%`, or `12.5%` first year).
        depreciation_rate: Rate,
        /// Annual fuel, maintenance, insurance, and tyre expenses.
        running_costs: Money,
        /// Whether fuel/running payments used traceable instruments (*Art. 164, c. 1-bis*).
        fuel_traceable: bool,
    },

    /// Operating rental / long-term hire vehicle (*noleggio a lungo termine*, *Art. 164, c. 1, lett. b*).
    RentedVehicle {
        /// Statutory vehicle category.
        category: VehicleCategory,
        /// Pure vehicle hire quota (*quota pura noleggio*, subject to the prorated annual hire cap).
        pure_hire_cost: Money,
        /// Separately itemized maintenance/insurance service quota (uncapped, subject only to category `%`).
        service_cost: Money,
        /// Active rental days in the year (`1..=365`, prorates the statutory annual hire cap).
        contract_days: u16,
        /// Whether payments used traceable instruments.
        traceable: bool,
    },

    /// Financial-lease vehicle (*locazione finanziaria*, *Art. 164 TUIR*).
    LeasedVehicle {
        /// Statutory vehicle category.
        category: VehicleCategory,
        /// Annual principal lease quota (*quota capitale canoni leasing*).
        annual_lease_principal: Money,
        /// Grantor's historical purchase cost of the vehicle.
        grantor_vehicle_cost: Money,
        /// Annual running costs (fuel, maintenance, insurance).
        running_costs: Money,
        /// Whether payments used traceable instruments.
        traceable: bool,
    },

    /// Landline, mobile, fiber, and smartphone expenses (`80%` deductible, *Art. 102, c. 9 TUIR*).
    Telephony {
        /// Accounting telephony expense.
        amount: Money,
    },

    /// Non-representation hotel and restaurant expenses (`75%` deductible, *Art. 109, c. 5 TUIR*;
    /// `0%` if incurred in Italy and paid in cash per *L. 207/2024 art. 1 c. 81* & *D.L. 84/2025*).
    Hospitality {
        /// Accounting hotel/restaurant expense.
        amount: Money,
        /// `true` if incurred outside Italy (*D.L. 84/2025* exempts foreign hospitality from cash bar).
        incurred_abroad: bool,
        /// `true` if paid via traceable electronic/banking means.
        traceable: bool,
    },

    /// Representation / PR / client entertainment expense (*Art. 108, c. 2 TUIR* & *D.M. 19/11/2008*).
    ///
    /// Paid in cash (`traceable == false`) -> `0%` deductible in 2025 & 2026 (*L. 207/2024*).
    /// When `is_hospitality == true`, undergoes the statutory double filter (`75%` first, then
    /// tested against the progressive `1.5% / 0.6% / 0.4%` revenue ceiling per *Circ. AdE 34/E/2009*).
    RepresentationExpense {
        /// Accounting representation expense.
        amount: Money,
        /// Whether this representation expense consists of meals or hotel lodging (`75%` pre-cut).
        is_hospitality: bool,
        /// Whether paid via traceable means (mandatory since Jan 1, 2025).
        traceable: bool,
    },

    /// Client gift (*omaggio*, *Art. 108, c. 2 TUIR*).
    ///
    /// Traceable gifts with `unit_value <= 50.00 €` are `100%` deductible outside the representation
    /// ceiling in commercial companies; gifts with `unit_value > 50.00 €` enter the representation pool;
    /// untraceable cash gifts are `0%` deductible.
    ClientGift {
        /// Total accounting expenditure on this gift batch.
        total_amount: Money,
        /// Per-unit gift value (VAT-inclusive to the recipient).
        unit_value: Money,
        /// Whether paid via traceable means (mandatory since Jan 1, 2025).
        traceable: bool,
    },
}

/// Asset bucket for the shell-company (*Società di Comodo*) operativity test
/// (*L. 724/1994 art. 30* as reformed by *D.Lgs. 192/2024 art. 20*).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShellAssetCategory {
    /// Shares, participations, financial instruments, and financial receivables (`1.00%` rev / `0.75%` inc).
    FinancialParticipations,
    /// Ordinary real estate and building rights (`3.00%` rev / `2.38%` inc).
    OrdinaryRealEstate,
    /// Cadastral `A/10` office buildings (`2.50%` rev / `2.00%` inc).
    OfficeA10RealEstate,
    /// Residential property bought or revalued in the current or prior two years (`2.00%` rev / `1.50%` inc).
    RecentResidentialRealEstate,
    /// Real estate in municipalities with `< 1,000` inhabitants (`0.50%` rev / `0.45%` inc).
    SmallMunicipalityRealEstate,
    /// Non-instrumental ships and pleasure craft (`6.00%` rev / `4.75%` inc).
    Ships,
    /// Other fixed tangible and intangible assets (`15.00%` rev / `12.00%` inc).
    OtherFixedAssets,
}

impl ShellAssetCategory {
    const fn coefficients(self, constants: &ShellCompanyConstants) -> ShellAssetCoefficients {
        match self {
            Self::FinancialParticipations => constants.financial_participations,
            Self::OrdinaryRealEstate => constants.ordinary_real_estate,
            Self::OfficeA10RealEstate => constants.office_a10_real_estate,
            Self::RecentResidentialRealEstate => constants.recent_residential_real_estate,
            Self::SmallMunicipalityRealEstate => constants.small_municipality_real_estate,
            Self::Ships => constants.ships,
            Self::OtherFixedAssets => constants.other_fixed_assets,
        }
    }
}

/// Single asset group entry for the shell-company (*Società di Comodo*) calculation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShellAsset {
    /// Statutory asset category.
    pub category: ShellAssetCategory,
    /// 3-year average fiscal cost (`Y, Y-1, Y-2`) used for presumed revenues.
    pub three_year_avg_cost: Money,
    /// Current-year fiscal cost (`Y`) used for minimum presumed income.
    pub current_year_cost: Money,
}

/// Inputs for the shell-company (*Società di Comodo*, *L. 724/1994 art. 30*) operativity test.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ShellCompanyInput {
    /// Asset buckets held by the company.
    pub assets: Vec<ShellAsset>,
    /// 3-year average actual characteristic & financial revenues (`Y, Y-1, Y-2`).
    pub three_year_avg_actual_revenues: Money,
    /// Statutory cause of exclusion/disapplication (e.g. Year 1 of incorporation, high ISA score).
    pub exempt_cause: bool,
}

/// Statutory eligibility inputs for the 2025 reduced `20%` *IRES Premiale*
/// (*L. 207/2024 art. 1, cc. 436–444* & *D.M. MEF 8 agosto 2025*).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct IresPremialeCompliance {
    /// Net accounting profit of fiscal year 2023 (`24%` CAPEX prong).
    pub profit_2023: Money,
    /// Net accounting profit of fiscal year 2024 (must be `> 0.00 €`).
    pub profit_2024: Money,
    /// Portion of `profit_2024` set aside to an undistributable equity reserve (must be `>= 80%`).
    pub reserved_profit_2024: Money,
    /// Qualifying new Transition 4.0 / 5.0 CAPEX invested (must be `>= max(30% * reserve, 24% * profit_2023, 20,000 €)`).
    pub qualifying_capex_4_0_5_0: Money,
    /// 3-year average workforce in *ULA* across 2022–2024.
    pub avg_ula_2022_2024: u32,
    /// Workforce in *ULA* in 2025 (must be `>= avg_ula_2022_2024`).
    pub ula_2025: u32,
    /// Average permanent headcount in 2024.
    pub permanent_employees_2024: u32,
    /// Net new permanent hires in 2025 (must be `>= max(ceil(1% * permanent_employees_2024), 1)`).
    pub new_permanent_hires_2025: u32,
    /// Whether the company used *Cassa Integrazione Guadagni* (*CIG*) in 2024 or 2025 (must be `false`).
    pub used_cig: bool,
}

impl IresPremialeCompliance {
    /// Returns the minimum qualifying Transition 4.0 / 5.0 CAPEX required under *cc. 436–437*.
    #[must_use]
    pub fn minimum_required_capex(&self, constants: &IresConstants) -> Money {
        let from_reserve = self
            .reserved_profit_2024
            .max_amount(Money::ZERO)
            .mul_rate(constants.premiale_min_capex_of_reserve_share)
            .round_cents();
        let from_2023 = self
            .profit_2023
            .max_amount(Money::ZERO)
            .mul_rate(constants.premiale_min_capex_of_2023_profit_share)
            .round_cents();
        from_reserve
            .max_amount(from_2023)
            .max_amount(constants.premiale_min_capex_floor)
    }

    /// Evaluates all cumulative statutory conditions for the 2025 `20%` *IRES Premiale*.
    #[must_use]
    pub fn is_eligible(&self, constants: &IresConstants) -> bool {
        if !self.profit_2024.is_positive() || self.used_cig {
            return false;
        }
        let min_reserve = self
            .profit_2024
            .mul_rate(constants.premiale_min_profit_reserve_share)
            .round_cents();
        if self.reserved_profit_2024 < min_reserve {
            return false;
        }
        if self.qualifying_capex_4_0_5_0 < self.minimum_required_capex(constants) {
            return false;
        }
        if self.ula_2025 < self.avg_ula_2022_2024 {
            return false;
        }
        let min_hires = self.permanent_employees_2024.div_ceil(100).max(1);
        self.new_permanent_hires_2025 >= min_hires
    }
}

/// Corporate director compensation (*compenso amministratore*, *Art. 50, c. 1, lett. c-bis* & *Art. 95, c. 5 TUIR*).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectorCompensation {
    /// Gross annual compensation paid within the *cassa allargata* deadline (January 12 of `Y + 1`).
    pub gross_fee: Money,
    /// `true` if invoiced under a professional *Albo* *Partita IVA* (`100%` deductible for both *IRES* and *IRAP*,
    /// zero *co.co.co.* *Gestione Separata* split on the company).
    pub invoiced_via_professional_vat: bool,
    /// `true` if the director has other mandatory social-security coverage or is a pensioner
    /// (`24.00%` *Gestione Separata* instead of `35.03%`).
    pub other_mandatory_coverage: bool,
    /// Active mandate days (`1..=365`) for the director's personal *Art. 13* tax credit.
    pub work_days: u16,
    /// Optional index into [`CorporateProfile::shareholders`]; if that shareholder is a
    /// [`ShareholderRole::WorkingShareholder`], `other_mandatory_coverage` (`24.00%`) is enabled automatically.
    pub linked_shareholder_index: Option<usize>,
}

impl DirectorCompensation {
    /// Uncovered *co.co.co.* director (`35.03%` *Gestione Separata*: `2/3` company, `1/3` director).
    #[must_use]
    pub const fn uncovered(gross_fee: Money) -> Self {
        Self {
            gross_fee,
            invoiced_via_professional_vat: false,
            other_mandatory_coverage: false,
            work_days: 365,
            linked_shareholder_index: None,
        }
    }

    /// Director already covered by another mandatory scheme or pension (`24.00%` *Gestione Separata*).
    #[must_use]
    pub const fn covered(gross_fee: Money) -> Self {
        Self {
            gross_fee,
            invoiced_via_professional_vat: false,
            other_mandatory_coverage: true,
            work_days: 365,
            linked_shareholder_index: None,
        }
    }

    /// Director who is also a working *S.r.l.* shareholder (*Doppia Contribuzione*: `24.00%` *Gestione Separata*
    /// on the director fee + *INPS Artigiani / Commercianti* on the shareholder role, with independent caps).
    #[must_use]
    pub const fn working_shareholder(gross_fee: Money, shareholder_index: usize) -> Self {
        Self {
            gross_fee,
            invoiced_via_professional_vat: false,
            other_mandatory_coverage: true,
            work_days: 365,
            linked_shareholder_index: Some(shareholder_index),
        }
    }

    /// Director billing via an ordinistic professional *Partita IVA* (`100%` deductible from *IRES* & *IRAP*).
    #[must_use]
    pub const fn professional_vat_invoice(gross_fee: Money) -> Self {
        Self {
            gross_fee,
            invoiced_via_professional_vat: true,
            other_mandatory_coverage: false,
            work_days: 365,
            linked_shareholder_index: None,
        }
    }
}

/// Role and social-security / liability status of a corporate shareholder or partnership member.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShareholderRole {
    /// Non-working individual capital investor (`26%` final dividend withholding in `Srl`/`Spa`;
    /// progressive *IRPEF* in `TransparentSrl`, `0 €` *INPS*).
    IndividualInvestor,
    /// Working *S.r.l.* shareholder (*socio lavoratore*) enrolled in *INPS Artigiani* or *INPS Commercianti*.
    WorkingShareholder {
        /// Enrolled *INPS IVS* scheme (`InpsArtisans` or `InpsMerchants`).
        fund: SocialSecurityFund,
        /// Optional *INPS IVS* reduction (`SeniorOver65FiftyPercent` or `FirstEnrollment2025FiftyPercent`).
        inps_discount: InpsDiscount,
        /// Pre-1996 seniority flag.
        pre_1996_seniority: bool,
    },
    /// Corporate / holding company shareholder (*Art. 89, c. 2 TUIR*: `95%` dividend exclusion = `1.20%`
    /// effective *IRES* when `pex_eligible == true`, or `24%` *IRES* otherwise).
    CorporateHolding {
        /// Whether the participation satisfies domestic / white-list *Art. 89* conditions (`95%` exempt).
        pex_eligible: bool,
    },
    /// Unlimited-liability commercial partner (*socio di S.n.c.* or *socio accomandatario di S.a.s.*).
    GeneralPartner {
        /// Enrolled *INPS IVS* scheme (`InpsArtisans` or `InpsMerchants`).
        fund: SocialSecurityFund,
        /// Optional *INPS IVS* reduction.
        inps_discount: InpsDiscount,
        /// Pre-1996 seniority flag.
        pre_1996_seniority: bool,
    },
    /// Limited-liability non-working *S.a.s.* partner (*socio accomandante*, *Art. 8, c. 2 TUIR*):
    /// `0 €` *INPS*, fiscal loss deduction capped at `capital_share` with any excess reallocated to
    /// [`ShareholderRole::GeneralPartner`]s (*AdE Ris. 152/E/2001*).
    LimitedPartner {
        /// Subscribed capital share (*quota di capitale sociale*).
        capital_share: Money,
    },
    /// Professional associate in a *Studio Associato* (*Art. 5, c. 3, lett. c TUIR*).
    ProfessionalAssociate {
        /// Enrolled professional *Cassa* or `InpsSeparate`.
        fund: SocialSecurityFund,
    },
}

/// Shareholder, partner, or associate entry in [`CorporateProfile::shareholders`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shareholder {
    /// Display name or identifier (synthetic label).
    pub name: String,
    /// Profit / ownership participation share (e.g. `Rate::from_percent(50)`).
    pub profit_share: Rate,
    /// Legal, fiscal, and social-security role.
    pub role: ShareholderRole,
    /// Optional share of accounting net equity (*patrimonio netto*) capping *Art. 116* transparent *SRL* losses.
    pub net_equity_share: Option<Money>,
    /// Mandatory social-security contributions paid personally by the partner/associate during the year.
    pub deducted_contributions: Money,
    /// Other positive *Quadro RG/RF/RH* business income of the partner (offsettable at `80%` by *Art. 8 c. 3* losses).
    pub other_business_income: Money,
    /// Other non-business *IRPEF* income (e.g. employment *Quadro RC*: offsettable by *Studio Associato*
    /// *Art. 8 c. 1* losses, but **not** by commercial *SNC/SAS* *Art. 8 c. 3* losses).
    pub other_overall_income: Money,
    /// Personal *IRPEF* tax credits (*detrazioni*).
    pub tax_credits: Vec<TaxCredit>,
}

impl Shareholder {
    /// Non-working individual shareholder (`26%` dividend tax in `Srl`/`Spa`).
    #[must_use]
    pub fn individual(name: impl Into<String>, profit_share: Rate) -> Self {
        Self {
            name: name.into(),
            profit_share,
            role: ShareholderRole::IndividualInvestor,
            net_equity_share: None,
            deducted_contributions: Money::ZERO,
            other_business_income: Money::ZERO,
            other_overall_income: Money::ZERO,
            tax_credits: Vec::new(),
        }
    }

    /// Working *S.r.l.* shareholder enrolled in *INPS Artigiani* or *INPS Commercianti*.
    #[must_use]
    pub fn working(name: impl Into<String>, profit_share: Rate, fund: SocialSecurityFund) -> Self {
        Self {
            name: name.into(),
            profit_share,
            role: ShareholderRole::WorkingShareholder {
                fund,
                inps_discount: InpsDiscount::None,
                pre_1996_seniority: false,
            },
            net_equity_share: None,
            deducted_contributions: Money::ZERO,
            other_business_income: Money::ZERO,
            other_overall_income: Money::ZERO,
            tax_credits: Vec::new(),
        }
    }

    /// Qualifying corporate holding shareholder (`95%` dividend exclusion = `1.20%` effective *IRES*).
    #[must_use]
    pub fn holding_pex(name: impl Into<String>, profit_share: Rate) -> Self {
        Self {
            name: name.into(),
            profit_share,
            role: ShareholderRole::CorporateHolding { pex_eligible: true },
            net_equity_share: None,
            deducted_contributions: Money::ZERO,
            other_business_income: Money::ZERO,
            other_overall_income: Money::ZERO,
            tax_credits: Vec::new(),
        }
    }

    /// Unlimited-liability partner (*SNC* partner or *SAS socio accomandatario*).
    #[must_use]
    pub fn general_partner(
        name: impl Into<String>,
        profit_share: Rate,
        fund: SocialSecurityFund,
    ) -> Self {
        Self {
            name: name.into(),
            profit_share,
            role: ShareholderRole::GeneralPartner {
                fund,
                inps_discount: InpsDiscount::None,
                pre_1996_seniority: false,
            },
            net_equity_share: None,
            deducted_contributions: Money::ZERO,
            other_business_income: Money::ZERO,
            other_overall_income: Money::ZERO,
            tax_credits: Vec::new(),
        }
    }

    /// Limited-liability *SAS* partner (*socio accomandante*) with subscribed `capital_share`.
    #[must_use]
    pub fn limited_partner(
        name: impl Into<String>,
        profit_share: Rate,
        capital_share: Money,
    ) -> Self {
        Self {
            name: name.into(),
            profit_share,
            role: ShareholderRole::LimitedPartner { capital_share },
            net_equity_share: None,
            deducted_contributions: Money::ZERO,
            other_business_income: Money::ZERO,
            other_overall_income: Money::ZERO,
            tax_credits: Vec::new(),
        }
    }

    /// Professional associate in a *Studio Associato* enrolled in `fund`.
    #[must_use]
    pub fn professional_associate(
        name: impl Into<String>,
        profit_share: Rate,
        fund: SocialSecurityFund,
    ) -> Self {
        Self {
            name: name.into(),
            profit_share,
            role: ShareholderRole::ProfessionalAssociate { fund },
            net_equity_share: None,
            deducted_contributions: Money::ZERO,
            other_business_income: Money::ZERO,
            other_overall_income: Money::ZERO,
            tax_credits: Vec::new(),
        }
    }

    /// Sets the shareholder's pro-quota accounting net equity (*Art. 116* loss ceiling).
    #[must_use]
    pub const fn with_net_equity_share(mut self, equity: Money) -> Self {
        self.net_equity_share = Some(equity);
        self
    }

    /// Sets mandatory social-security contributions paid personally during the year.
    #[must_use]
    pub const fn with_deducted_contributions(mut self, amount: Money) -> Self {
        self.deducted_contributions = amount;
        self
    }

    /// Sets additional positive *Quadro RG/RF/RH* business income held by the partner.
    #[must_use]
    pub const fn with_other_business_income(mut self, amount: Money) -> Self {
        self.other_business_income = amount;
        self
    }

    /// Sets additional non-business *IRPEF* income (e.g. *Quadro RC* employment income).
    #[must_use]
    pub const fn with_other_overall_income(mut self, amount: Money) -> Self {
        self.other_overall_income = amount;
        self
    }

    /// Sets personal *IRPEF* tax credits.
    #[must_use]
    pub fn with_tax_credits(mut self, credits: Vec<TaxCredit>) -> Self {
        self.tax_credits = credits;
        self
    }
}

/// 5-year carry-forward entry for unused `30%` fiscal *ROL* capacity (*Art. 96, c. 2 TUIR*).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RolCarryover {
    /// Tax year in which the excess `30%` *ROL* originated.
    pub origin_year: i32,
    /// Remaining unused `30%` *ROL* capacity.
    pub residual: Money,
    /// Final tax year in which this *ROL* slice may be used (`origin_year + 5`).
    pub expiry_year: i32,
}

impl RolCarryover {
    /// Returns `true` if this *ROL* slice is still within its 5-year carryover window in `year`.
    #[must_use]
    pub fn is_usable_in(self, year: i32) -> bool {
        self.expiry_year >= year && self.residual.is_positive()
    }
}

/// Multi-year corporate fiscal ledger (*Cassetto Fiscale Societario*):
/// - *Art. 84, c. 1* `80%`-capped ordinary *IRES* losses (unlimited duration)
/// - *Art. 84, c. 2* `100%`-uncapped startup *IRES* losses (unlimited duration)
/// - *Art. 8, c. 3* per-partner carried-forward commercial & startup losses (unlimited duration)
/// - *Art. 96, cc. 5–6* carried-forward excess passive/active interest (unlimited duration)
/// - *Art. 96, c. 2* 5-year FIFO `30%` *ROL* carryover buckets
/// - Recorded *IRES* and *IRAP* advance payments per year
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CorporateLedger {
    /// Optional owner [`ProfileId`] preventing cross-company ledger reuse.
    pub owner_id: Option<ProfileId>,
    /// Ordinary *IRES* tax losses usable up to `80%` of taxable income (*Art. 84, c. 1 TUIR*, no expiry).
    pub ordinary_ires_losses: Money,
    /// Startup *IRES* tax losses from the first 3 tax periods usable up to `100%` (*Art. 84, c. 2 TUIR*, no expiry).
    pub startup_ires_losses: Money,
    /// Per-partner carried-forward commercial business losses (*Art. 8, c. 3 TUIR* as reformed by
    /// *L. 145/2018 art. 1, cc. 23–26*: usable up to `80%` of subsequent business income in `2018..=2026`,
    /// `100%` in `2016..=2017`, unlimited duration).
    #[serde(default)]
    pub partner_ordinary_losses: BTreeMap<String, Money>,
    /// Per-partner carried-forward startup business losses from the first 3 tax periods
    /// (*Art. 8, c. 3 & Art. 84, c. 2 TUIR*: usable up to `100%` of subsequent business income, no expiry).
    #[serde(default)]
    pub partner_startup_losses: BTreeMap<String, Money>,
    /// Non-deducted interest expense carried forward indefinitely (*Art. 96, c. 5 TUIR*).
    pub excess_interest_expense: Money,
    /// Unused surplus interest income carried forward indefinitely (*Art. 96, c. 6 TUIR*).
    pub excess_interest_income: Money,
    /// 5-year FIFO `30%` *ROL* carryover buckets (*Art. 96, c. 2 TUIR*).
    pub rol_carryovers: Vec<RolCarryover>,
    /// Confirmed *IRES* advance payments **actually remitted** via F24 by tax year
    /// (*Modello Redditi SC Quadro RN rigo RN22*; never auto-populated with unpaid forecasts).
    pub ires_advances_paid: BTreeMap<i32, Money>,
    /// Confirmed *IRAP* advance payments **actually remitted** via F24 by tax year
    /// (*Modello IRAP Quadro IR*; never auto-populated with unpaid forecasts).
    pub irap_advances_paid: BTreeMap<i32, Money>,
    /// Forecast next-year *IRES* advances (*acconti dovuti*) computed when closing `year - 1`.
    #[serde(default)]
    pub scheduled_ires_advances: BTreeMap<i32, Money>,
    /// Forecast next-year *IRAP* advances (*acconti dovuti*) computed when closing `year - 1`.
    #[serde(default)]
    pub scheduled_irap_advances: BTreeMap<i32, Money>,
}

impl CorporateLedger {
    /// Creates an empty corporate ledger bound to `owner_id`.
    #[must_use]
    pub fn for_owner(owner_id: ProfileId) -> Self {
        Self {
            owner_id: Some(owner_id),
            ..Default::default()
        }
    }

    /// Promotes any forecast *IRES* and *IRAP* advances in `scheduled_*_advances` for `year`
    /// into confirmed `ires_advances_paid` and `irap_advances_paid`.
    pub fn confirm_scheduled_advances_paid(&mut self, year: i32) {
        if let Some(&ires_adv) = self.scheduled_ires_advances.get(&year) {
            let clean = ires_adv.max_amount(Money::ZERO);
            if clean.is_positive() {
                self.ires_advances_paid.insert(year, clean);
            } else {
                self.ires_advances_paid.remove(&year);
            }
        }
        if let Some(&irap_adv) = self.scheduled_irap_advances.get(&year) {
            let clean = irap_adv.max_amount(Money::ZERO);
            if clean.is_positive() {
                self.irap_advances_paid.insert(year, clean);
            } else {
                self.irap_advances_paid.remove(&year);
            }
        }
    }

    /// Verifies that this ledger may be accessed by `expected_owner`.
    ///
    /// # Errors
    ///
    /// Returns [`crate::error::TaxError::UnauthorizedProfile`] on owner mismatch.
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

    /// Sums all `30%` *ROL* carryover slices usable in `year`.
    #[must_use]
    pub fn available_rol(&self, year: i32) -> Money {
        self.rol_carryovers
            .iter()
            .copied()
            .filter(|r| r.is_usable_in(year))
            .map(|r| r.residual)
            .sum()
    }

    /// Returns total carried-forward commercial + startup losses (*Art. 8, c. 3 TUIR*) available for `partner_name`.
    #[must_use]
    pub fn available_partner_losses(&self, partner_name: &str) -> Money {
        let ord = self
            .partner_ordinary_losses
            .get(partner_name)
            .copied()
            .unwrap_or(Money::ZERO)
            .max_amount(Money::ZERO);
        let start = self
            .partner_startup_losses
            .get(partner_name)
            .copied()
            .unwrap_or(Money::ZERO)
            .max_amount(Money::ZERO);
        ord + start
    }
}

/// Core corporate or partnership tax configuration.
///
/// Build a `CorporateProfile` once using its fluent constructors (`srl`, `spa`, `holding_srl`,
/// `transparent_srl`, `partnership_snc`, `partnership_sas`, `professional_association`), then
/// call [`CorporateProfile::calculate_revenue`] or [`CorporateProfile::calculate`] to obtain a
/// complete [`CorporateReport`].
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CorporateProfile {
    /// Optional validated owner identifier for multi-tenant ledger isolation.
    pub owner_id: Option<ProfileId>,
    /// Legal and tax entity form.
    pub entity_kind: CorporateEntityKind,
    /// *IRAP* sector classification.
    pub irap_sector: IrapSector,
    /// Regional *IRAP* variation in signed basis points (e.g. `+92` for `+0.92%`, `-50` for `-0.50%`).
    pub regional_irap_delta_bps: i32,
    /// Whether the entity is subject to *ISA* (*Indici Sintetici di Affidabilità*: `50%/50%` advances
    /// instead of `40%/60%`).
    pub isa_subject: bool,
    /// Optional calendar year of incorporation (determines the first 3 startup periods for `100%` *Art. 84 c. 2* losses).
    pub incorporation_year: Option<i32>,
    /// Whether an incorporated startup represents a genuinely new productive activity (*Art. 84, c. 2 TUIR*).
    pub new_productive_activity: bool,
    /// Requests the 2025 `20%` *IRES Premiale* (subject to `year == 2025`, non-shell status, and any
    /// [`CorporateInput::ires_premiale_check`] verification).
    pub ires_premiale_requested: bool,
    /// Policy governing *INPS IVS* on working *S.r.l.* shareholders (`InpsCircularPrassi` vs `CassazioneDistributedOnly`).
    pub inps_srl_base_policy: InpsSrlBasePolicy,
    /// Default fraction of post-tax corporate net profit distributed as dividends (`0%`..=`100%`).
    pub profit_distribution_rate: Rate,
    /// Whether a commercial partnership (`S.n.c.` / `S.a.s.`) opted into civil balance-sheet *IRAP*
    /// determination under *Art. 5-bis, c. 2, D.Lgs. 446/1997* instead of the natural *TUIR* fiscal-value
    /// regime under *Art. 5-bis, c. 1, D.Lgs. 446/1997* (`false` by default).
    #[serde(default)]
    pub partnership_irap_art5_option: bool,
    /// Shareholders, partners, or professional associates.
    pub shareholders: Vec<Shareholder>,
}

impl CorporateProfile {
    const fn with_kind_and_sector(
        entity_kind: CorporateEntityKind,
        irap_sector: IrapSector,
    ) -> Self {
        Self {
            owner_id: None,
            entity_kind,
            irap_sector,
            regional_irap_delta_bps: 0,
            isa_subject: false,
            incorporation_year: None,
            new_productive_activity: true,
            ires_premiale_requested: false,
            inps_srl_base_policy: InpsSrlBasePolicy::InpsCircularPrassi,
            profit_distribution_rate: Rate::ZERO,
            partnership_irap_art5_option: false,
            shareholders: Vec::new(),
        }
    }

    /// Standard opaque *S.r.l.* (`24%` *IRES*, `3.90%` *IRAP*).
    #[must_use]
    pub const fn srl() -> Self {
        Self::with_kind_and_sector(CorporateEntityKind::Srl, IrapSector::OrdinaryCommercial)
    }

    /// Standard opaque *S.p.A.* (`24%` *IRES*, `3.90%` *IRAP*).
    #[must_use]
    pub const fn spa() -> Self {
        Self::with_kind_and_sector(CorporateEntityKind::Spa, IrapSector::OrdinaryCommercial)
    }

    /// Holding *S.r.l.* configured under [`IrapSector::IndustrialHolding`] (`4.65%` *Art. 6 c. 9* *IRAP*
    /// on financial margin; `0%` *IRAP* & `95%` *IRES* exemption on qualifying dividends and *PEX* gains;
    /// switch to `.irap_sector(IrapSector::Exempt)` for a pure passive holding).
    #[must_use]
    pub const fn holding_srl() -> Self {
        Self::with_kind_and_sector(CorporateEntityKind::Srl, IrapSector::IndustrialHolding)
    }

    /// Fiscally transparent *S.r.l.* (*Art. 115 / Art. 116 TUIR*: `0%` entity *IRES*, `3.90%` entity *IRAP*).
    #[must_use]
    pub const fn transparent_srl() -> Self {
        Self::with_kind_and_sector(
            CorporateEntityKind::TransparentSrl,
            IrapSector::OrdinaryCommercial,
        )
    }

    /// General commercial partnership (*Società in nome collettivo — S.n.c.*, *Art. 5 TUIR*).
    #[must_use]
    pub const fn partnership_snc() -> Self {
        Self::with_kind_and_sector(
            CorporateEntityKind::PartnershipSnc,
            IrapSector::OrdinaryCommercial,
        )
    }

    /// Limited commercial partnership (*Società in accomandita semplice — S.a.s.*, *Art. 5 & Art. 8 c. 2 TUIR*).
    #[must_use]
    pub const fn partnership_sas() -> Self {
        Self::with_kind_and_sector(
            CorporateEntityKind::PartnershipSas,
            IrapSector::OrdinaryCommercial,
        )
    }

    /// Professional partnership (*Studio Associato*, *Art. 5, c. 3, lett. c TUIR*).
    #[must_use]
    pub const fn professional_association() -> Self {
        Self::with_kind_and_sector(
            CorporateEntityKind::ProfessionalAssociation,
            IrapSector::OrdinaryCommercial,
        )
    }

    /// Attaches a validated [`ProfileId`] owner for ledger isolation checks.
    #[must_use]
    pub fn with_owner(mut self, owner_id: ProfileId) -> Self {
        self.owner_id = Some(owner_id);
        self
    }

    /// Sets the *IRAP* sector (`OrdinaryCommercial`, `IndustrialHolding`, `BankOrFinancial`, `Insurance`, `Exempt`, etc.).
    #[must_use]
    pub const fn irap_sector(mut self, sector: IrapSector) -> Self {
        self.irap_sector = sector;
        self
    }

    /// Sets a regional *IRAP* rate variation in signed basis points (e.g. `+92` for `+0.92%`).
    #[must_use]
    pub const fn regional_irap_variation_bps(mut self, delta_bps: i32) -> Self {
        self.regional_irap_delta_bps = delta_bps;
        self
    }

    /// Marks the entity as subject to *ISA* (`50%/50%` June/November advance split).
    #[must_use]
    pub const fn isa_subject(mut self, enabled: bool) -> Self {
        self.isa_subject = enabled;
        self
    }

    /// Sets the calendar year of incorporation (enables `100%` uncapped *Art. 84 c. 2* startup losses in the first 3 periods).
    #[must_use]
    pub const fn incorporation_year(mut self, year: i32) -> Self {
        self.incorporation_year = Some(year);
        self
    }

    /// Sets whether the incorporated company exercises a genuinely new productive activity (*Art. 84, c. 2 TUIR*).
    #[must_use]
    pub const fn new_productive_activity(mut self, enabled: bool) -> Self {
        self.new_productive_activity = enabled;
        self
    }

    /// Enables or disables the 2025 `20%` *IRES Premiale* election (*L. 207/2024 art. 1 cc. 436–444*).
    #[must_use]
    pub const fn ires_premiale_2025(mut self, enabled: bool) -> Self {
        self.ires_premiale_requested = enabled;
        self
    }

    /// Selects the *INPS IVS* policy for working *S.r.l.* shareholders (`InpsCircularPrassi` vs `CassazioneDistributedOnly`).
    #[must_use]
    pub const fn inps_srl_base_policy(mut self, policy: InpsSrlBasePolicy) -> Self {
        self.inps_srl_base_policy = policy;
        self
    }

    /// Sets the default fraction of post-tax corporate net profit distributed as dividends (`0%`..=`100%`).
    #[must_use]
    pub const fn profit_distribution_rate(mut self, rate: Rate) -> Self {
        self.profit_distribution_rate = rate;
        self
    }

    /// Enables or disables the *Art. 5-bis, c. 2, D.Lgs. 446/1997* option for commercial partnerships
    /// (`S.n.c.` / `S.a.s.`) to determine their *IRAP* base from civil balance-sheet *Art. 5* values
    /// rather than natural *TUIR* fiscal cost deductibility (*Art. 5-bis, c. 1*).
    #[must_use]
    pub const fn partnership_irap_art5_option(mut self, enabled: bool) -> Self {
        self.partnership_irap_art5_option = enabled;
        self
    }

    /// Replaces the shareholder / partner roster.
    #[must_use]
    pub fn shareholders(mut self, shareholders: Vec<Shareholder>) -> Self {
        self.shareholders = shareholders;
        self
    }

    /// Appends a single [`Shareholder`] / partner to the roster.
    #[must_use]
    pub fn add_shareholder(mut self, shareholder: Shareholder) -> Self {
        self.shareholders.push(shareholder);
        self
    }

    /// Quickest calculation entry point: computes all corporate, *IRAP*, and shareholder taxes
    /// for `year` from characteristic `revenue` alone.
    ///
    /// # Errors
    ///
    /// Returns [`crate::error::TaxError::UnsupportedYear`] if `year` is not `2025` or `2026`.
    pub fn calculate_revenue(&self, year: i32, revenue: Money) -> Result<CorporateReport> {
        let input = CorporateInput::from_revenue(revenue);
        self.calculate(year, &input)
    }

    /// Computes a full [`CorporateReport`] for `year` using built-in statutory constants and `input`.
    ///
    /// # Errors
    ///
    /// Returns [`crate::error::TaxError::UnsupportedYear`] if `year` has no built-in constants, or
    /// [`crate::error::TaxError::UnauthorizedProfile`] if `input.ledger` belongs to another [`ProfileId`].
    pub fn calculate(&self, year: i32, input: &CorporateInput) -> Result<CorporateReport> {
        let constants = YearConstants::for_year(year)?;
        self.calculate_with_constants(&constants, input)
    }

    /// Computes a full [`CorporateReport`] using explicit [`YearConstants`].
    ///
    /// # Errors
    ///
    /// Returns [`crate::error::TaxError::UnauthorizedProfile`] if `input.ledger` belongs to another [`ProfileId`].
    pub fn calculate_with_constants(
        &self,
        constants: &YearConstants,
        input: &CorporateInput,
    ) -> Result<CorporateReport> {
        compute_corporate_report(self, constants, input)
    }
}

/// Annual financial, labor, asset, and financing inputs passed to [`CorporateProfile::calculate`].
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CorporateInput {
    /// Characteristic operating revenue (`A` in *Art. 2425 c.c.* or collected professional fees).
    pub revenue: Money,
    /// `100%`-deductible operating costs (`B6/B7/B8/B14`: goods, external services, rent, software).
    pub deductible_operating_costs: Money,
    /// Expenses subject to *TUIR* partial deductibility caps (vehicles, telephony, hospitality,
    /// representation, and client gifts — **do not** duplicate these in `deductible_operating_costs`).
    pub partially_deductible_costs: Vec<BusinessCostItem>,
    /// Permanent employee labor cost (`100%` deductible for both *IRES* and *IRAP*, *Art. 11 c. 4-octies*).
    pub permanent_staff_cost: Money,
    /// Eligible seasonal employee labor cost (`100%` deductible for *IRES*, `70%` deductible for *IRAP*).
    pub seasonal_staff_cost: Money,
    /// Fixed-term employee labor cost net of *INAIL* (`100%` deductible for *IRES*, `0%` deductible for *IRAP*).
    pub fixed_term_staff_cost: Money,
    /// Mandatory *INAIL* workplace-injury insurance premiums (`100%` deductible for both *IRES* and *IRAP*).
    pub inail_contributions: Money,
    /// Ordinary tax-recognized tangible/intangible depreciation (`B10a/b`: `100%` deductible for *IRES* & *IRAP*).
    pub depreciation: Money,
    /// Non-deductible accounting write-downs and risk provisions (`B10c/d, B12, B13`: `0%` for *IRES* & *IRAP*).
    pub non_deductible_writedowns_and_provisions: Money,
    /// *IMU* paid in cash on instrumental real estate (`100%` deductible for *IRES*, `0%` for *IRAP*).
    pub imu_paid_instrumental: Money,
    /// Corporate directors' compensation packages.
    pub directors: Vec<DirectorCompensation>,
    /// Active interest and equivalent financial income (`C16`).
    pub interest_income: Money,
    /// Passive interest and equivalent financial charges (`C17`).
    pub interest_expense: Money,
    /// Optional explicit override for current-year fiscal *ROL* (*Art. 96, c. 4 TUIR*).
    pub fiscal_rol_override: Option<Money>,
    /// Qualifying domestic / white-list dividends received (`95%` exempt in `SRL`/`SPA`; `58.14%` taxable in `SNC`/`SAS`).
    pub qualifying_dividends_received: Money,
    /// *Participation Exemption* (*PEX*) capital gains (*Art. 87 TUIR*: `95%` exempt in `SRL`/`SPA`).
    pub pex_capital_gains: Money,
    /// *PEX* capital losses (*Art. 101, c. 1 TUIR*: `100%` non-deductible in `SRL`/`SPA`).
    pub pex_capital_losses: Money,
    /// Non-*PEX* equity capital gains (`100%` taxable).
    pub non_pex_capital_gains: Money,
    /// Non-*PEX* equity capital losses (`100%` deductible).
    pub non_pex_capital_losses: Money,
    /// Withholding taxes suffered (*ritenute d'acconto*, e.g. `20%` on *Studio Associato* fees).
    pub client_withholding_taxes: Money,
    /// Entity-level *IRES* tax credits (e.g. R&D / Transition 4.0 / 5.0 credits used directly against *IRES*).
    pub ires_tax_credits: Money,
    /// Optional explicit *IRAP* paid in cash during the year for the dual *IRES* deduction
    /// (*D.L. 185/2008 art. 6* & *D.L. 201/2011 art. 2*; defaults to recorded *IRAP* advances paid).
    pub irap_paid_in_year: Option<Money>,
    /// Active months in the fiscal period (`0` or `>= 12` = full 12-month year; `1..=11` prorates *Art. 11 c. 4-bis* *IRAP* deduction).
    pub active_months: u8,
    /// Optional per-year override for [`CorporateProfile::profit_distribution_rate`].
    pub profit_distribution_rate_override: Option<Rate>,
    /// Optional statutory compliance verifier for 2025 `20%` *IRES Premiale*.
    pub ires_premiale_check: Option<IresPremialeCompliance>,
    /// Optional shell-company (*Società di Comodo*, *L. 724/1994 art. 30*) asset & revenue test.
    pub shell_company_test: Option<ShellCompanyInput>,
    /// *IRES* advances actually paid for this tax year.
    pub ires_advances_paid: Money,
    /// Optional explicit override for paid *IRES* advances (e.g. `Some(Money::ZERO)` to force `0.00 €`
    /// paid under *metodo previsionale* ex *D.L. 69/1989 art. 4*).
    #[serde(default)]
    pub ires_advances_paid_override: Option<Money>,
    /// *IRAP* advances actually paid for this tax year.
    pub irap_advances_paid: Money,
    /// Optional explicit override for paid *IRAP* advances (e.g. `Some(Money::ZERO)` to force `0.00 €` paid).
    #[serde(default)]
    pub irap_advances_paid_override: Option<Money>,
    /// Multi-year corporate ledger (*Cassetto Fiscale Societario*).
    pub ledger: CorporateLedger,
}

impl CorporateInput {
    /// Creates a minimal [`CorporateInput`] from characteristic `revenue` alone.
    #[must_use]
    pub fn from_revenue(revenue: Money) -> Self {
        Self {
            revenue,
            ..Default::default()
        }
    }

    /// Explicitly sets the exact *IRES* advances paid for the year (including `Money::ZERO` when none were paid).
    #[must_use]
    pub const fn with_ires_advances_paid(mut self, amount: Money) -> Self {
        self.ires_advances_paid = amount;
        self.ires_advances_paid_override = Some(amount);
        self
    }

    /// Explicitly sets the exact *IRAP* advances paid for the year (including `Money::ZERO` when none were paid).
    #[must_use]
    pub const fn with_irap_advances_paid(mut self, amount: Money) -> Self {
        self.irap_advances_paid = amount;
        self.irap_advances_paid_override = Some(amount);
        self
    }
}

/// Breakdown of *TUIR* partial cost deductibility (*variazioni in aumento*).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CostAdjustmentBreakdown {
    /// Total accounting cost across [`CorporateInput::partially_deductible_costs`].
    pub accounting_total: Money,
    /// Total *TUIR*-deductible amount recognized for *IRES* / partnership income.
    pub fiscal_deductible_total: Money,
    /// Total upward fiscal adjustment (*variazione in aumento* = `accounting_total - fiscal_deductible_total`).
    pub upward_adjustment: Money,
    /// Progressive representation ceiling (*plafond Art. 108 c. 2* or *Art. 54-septies*) computed on `revenue`.
    pub representation_ceiling: Money,
    /// Representation pool tested against `representation_ceiling` (after `75%` meal pre-cut).
    pub representation_pool: Money,
    /// Deductible vehicle depreciation + finance-lease principal (added back to default fiscal *ROL*).
    pub rol_addback_depreciation_and_lease: Money,
}

/// Breakdown of *Art. 96 TUIR* interest deductibility and `30%` fiscal *ROL*.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RolBreakdown {
    /// Fiscal *ROL* for the current year (`0.00 €` if negative or not applicable).
    pub fiscal_rol: Money,
    /// `30%` current-year *ROL* interest capacity.
    pub current_rol_capacity: Money,
    /// Total interest income pool (`current + carried_in`).
    pub active_interest_pool: Money,
    /// Total interest expense pool (`current + carried_in`).
    pub passive_interest_pool: Money,
    /// Interest deducted directly against `active_interest_pool`.
    pub deducted_against_interest_income: Money,
    /// Excess interest deducted against `current_rol_capacity`.
    pub deducted_against_current_rol: Money,
    /// Excess interest deducted against 5-year FIFO prior *ROL* carryovers.
    pub deducted_against_prior_rol_fifo: Money,
    /// Total interest expense deducted in the current year.
    pub total_deductible_interest: Money,
    /// Net fiscal adjustment vs current accounting `interest_expense` (`+` upward RF15, `-` downward RF55 recovery).
    pub net_interest_adjustment: Money,
}

/// Breakdown of the shell-company (*Società di Comodo*, *D.Lgs. 192/2024 art. 20*) operativity test.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShellCompanyBreakdown {
    /// Minimum presumed 3-year revenues computed from asset coefficients (*ricavi presunti*).
    pub presumed_revenues: Money,
    /// Actual 3-year average revenues compared against `presumed_revenues`.
    pub actual_three_year_avg_revenues: Money,
    /// `true` when `actual_three_year_avg_revenues < presumed_revenues` and `!exempt_cause`.
    pub is_non_operative: bool,
    /// Minimum presumed taxable income (*reddito minimo presunto*) enforced when `is_non_operative`.
    pub minimum_presumed_income: Money,
    /// Minimum *IRAP* base enforced when `is_non_operative`.
    pub minimum_irap_base: Money,
}

/// Detailed *IRAP* (*D.Lgs. 446/1997*) breakdown and dual *IRES* deduction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IrapBreakdown {
    /// Sector classification applied.
    pub sector: IrapSector,
    /// Net Production Value (*VPN*) after *Art. 11* permanent/seasonal labor & *INAIL* deductions,
    /// before the *Art. 11, c. 4-bis* progressive lump-sum deduction.
    pub pre_lump_sum_vpn: Money,
    /// *Art. 11, c. 4-bis* lump-sum deduction applied (`8k..2k €` corporations; `13k..3.25k €` partnerships).
    pub lump_sum_deduction: Money,
    /// Non-deducted personnel & *co.co.co.* director cost in the *IRAP* base.
    pub non_deducted_labor_cost: Money,
    /// Final taxable *IRAP* base (after any shell-company minimum floor).
    pub taxable_base: Money,
    /// Effective *IRAP* rate (`sector_rate + regional_delta`).
    pub applied_rate: Rate,
    /// Net *IRAP* due for the year.
    pub net_tax: Money,
    /// Reference *IRAP* used for next-year historical advances (incorporates the 2026 `6.65%` bank /
    /// `7.90%` insurance rate recalculation per *L. 199/2025 art. 1 c. 75*).
    pub advance_reference_tax: Money,
    /// Analytical labor-related *IRAP* deductible from *IRES* / business income (*D.L. 201/2011 art. 2*).
    pub analytical_labor_ires_deduction: Money,
    /// `10%` flat interest-related *IRAP* deductible from *IRES* / business income (*D.L. 185/2008 art. 6*).
    pub flat_interest_ires_deduction: Money,
    /// Total *IRAP* deducted from *IRES* / business income (`<= cash_irap_paid`).
    pub total_deductible_from_income_tax: Money,
}

/// Detailed corporate *IRES* (or entity-level fiscal income) breakdown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IresBreakdown {
    /// Accounting profit before *IRES* and *IRAP* (*utile civilistico ante imposte*).
    pub accounting_profit_before_tax: Money,
    /// Total upward *TUIR* adjustments (*variazioni in aumento*: partial cost caps, `100%` *PEX* losses,
    /// non-deductible provisions, non-deductible current interest).
    pub upward_adjustments: Money,
    /// Total downward *TUIR* adjustments (*variazioni in diminuzione*: `95%` dividend & *PEX* exemptions,
    /// prior-year interest recovered via *ROL*, deductible cash *IRAP*).
    pub downward_adjustments: Money,
    /// Pre-loss fiscal business/professional income (`< 0` denotes a current-year fiscal loss).
    pub fiscal_income_before_losses: Money,
    /// Ordinary `80%`-capped prior *IRES* losses consumed (*Art. 84, c. 1 TUIR*).
    pub ordinary_losses_used: Money,
    /// Startup `100%`-uncapped prior *IRES* losses consumed (*Art. 84, c. 2 TUIR*).
    pub startup_losses_used: Money,
    /// Net corporate taxable base (enforcing any shell-company `minimum_presumed_income` floor).
    pub taxable_base: Money,
    /// Applied *IRES* rate (`24%` standard, `20%` 2025 *IRES Premiale*, `34.50%` opaque shell company,
    /// `10.50%` transparent `SRL` shell-company surtax per *D.L. 138/2011 art. 2 cc. 36-quinquies–36-septies*,
    /// or `0%` transparent).
    pub applied_rate: Rate,
    /// Whether the 2025 `20%` *IRES Premiale* was applied.
    pub premiale_applied: bool,
    /// Whether the `+10.50%` shell-company *IRES* surtax was applied.
    pub shell_surtax_applied: bool,
    /// Gross *IRES* (`taxable_base * applied_rate`).
    pub gross_tax: Money,
    /// Net corporate *IRES* expense after entity tax credits (`gross_tax - ires_tax_credits`,
    /// *Art. 79 TUIR* & *Art. 2425 voce 20 c.c.*; before prepayment withholdings).
    pub net_tax: Money,
    /// Client withholding taxes suffered (*ritenute d'acconto subite*, *Art. 79 TUIR* & *Modello Redditi SC
    /// Quadro RN rigo RN14*) credited as *IRES* prepayments at *Saldo* liquidation in opaque `SRL`/`SPA`.
    #[serde(default)]
    pub withholding_taxes_credited: Money,
    /// Reference *IRES* used for next-year historical advances (*Modello Redditi SC Quadro RN rigo RN17*:
    /// net of `ires_tax_credits` and `withholding_taxes_credited`, and sterilized to virtual `24%` when
    /// 2025 *IRES Premiale* applies per *L. 207/2024 art. 1 c. 443*).
    pub advance_reference_tax: Money,
}

/// Breakdown of a corporate director's compensation, *INPS Gestione Separata* split, and personal *IRPEF*.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectorBreakdown {
    /// Gross compensation paid to the director.
    pub gross_fee: Money,
    /// Applied *INPS Gestione Separata* rate (`35.03%`, `24.00%`, or `0%` for *Partita IVA* invoice).
    pub separate_inps_rate: Rate,
    /// `2/3` *INPS Gestione Separata* share borne by the company.
    pub company_inps_share: Money,
    /// `1/3` *INPS Gestione Separata* share withheld from the director.
    pub director_inps_share: Money,
    /// Total cost deducted from the company's *IRES* base (`gross_fee + company_inps_share`).
    pub total_company_cost: Money,
    /// Director's personal *IRPEF* breakdown (with *Art. 13* credit, excluding employee tax-wedge credit).
    pub personal_irpef: Option<IrpefBreakdown>,
    /// Net cash received by the director (`gross_fee - director_inps_share - personal_irpef`).
    pub net_cash_to_director: Money,
}

/// Per-shareholder / partner / associate tax, dividend, transparency, and social-security breakdown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShareholderBreakdown {
    /// Shareholder / partner name.
    pub name: String,
    /// Profit participation share.
    pub profit_share: Rate,
    /// Role.
    pub role: ShareholderRole,
    /// Gross cash dividend distributed (`Srl` / `Spa`).
    pub gross_dividend: Money,
    /// Dividend tax (`26%` final withholding for individuals; `1.20%` effective *IRES* for *PEX* holdings;
    /// `0%` on already-taxed transparent distributions).
    pub dividend_tax: Money,
    /// Positive fiscal income imputed by transparency (*Art. 5* or *Art. 115/116 TUIR*).
    pub imputed_transparent_income: Money,
    /// Fiscal loss imputed to this member (after *Art. 8 c. 2* *SAS* *accomandante* cap & reallocation
    /// or *Art. 116* net-equity cap).
    pub imputed_transparent_loss: Money,
    /// Portion of `imputed_transparent_loss` absorbed in the current year against eligible income
    /// (`100%` uncapped in the same tax period per *Art. 8, c. 3 TUIR* & *Circ. AdE n. 8/E/2019*).
    pub loss_absorbed_current_year: Money,
    /// Prior-year carried-forward partner losses (*Art. 8, c. 3 TUIR*: `80%` ordinary first, `100%` startup second)
    /// consumed against positive business income in the current year.
    #[serde(default)]
    pub prior_partner_losses_used: Money,
    /// Unused current-year business loss carried forward indefinitely by this partner (*Art. 8, c. 3 TUIR*; `0 €` for *Studio Associato*).
    pub partner_loss_carryforward: Money,
    /// Personal progressive *IRPEF* breakdown on unified transparent + linked-director + other personal income (*Art. 3 & Art. 8 TUIR*).
    pub personal_irpef: Option<IrpefBreakdown>,
    /// Net personal *IRPEF* payable after linked-director payroll *IRPEF* and pro-quota client withholdings.
    pub net_personal_irpef_after_withholdings: Money,
    /// Refundable / compensable *Quadro RX* excess withholding credit (*Art. 22 TUIR*) when pro-quota
    /// withholdings exceed personal tax liability.
    #[serde(default)]
    pub personal_withholding_tax_credit: Money,
    /// Member social-security breakdown (*INPS Artigiani / Commercianti*, *Cassa Professionale*, or *Gestione Separata*).
    pub social_security: Option<SocialSecurityBreakdown>,
    /// Net cash / after-tax economic value accruing to this member (net of out-of-pocket social security,
    /// excluding client-billed *Cassa* integrative *rivalsa*).
    pub net_after_tax_and_contributions: Money,
}

/// Complete corporate / partnership and shareholder "ABC" tax report produced by [`CorporateProfile`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CorporateReport {
    /// Computed calendar tax year.
    pub year: i32,
    /// `true` when computed using provisional `+1` forecast constants (`year > LATEST_FINALIZED_YEAR`, e.g. `2027`).
    #[serde(default)]
    pub is_provisional_forecast: bool,
    /// Entity kind.
    pub entity_kind: CorporateEntityKind,
    /// Characteristic gross revenue.
    pub gross_revenue: Money,
    /// *TUIR* partial cost deductibility breakdown.
    pub cost_adjustments: CostAdjustmentBreakdown,
    /// *Art. 96 TUIR* interest & *ROL* breakdown.
    pub rol: RolBreakdown,
    /// Shell-company (*Società di Comodo*) operativity breakdown, when requested.
    pub shell_company: Option<ShellCompanyBreakdown>,
    /// Entity *IRAP* breakdown.
    pub irap: IrapBreakdown,
    /// Entity *IRES* (or transparent entity income) breakdown.
    pub ires: IresBreakdown,
    /// Corporate directors' compensation & *Gestione Separata* breakdowns.
    pub directors: Vec<DirectorBreakdown>,
    /// Accounting net profit after entity *IRES* and *IRAP* (*utile netto civilistico*).
    pub net_profit_after_entity_taxes: Money,
    /// Total gross dividends distributed to shareholders.
    pub distributed_dividends: Money,
    /// Retained post-tax earnings kept in the company.
    pub retained_profit: Money,
    /// Per-shareholder / partner breakdowns.
    pub shareholders: Vec<ShareholderBreakdown>,

    /// Total entity-level taxes (`ires.net_tax + irap.net_tax`).
    pub total_entity_tax: Money,
    /// Total company-borne director *INPS* contributions.
    pub total_company_social_security: Money,
    /// Total shareholder/partner taxes (dividend taxes + transparent/other personal *IRPEF* + director *IRPEF*).
    pub total_member_tax: Money,
    /// Total shareholder/partner/director out-of-pocket social-security contributions (excluding client-billed *Cassa* *rivalsa*).
    pub total_member_social_security: Money,
    /// Combined all-in fiscal + social-security burden across entity, directors, and owners.
    pub total_combined_burden: Money,
    /// Effective entity tax rate on `gross_revenue` (`total_entity_tax / gross_revenue`).
    pub effective_entity_tax_rate: Rate,
    /// Effective combined total burden rate on `gross_revenue` (`total_combined_burden / gross_revenue`).
    pub effective_combined_burden_rate: Rate,

    /// Corporate *IRES* *Saldo e Acconto* schedule (`20.66 €` exemption; virtual `24%` *Premiale* sterilization).
    pub ires_payment_schedule: PaymentSchedule,
    /// Entity *IRAP* *Saldo e Acconto* schedule (`20.66 €` corporations / `51.65 €` partnerships; 2026 bank/insurance hike).
    pub irap_payment_schedule: PaymentSchedule,
    /// Updated multi-year corporate ledger (*Cassetto Fiscale Societario*).
    pub updated_ledger: CorporateLedger,
}

/// Common trait for any corporate or partnership profile producing a [`CorporateReport`].
pub trait CorporateTaxCalculator {
    /// Computes a [`CorporateReport`] for `year` from characteristic `revenue` alone.
    ///
    /// # Errors
    ///
    /// Returns [`crate::error::TaxError`] if `year` is unsupported.
    fn calculate_revenue(&self, year: i32, revenue: Money) -> Result<CorporateReport>;

    /// Computes a [`CorporateReport`] for `year` from a full [`CorporateInput`].
    ///
    /// # Errors
    ///
    /// Returns [`crate::error::TaxError`] if `year` is unsupported or ledger ownership fails.
    fn calculate(&self, year: i32, input: &CorporateInput) -> Result<CorporateReport>;
}

impl CorporateTaxCalculator for CorporateProfile {
    fn calculate_revenue(&self, year: i32, revenue: Money) -> Result<CorporateReport> {
        Self::calculate_revenue(self, year, revenue)
    }

    fn calculate(&self, year: i32, input: &CorporateInput) -> Result<CorporateReport> {
        Self::calculate(self, year, input)
    }
}

// Art. 5, cc. 1–2, Art. 89 & Art. 115–116 TUIR; Art. 2263 & 2468 c.c.:
// Individual participation shares cannot be negative, and aggregate shares cannot exceed 100%.
fn validate_shareholder_shares(shareholders: &[Shareholder]) -> Result<()> {
    let mut total_share = Decimal::ZERO;
    for sh in shareholders {
        if sh.profit_share.decimal().is_sign_negative() {
            return Err(TaxError::InvalidShareholderShares {
                total: sh.profit_share,
            });
        }
        total_share += sh.profit_share.decimal();
    }
    let total_rate = Rate::from_fraction(total_share);
    if total_rate > Rate::ONE_HUNDRED_PERCENT {
        return Err(TaxError::InvalidShareholderShares { total: total_rate });
    }
    Ok(())
}

#[allow(clippy::too_many_lines)]
fn compute_corporate_report(
    profile: &CorporateProfile,
    constants: &YearConstants,
    input: &CorporateInput,
) -> Result<CorporateReport> {
    input.ledger.verify_owner(profile.owner_id.as_ref())?;
    validate_shareholder_shares(&profile.shareholders)?;

    let mut updated_ledger = input.ledger.clone();
    if updated_ledger.owner_id.is_none() {
        updated_ledger.owner_id.clone_from(&profile.owner_id);
    }

    let corp_c = &constants.corporate;
    let is_prof_assoc = profile.entity_kind == CorporateEntityKind::ProfessionalAssociation;

    // 1. Director compensation & INPS Gestione Separata (2/3 company + 1/3 director).
    // Provisional payroll IRPEF (Art. 24 D.P.R. 600/1973) is reconciled with unified Quadro RN IRPEF
    // in step 9 whenever a director is linked to a physical shareholder (`linked_shareholder_index`).
    let mut directors = compute_directors(
        &input.directors,
        &profile.shareholders,
        &corp_c.director,
        constants.irpef_brackets,
        &constants.irpef_credits,
        constants.year,
    );
    let total_director_company_cost: Money = directors.iter().map(|d| d.total_company_cost).sum();
    let total_company_social_security: Money = directors.iter().map(|d| d.company_inps_share).sum();
    let vat_invoiced_director_cost: Money = input
        .directors
        .iter()
        .filter(|d| d.invoiced_via_professional_vat)
        .map(|d| d.gross_fee.max_amount(Money::ZERO))
        .sum();
    let non_vat_director_company_cost =
        total_director_company_cost.saturating_sub_zero(vat_invoiced_director_cost);

    // 2. TUIR Partial Cost Deductibility (vehicles, telephony, hospitality, representation & gifts).
    let cost_adjustments = compute_cost_adjustments(
        input.revenue,
        is_prof_assoc,
        &input.partially_deductible_costs,
        &corp_c.cost_deductibility,
    );

    // 3. Shell-company (Società di Comodo) operativity check (applies to corporations & commercial SNC/SAS).
    let non_deducted_seasonal_irap = input.seasonal_staff_cost
        - input
            .seasonal_staff_cost
            .mul_rate(corp_c.irap.seasonal_worker_deductible_share)
            .round_cents();
    let non_deducted_labor_irap =
        input.fixed_term_staff_cost + non_deducted_seasonal_irap + non_vat_director_company_cost;

    let shell_company = if is_prof_assoc {
        None
    } else {
        input.shell_company_test.as_ref().map(|test| {
            compute_shell_company(
                test,
                &corp_c.shell_company,
                non_deducted_labor_irap,
                input.interest_expense,
            )
        })
    };
    let is_non_operative_shell = shell_company.is_some_and(|s| s.is_non_operative);

    // 4. Entity IRAP + Dual IRES Deduction (D.L. 185/2008 art. 6 & D.L. 201/2011 art. 2).
    // Only confirmed paid advances (`irap_advances_paid_override`, `input.irap_advances_paid`, or
    // `ledger.irap_advances_paid`) count as remitted; forecast advances live in `scheduled_irap_advances`.
    let total_irap_advances_paid = match input.irap_advances_paid_override {
        Some(explicit) => explicit.max_amount(Money::ZERO),
        None if input.irap_advances_paid.is_positive() => input.irap_advances_paid,
        None => updated_ledger
            .irap_advances_paid
            .get(&constants.year)
            .copied()
            .unwrap_or(Money::ZERO)
            .max_amount(Money::ZERO),
    };
    let cash_irap_paid = input
        .irap_paid_in_year
        .unwrap_or(total_irap_advances_paid)
        .max_amount(Money::ZERO);
    let has_net_interest_expense = input.interest_expense > input.interest_income;

    let irap = compute_irap(
        profile,
        input,
        &cost_adjustments,
        vat_invoiced_director_cost,
        non_deducted_labor_irap,
        shell_company.as_ref(),
        cash_irap_paid,
        has_net_interest_expense,
        &corp_c.irap,
    );

    // 5. Accounting Profit Before Tax (Utile Civilistico Ante Imposte).
    let total_staff_and_inail = input.permanent_staff_cost
        + input.seasonal_staff_cost
        + input.fixed_term_staff_cost
        + input.inail_contributions;

    let accounting_revenues = input.revenue
        + input.interest_income
        + input.qualifying_dividends_received
        + input.pex_capital_gains
        + input.non_pex_capital_gains;
    let accounting_costs = input.deductible_operating_costs
        + cost_adjustments.accounting_total
        + total_staff_and_inail
        + input.depreciation
        + input.non_deductible_writedowns_and_provisions
        + input.imu_paid_instrumental
        + total_director_company_cost
        + input.interest_expense
        + input.pex_capital_losses
        + input.non_pex_capital_losses;
    let accounting_profit_before_tax = accounting_revenues - accounting_costs;

    // 6. Art. 96 TUIR Fiscal ROL & Interest Expense Deductibility.
    let rol = compute_rol_and_interest(
        constants.year,
        profile,
        input,
        &cost_adjustments,
        total_staff_and_inail,
        total_director_company_cost,
        &corp_c.ires,
        &mut updated_ledger,
    );

    // 7. Upward & Downward TUIR Fiscal Adjustments -> Pre-Loss Fiscal Income.
    let (upward_adjustments, downward_adjustments) = compute_tuir_adjustments(
        profile.entity_kind,
        input,
        &cost_adjustments,
        &rol,
        &irap,
        &corp_c.ires,
    );
    let fiscal_income_before_losses =
        accounting_profit_before_tax + upward_adjustments - downward_adjustments;

    // 8. Corporate IRES (Art. 84 losses, shell-company floor & surtax, 2025 IRES Premiale).
    let is_startup_period = is_within_startup_loss_window(
        constants.year,
        profile.incorporation_year,
        profile.new_productive_activity,
        corp_c.ires.startup_loss_periods,
    );
    let ires = compute_ires(
        profile,
        input,
        accounting_profit_before_tax,
        upward_adjustments,
        downward_adjustments,
        fiscal_income_before_losses,
        is_startup_period,
        shell_company.as_ref(),
        &corp_c.ires,
        &mut updated_ledger,
    );

    let net_profit_after_entity_taxes =
        accounting_profit_before_tax - ires.net_tax - irap.net_tax;

    // 9. Dividend Distribution / Transparency Imputation, Unified Director+Shareholder IRPEF & Partner SS.
    let raw_dist_rate = input
        .profit_distribution_rate_override
        .unwrap_or(profile.profit_distribution_rate);
    let dist_rate = Rate::from_fraction(
        raw_dist_rate
            .decimal()
            .max(Decimal::ZERO)
            .min(Rate::ONE_HUNDRED_PERCENT.decimal()),
    );
    let distributed_dividends =
        if profile.entity_kind.is_opaque_ires() && net_profit_after_entity_taxes.is_positive() {
            net_profit_after_entity_taxes
                .mul_rate(dist_rate)
                .round_cents()
                .min_amount(net_profit_after_entity_taxes)
        } else {
            Money::ZERO
        };
    let retained_profit = net_profit_after_entity_taxes - distributed_dividends;

    let (shareholders, shareholder_actual_taxes) = compute_shareholders(
        constants.year,
        profile,
        input,
        &ires,
        net_profit_after_entity_taxes,
        distributed_dividends,
        is_startup_period,
        is_non_operative_shell,
        &input.directors,
        &mut directors,
        constants.irpef_brackets,
        &constants.irpef_credits,
        &constants.social_security,
        &corp_c.ires,
        &mut updated_ledger,
    );

    // 10. Aggregate Entity + Director + Shareholder Totals & Saldo e Acconto Schedules.
    let total_entity_tax = ires.net_tax + irap.net_tax;
    let director_personal_irpef: Money = directors
        .iter()
        .filter_map(|d| d.personal_irpef.as_ref().map(|ir| ir.net_tax))
        .sum();
    let director_personal_inps: Money = directors.iter().map(|d| d.director_inps_share).sum();

    // Exclude client-billed Cassa integrative rivalsa (Art. 11 L. 576/1980, Art. 10 L. 21/1986, Art. 4 L. 6/1981)
    // so member & combined burden reflect out-of-pocket contributions actually borne by members.
    let shareholder_ss: Money = shareholders
        .iter()
        .filter_map(|s| {
            s.social_security
                .as_ref()
                .map(|ss| ss.total_due.saturating_sub_zero(ss.client_billed_integrative))
        })
        .sum();

    // `total_member_tax` sums actual personal/holding taxes incurred (never treating refundable excess
    // `client_withholding_taxes` under Art. 22 TUIR as a permanent tax cost).
    let total_member_tax = director_personal_irpef + shareholder_actual_taxes;
    let total_member_social_security = director_personal_inps + shareholder_ss;
    let total_combined_burden = total_entity_tax
        + total_company_social_security
        + total_member_tax
        + total_member_social_security;

    let effective_entity_tax_rate = total_entity_tax.ratio_to(input.revenue);
    let effective_combined_burden_rate = total_combined_burden.ratio_to(input.revenue);

    let total_ires_advances_paid = match input.ires_advances_paid_override {
        Some(explicit) => explicit.max_amount(Money::ZERO),
        None if input.ires_advances_paid.is_positive() => input.ires_advances_paid,
        None => updated_ledger
            .ires_advances_paid
            .get(&constants.year)
            .copied()
            .unwrap_or(Money::ZERO)
            .max_amount(Money::ZERO),
    };

    // Art. 79 TUIR & Modello Redditi SC Quadro RN righi RN14–RN16: in opaque SRL/SPA, client withholdings
    // (`withholding_taxes_credited`) act as prepayments alongside `ires_advances_paid` at Saldo liquidation.
    let ires_payment_schedule = build_single_tax_schedule(
        ires.net_tax,
        ires.advance_reference_tax,
        profile.isa_subject,
        total_ires_advances_paid + ires.withholding_taxes_credited,
        &corp_c.ires.advances,
    );

    let irap_advance_constants = if profile.entity_kind.is_corporation() {
        &corp_c.ires.advances
    } else {
        &constants.advances
    };
    let irap_payment_schedule = build_single_tax_schedule(
        irap.net_tax,
        irap.advance_reference_tax,
        profile.isa_subject,
        total_irap_advances_paid,
        irap_advance_constants,
    );

    if ires_payment_schedule.next_year_advance_total.is_positive() {
        updated_ledger.scheduled_ires_advances.insert(
            constants.year + 1,
            ires_payment_schedule.next_year_advance_total,
        );
    } else {
        updated_ledger
            .scheduled_ires_advances
            .remove(&(constants.year + 1));
    }
    if irap_payment_schedule.next_year_advance_total.is_positive() {
        updated_ledger.scheduled_irap_advances.insert(
            constants.year + 1,
            irap_payment_schedule.next_year_advance_total,
        );
    } else {
        updated_ledger
            .scheduled_irap_advances
            .remove(&(constants.year + 1));
    }

    Ok(CorporateReport {
        year: constants.year,
        is_provisional_forecast: constants.is_provisional_forecast,
        entity_kind: profile.entity_kind,
        gross_revenue: input.revenue,
        cost_adjustments,
        rol,
        shell_company,
        irap,
        ires,
        directors,
        net_profit_after_entity_taxes,
        distributed_dividends,
        retained_profit,
        shareholders,
        total_entity_tax,
        total_company_social_security,
        total_member_tax,
        total_member_social_security,
        total_combined_burden,
        effective_entity_tax_rate,
        effective_combined_burden_rate,
        ires_payment_schedule,
        irap_payment_schedule,
        updated_ledger,
    })
}

fn compute_directors(
    directors: &[DirectorCompensation],
    shareholders: &[Shareholder],
    constants: &DirectorConstants,
    irpef_brackets: &[IrpefBracket],
    irpef_credits: &IrpefCreditConstants,
    year: i32,
) -> Vec<DirectorBreakdown> {
    directors
        .iter()
        .map(|dir| {
            let gross = dir.gross_fee.max_amount(Money::ZERO);
            if dir.invoiced_via_professional_vat {
                return DirectorBreakdown {
                    gross_fee: gross,
                    separate_inps_rate: Rate::ZERO,
                    company_inps_share: Money::ZERO,
                    director_inps_share: Money::ZERO,
                    total_company_cost: gross,
                    personal_irpef: None,
                    net_cash_to_director: gross,
                };
            }

            let is_linked_working_partner = dir
                .linked_shareholder_index
                .and_then(|idx| shareholders.get(idx))
                .is_some_and(|sh| {
                    matches!(
                        sh.role,
                        ShareholderRole::WorkingShareholder { .. }
                            | ShareholderRole::GeneralPartner { .. }
                            | ShareholderRole::ProfessionalAssociate { .. }
                    )
                });
            let covered = dir.other_mandatory_coverage || is_linked_working_partner;
            let rate = if covered {
                constants.covered_rate
            } else {
                constants.uncovered_rate
            };

            let capped_fee = gross.min_amount(constants.income_cap);
            let total_gs = capped_fee.mul_rate(rate).round_cents();
            let director_inps = total_gs.div_u32_cents(3);
            let company_inps = total_gs - director_inps;

            let irpef_taxable = gross.saturating_sub_zero(director_inps);
            // Art. 50 c. 1 lett. c-bis assimilated employment: receives year-specific Art. 13 credit,
            // strictly EXCLUDED from L. 207/2024 subordinate employee tax-wedge credit!
            let raw_credits = [TaxCredit::employment_income_for_year(
                year,
                irpef_taxable,
                dir.work_days,
                true,
            )];
            let effective_credits =
                apply_irpef_credit_rules(&raw_credits, irpef_taxable, irpef_credits);
            let irpef = compute_irpef(
                irpef_brackets,
                gross,
                Money::ZERO,
                director_inps,
                &effective_credits,
            );
            let net_cash = gross
                .saturating_sub_zero(director_inps)
                .saturating_sub_zero(irpef.net_tax);

            DirectorBreakdown {
                gross_fee: gross,
                separate_inps_rate: rate,
                company_inps_share: company_inps,
                director_inps_share: director_inps,
                total_company_cost: gross + company_inps,
                personal_irpef: Some(irpef),
                net_cash_to_director: net_cash,
            }
        })
        .collect()
}

fn vehicle_params(
    category: VehicleCategory,
    c: &CostDeductibilityConstants,
) -> (Rate, Option<Money>, Option<Money>) {
    match category {
        VehicleCategory::UnassignedCorporate => (
            c.vehicle_unassigned_rate,
            Some(c.vehicle_unassigned_cost_cap),
            Some(c.vehicle_unassigned_hire_cap),
        ),
        VehicleCategory::EmployeeFringeBenefit => (c.vehicle_employee_fringe_rate, None, None),
        VehicleCategory::CommercialAgent => (
            c.vehicle_agent_rate,
            Some(c.vehicle_agent_cost_cap),
            Some(c.vehicle_agent_hire_cap),
        ),
        VehicleCategory::InstrumentalExclusive => (Rate::ONE_HUNDRED_PERCENT, None, None),
    }
}

fn compute_representation_ceiling(
    revenue: Money,
    is_professional_association: bool,
    c: &CostDeductibilityConstants,
) -> Money {
    let rev = revenue.max_amount(Money::ZERO);
    if is_professional_association {
        return rev.mul_rate(c.professional_rep_cap_rate).round_cents();
    }
    let slice_1 = rev.min_amount(c.rep_band_1_max);
    let slice_2 = rev
        .min_amount(c.rep_band_2_max)
        .saturating_sub_zero(c.rep_band_1_max);
    let slice_3 = rev.saturating_sub_zero(c.rep_band_2_max);

    slice_1.mul_rate(c.rep_rate_1).round_cents()
        + slice_2.mul_rate(c.rep_rate_2).round_cents()
        + slice_3.mul_rate(c.rep_rate_3).round_cents()
}

fn compute_cost_adjustments(
    revenue: Money,
    is_professional_association: bool,
    items: &[BusinessCostItem],
    c: &CostDeductibilityConstants,
) -> CostAdjustmentBreakdown {
    let mut accounting_total = Money::ZERO;
    let mut direct_deductible = Money::ZERO;
    let mut hospitality_75_pool = Money::ZERO;
    let mut representation_pool = Money::ZERO;
    let mut exempt_gifts = Money::ZERO;
    let mut rol_addback_depreciation_and_lease = Money::ZERO;

    for &item in items {
        match item {
            BusinessCostItem::OwnedVehicle {
                category,
                purchase_cost,
                depreciation_rate,
                running_costs,
                fuel_traceable,
            } => {
                let p_cost = purchase_cost.max_amount(Money::ZERO);
                let r_cost = running_costs.max_amount(Money::ZERO);
                let acc_depr = p_cost.mul_rate(depreciation_rate).round_cents();
                accounting_total = accounting_total + acc_depr + r_cost;

                let (ded_rate, cost_cap, _) = vehicle_params(category, c);
                let capped_cost = match cost_cap {
                    Some(cap) => p_cost.min_amount(cap),
                    None => p_cost,
                };
                let ded_depr = capped_cost
                    .mul_rate(depreciation_rate)
                    .mul_rate(ded_rate)
                    .round_cents();
                let fuel_ok = !c.require_fuel_traceability || fuel_traceable;
                let ded_run = if fuel_ok {
                    r_cost.mul_rate(ded_rate).round_cents()
                } else {
                    Money::ZERO
                };
                direct_deductible = direct_deductible + ded_depr + ded_run;
                rol_addback_depreciation_and_lease =
                    rol_addback_depreciation_and_lease + ded_depr;
            }
            BusinessCostItem::RentedVehicle {
                category,
                pure_hire_cost,
                service_cost,
                contract_days,
                traceable,
            } => {
                let hire = pure_hire_cost.max_amount(Money::ZERO);
                let serv = service_cost.max_amount(Money::ZERO);
                accounting_total = accounting_total + hire + serv;

                let trace_ok = !c.require_fuel_traceability || traceable;
                if trace_ok && contract_days > 0 {
                    let (ded_rate, _, hire_cap) = vehicle_params(category, c);
                    let days = Decimal::from(contract_days.min(365));
                    let capped_hire = match hire_cap {
                        Some(cap) => {
                            let prorated_cap =
                                Money::from_decimal(cap.decimal() * days / Decimal::from(365))
                                    .round_cents();
                            hire.min_amount(prorated_cap)
                        }
                        None => hire,
                    };
                    let ded_hire = capped_hire.mul_rate(ded_rate).round_cents();
                    let ded_serv = serv.mul_rate(ded_rate).round_cents();
                    direct_deductible = direct_deductible + ded_hire + ded_serv;
                }
            }
            BusinessCostItem::LeasedVehicle {
                category,
                annual_lease_principal,
                grantor_vehicle_cost,
                running_costs,
                traceable,
            } => {
                let lease = annual_lease_principal.max_amount(Money::ZERO);
                let r_cost = running_costs.max_amount(Money::ZERO);
                accounting_total = accounting_total + lease + r_cost;

                let trace_ok = !c.require_fuel_traceability || traceable;
                if trace_ok {
                    let (ded_rate, cost_cap, _) = vehicle_params(category, c);
                    let capped_lease = match cost_cap {
                        Some(cap)
                            if grantor_vehicle_cost.is_positive()
                                && grantor_vehicle_cost > cap =>
                        {
                            let ratio = cap.ratio_to(grantor_vehicle_cost);
                            lease.mul_rate(ratio)
                        }
                        _ => lease,
                    };
                    let ded_lease = capped_lease.mul_rate(ded_rate).round_cents();
                    let ded_run = r_cost.mul_rate(ded_rate).round_cents();
                    direct_deductible = direct_deductible + ded_lease + ded_run;
                    rol_addback_depreciation_and_lease =
                        rol_addback_depreciation_and_lease + ded_lease;
                }
            }
            BusinessCostItem::Telephony { amount } => {
                let amt = amount.max_amount(Money::ZERO);
                accounting_total = accounting_total + amt;
                direct_deductible =
                    direct_deductible + amt.mul_rate(c.telephony_rate).round_cents();
            }
            BusinessCostItem::Hospitality {
                amount,
                incurred_abroad,
                traceable,
            } => {
                let amt = amount.max_amount(Money::ZERO);
                accounting_total = accounting_total + amt;
                // L. 207/2024 art. 1 c. 81 & D.L. 84/2025: domestic hospitality MUST be traceable from 2025 onwards;
                // in 2016..=2024 cash domestic hospitality remained 75% deductible.
                let trace_ok =
                    !c.require_hospitality_and_rep_traceability || traceable || incurred_abroad;
                if trace_ok {
                    hospitality_75_pool =
                        hospitality_75_pool + amt.mul_rate(c.hospitality_rate).round_cents();
                }
            }
            BusinessCostItem::RepresentationExpense {
                amount,
                is_hospitality,
                traceable,
            } => {
                let amt = amount.max_amount(Money::ZERO);
                accounting_total = accounting_total + amt;
                let trace_ok = !c.require_hospitality_and_rep_traceability || traceable;
                if trace_ok {
                    let eligible = if is_hospitality {
                        amt.mul_rate(c.hospitality_rate).round_cents()
                    } else {
                        amt
                    };
                    representation_pool = representation_pool + eligible;
                }
            }
            BusinessCostItem::ClientGift {
                total_amount,
                unit_value,
                traceable,
            } => {
                let amt = total_amount.max_amount(Money::ZERO);
                accounting_total = accounting_total + amt;
                let trace_ok = !c.require_hospitality_and_rep_traceability || traceable;
                if trace_ok {
                    // In commercial entities, gifts <= €50.00 are 100% deductible outside plafond;
                    // in Studi Associati (Art. 54-septies), all gifts enter the 1% representation cap.
                    if !is_professional_association
                        && unit_value.max_amount(Money::ZERO) <= c.gift_exempt_unit_cap
                    {
                        exempt_gifts = exempt_gifts + amt;
                    } else {
                        representation_pool = representation_pool + amt;
                    }
                }
            }
        }
    }

    let deductible_hospitality = if is_professional_association {
        let studio_hosp_cap = revenue
            .max_amount(Money::ZERO)
            .mul_rate(c.professional_hospitality_cap_rate)
            .round_cents();
        hospitality_75_pool.min_amount(studio_hosp_cap)
    } else {
        hospitality_75_pool
    };

    let representation_ceiling =
        compute_representation_ceiling(revenue, is_professional_association, c);
    let deductible_representation = representation_pool.min_amount(representation_ceiling);

    let fiscal_deductible_total =
        direct_deductible + deductible_hospitality + exempt_gifts + deductible_representation;
    let upward_adjustment = accounting_total.saturating_sub_zero(fiscal_deductible_total);

    CostAdjustmentBreakdown {
        accounting_total,
        fiscal_deductible_total,
        upward_adjustment,
        representation_ceiling,
        representation_pool,
        rol_addback_depreciation_and_lease,
    }
}

fn compute_shell_company(
    input: &ShellCompanyInput,
    constants: &ShellCompanyConstants,
    non_deducted_labor_irap: Money,
    interest_expense: Money,
) -> ShellCompanyBreakdown {
    let mut presumed_revenues = Money::ZERO;
    let mut minimum_presumed_income = Money::ZERO;

    for asset in &input.assets {
        let coeffs = asset.category.coefficients(constants);
        presumed_revenues = presumed_revenues
            + asset
                .three_year_avg_cost
                .max_amount(Money::ZERO)
                .mul_rate(coeffs.revenue_rate)
                .round_cents();
        minimum_presumed_income = minimum_presumed_income
            + asset
                .current_year_cost
                .max_amount(Money::ZERO)
                .mul_rate(coeffs.income_rate)
                .round_cents();
    }

    let actual_avg = input.three_year_avg_actual_revenues.max_amount(Money::ZERO);
    let is_non_operative = !input.exempt_cause && actual_avg < presumed_revenues;
    let minimum_irap_base = if is_non_operative {
        minimum_presumed_income
            + non_deducted_labor_irap.max_amount(Money::ZERO)
            + interest_expense.max_amount(Money::ZERO)
    } else {
        Money::ZERO
    };

    ShellCompanyBreakdown {
        presumed_revenues,
        actual_three_year_avg_revenues: actual_avg,
        is_non_operative,
        minimum_presumed_income: if is_non_operative {
            minimum_presumed_income
        } else {
            Money::ZERO
        },
        minimum_irap_base,
    }
}

#[allow(clippy::too_many_arguments)]
fn compute_irap(
    profile: &CorporateProfile,
    input: &CorporateInput,
    cost_adjustments: &CostAdjustmentBreakdown,
    vat_invoiced_director_cost: Money,
    non_deducted_labor_irap: Money,
    shell_company: Option<&ShellCompanyBreakdown>,
    cash_irap_paid: Money,
    has_net_interest_expense: bool,
    constants: &IrapConstants,
) -> IrapBreakdown {
    if profile.irap_sector == IrapSector::Exempt {
        return IrapBreakdown {
            sector: IrapSector::Exempt,
            pre_lump_sum_vpn: Money::ZERO,
            lump_sum_deduction: Money::ZERO,
            non_deducted_labor_cost: non_deducted_labor_irap,
            taxable_base: Money::ZERO,
            applied_rate: Rate::ZERO,
            net_tax: Money::ZERO,
            advance_reference_tax: Money::ZERO,
            analytical_labor_ires_deduction: Money::ZERO,
            flat_interest_ires_deduction: Money::ZERO,
            total_deductible_from_income_tax: Money::ZERO,
        };
    }

    let base_sector_rate = match profile.irap_sector {
        IrapSector::OrdinaryCommercial => constants.ordinary_rate,
        IrapSector::Concessionaire => constants.concessionaire_rate,
        IrapSector::IndustrialHolding => constants.industrial_holding_rate,
        IrapSector::BankOrFinancial => constants.bank_financial_rate,
        IrapSector::Insurance => constants.insurance_rate,
        IrapSector::Exempt => Rate::ZERO,
        IrapSector::Custom(r) => r,
    };
    let next_year_base_rate = match profile.irap_sector {
        IrapSector::BankOrFinancial => constants.next_year_bank_financial_rate,
        IrapSector::Insurance => constants.next_year_insurance_rate,
        _ => base_sector_rate,
    };

    let delta_decimal = Decimal::from(profile.regional_irap_delta_bps) / Decimal::from(10_000);
    let applied_rate =
        Rate::from_fraction((base_sector_rate.decimal() + delta_decimal).max(Decimal::ZERO));
    let advance_rate =
        Rate::from_fraction((next_year_base_rate.decimal() + delta_decimal).max(Decimal::ZERO));

    let deductible_seasonal = input
        .seasonal_staff_cost
        .mul_rate(constants.seasonal_worker_deductible_share)
        .round_cents();
    // External professional VAT director invoices are ordinary B7 service expenses in `A - B`,
    // whereas INAIL + permanent/seasonal employee costs are Art. 11 D.Lgs. 446/1997 labor deductions.
    let art11_employee_deductions =
        input.inail_contributions + input.permanent_staff_cost + deductible_seasonal;

    // Cost valuation rule:
    // - Corporations (`Srl`, `Spa`, `TransparentSrl`): Art. 5 D.Lgs. 446/1997 civil accounting costs.
    // - Commercial partnerships (`PartnershipSnc`, `PartnershipSas`): Art. 5-bis, c. 1 D.Lgs. 446/1997
    //   natural TUIR fiscal cost deductibility, unless `partnership_irap_art5_option` (Art. 5-bis, c. 2) is enabled.
    // - Professional associations (`ProfessionalAssociation`): Art. 8 D.Lgs. 446/1997 TUIR fiscal costs.
    let use_accounting_costs = match profile.entity_kind {
        CorporateEntityKind::Srl
        | CorporateEntityKind::Spa
        | CorporateEntityKind::TransparentSrl => true,
        CorporateEntityKind::PartnershipSnc | CorporateEntityKind::PartnershipSas => {
            profile.partnership_irap_art5_option
        }
        CorporateEntityKind::ProfessionalAssociation => false,
    };
    let partial_cost_deduction = if use_accounting_costs {
        cost_adjustments.accounting_total
    } else {
        cost_adjustments.fiscal_deductible_total
    };

    let mut gross_vpn = input.revenue
        - input.deductible_operating_costs
        - partial_cost_deduction
        - input.depreciation
        - vat_invoiced_director_cost;

    if profile.entity_kind != CorporateEntityKind::ProfessionalAssociation {
        // Financial / insurance IRAP margin rules:
        // - Art. 6, c. 9 D.Lgs. 446/1997 (`IndustrialHolding`): +100% interest income - 96% interest expense.
        // - Art. 6, c. 1 D.Lgs. 446/1997 & L. 199/2025 art. 1 cc. 135–136 (`BankOrFinancial`):
        //   +100% interest income - 96% (2016 & 2026) / 100% (2017..=2025) interest expense.
        // - Art. 7, c. 2 D.Lgs. 446/1997 (`Insurance`): +100% interest income - 96% interest expense.
        let sector_interest_ded_rate = match profile.irap_sector {
            IrapSector::IndustrialHolding => Some(constants.holding_interest_expense_deductible_share),
            IrapSector::BankOrFinancial => Some(constants.bank_interest_expense_deductible_share),
            IrapSector::Insurance => Some(constants.insurance_interest_expense_deductible_share),
            _ => None,
        };
        if let Some(int_ded_rate) = sector_interest_ded_rate {
            let ded_int = input
                .interest_expense
                .max_amount(Money::ZERO)
                .mul_rate(int_ded_rate)
                .round_cents();
            gross_vpn = gross_vpn + input.interest_income.max_amount(Money::ZERO) - ded_int;
        }
    }

    let raw_vpn = gross_vpn - art11_employee_deductions;

    let lump_sum_deduction = compute_irap_lump_sum_deduction(
        gross_vpn,
        raw_vpn,
        profile.entity_kind.is_corporation(),
        input.active_months,
        constants,
    );

    let mut taxable_base = raw_vpn.saturating_sub_zero(lump_sum_deduction);
    if let Some(shell) = shell_company {
        if shell.is_non_operative {
            taxable_base = taxable_base.max_amount(shell.minimum_irap_base);
        }
    }

    let net_tax = taxable_base.mul_rate(applied_rate).round_cents();
    let advance_reference_tax = taxable_base.mul_rate(advance_rate).round_cents();

    // Dual IRES / Business Income Deduction (Circ. AdE 8/E/2013):
    // 1) Analytical labor share (D.L. 201/2011 art. 2): cash_irap_paid * min(non_deducted_labor / taxable_base, 1)
    // 2) Forfait 10% share when net passive interest > 0 (D.L. 185/2008 art. 6): cash_irap_paid * 10%
    let (analytical_labor_ires_deduction, flat_interest_ires_deduction, total_deductible) =
        if cash_irap_paid.is_positive() {
            let labor_share = if non_deducted_labor_irap.is_positive() && taxable_base.is_positive()
            {
                let ratio = non_deducted_labor_irap
                    .min_amount(taxable_base)
                    .ratio_to(taxable_base);
                cash_irap_paid.mul_rate(ratio).round_cents()
            } else {
                Money::ZERO
            };
            let interest_share = if has_net_interest_expense {
                cash_irap_paid
                    .mul_rate(constants.flat_interest_ires_deduction_rate)
                    .round_cents()
            } else {
                Money::ZERO
            };
            let combined = (labor_share + interest_share).min_amount(cash_irap_paid);
            (labor_share, interest_share, combined)
        } else {
            (Money::ZERO, Money::ZERO, Money::ZERO)
        };

    IrapBreakdown {
        sector: profile.irap_sector,
        pre_lump_sum_vpn: raw_vpn,
        lump_sum_deduction,
        non_deducted_labor_cost: non_deducted_labor_irap,
        taxable_base,
        applied_rate,
        net_tax,
        advance_reference_tax,
        analytical_labor_ires_deduction,
        flat_interest_ires_deduction,
        total_deductible_from_income_tax: total_deductible,
    }
}

// Art. 11, cc. 4-bis & 4-bis.2, D.Lgs. 446/1997 (Modello IRAP Quadro IC righi IC64/IC68 & Quadro IP):
// 1) Degressive band thresholds (`180,759.91 € .. 180,999.91 €`) are tested against `gross_vpn`
//    (net production value BEFORE Art. 11 employee deductions), not post-deduction `raw_vpn`.
// 2) For tax periods shorter than 12 months (`1 <= active_months < 12`), BOTH the band upper thresholds
//    AND the deduction amounts are prorated to active months (`* active_months / 12`, c. 4-bis.2).
fn compute_irap_lump_sum_deduction(
    gross_vpn: Money,
    pre_deduction_vpn: Money,
    is_corporation: bool,
    active_months: u8,
    constants: &IrapConstants,
) -> Money {
    if !gross_vpn.is_positive() || !pre_deduction_vpn.is_positive() {
        return Money::ZERO;
    }
    let table = if is_corporation {
        &constants.corporation_lump_sum_deductions
    } else {
        &constants.partnership_lump_sum_deductions
    };

    let proration_months = (active_months > 0 && active_months < 12).then(|| Decimal::from(active_months));
    let mut selected_deduction = Money::ZERO;
    for (upper, amount) in constants.deduction_band_uppers.iter().zip(table.iter()) {
        let effective_upper = match proration_months {
            Some(m) => Money::from_decimal(upper.decimal() * m / Decimal::from(12)).round_cents(),
            None => *upper,
        };
        if gross_vpn <= effective_upper {
            selected_deduction = match proration_months {
                Some(m) => {
                    Money::from_decimal(amount.decimal() * m / Decimal::from(12)).round_cents()
                }
                None => *amount,
            };
            break;
        }
    }

    selected_deduction.min_amount(pre_deduction_vpn)
}

#[allow(clippy::too_many_arguments)]
fn compute_rol_and_interest(
    year: i32,
    profile: &CorporateProfile,
    input: &CorporateInput,
    cost_adjustments: &CostAdjustmentBreakdown,
    total_staff_and_inail: Money,
    total_director_company_cost: Money,
    constants: &IresConstants,
    ledger: &mut CorporateLedger,
) -> RolBreakdown {
    // Art. 96 TUIR 30% ROL regime applies to corporate IRES subjects excluding:
    // - Banks & financial intermediaries (Art. 96, c. 12 TUIR; 96% cap in 2016 per L. 208/2015 and in 2026
    //   per L. 199/2025 art. 1 cc. 133–134; 100% in 2017..=2025),
    // - Insurance companies (Art. 96, c. 13 TUIR: 96% cap across 2016..=2026).
    let applies_art96 = profile.entity_kind.is_corporation()
        && profile.irap_sector != IrapSector::BankOrFinancial
        && profile.irap_sector != IrapSector::Insurance;

    if !applies_art96 {
        let exp = input.interest_expense.max_amount(Money::ZERO);
        let inc = input.interest_income.max_amount(Money::ZERO);
        let ded_share = if profile.entity_kind.is_corporation() {
            match profile.irap_sector {
                IrapSector::BankOrFinancial => constants.bank_interest_deductible_share,
                IrapSector::Insurance => constants.insurance_interest_deductible_share,
                _ => Rate::ONE_HUNDRED_PERCENT,
            }
        } else {
            Rate::ONE_HUNDRED_PERCENT
        };
        let ded_exp = exp.mul_rate(ded_share).round_cents();
        return RolBreakdown {
            fiscal_rol: Money::ZERO,
            current_rol_capacity: Money::ZERO,
            active_interest_pool: inc,
            passive_interest_pool: exp,
            deducted_against_interest_income: ded_exp.min_amount(inc),
            deducted_against_current_rol: Money::ZERO,
            deducted_against_prior_rol_fifo: Money::ZERO,
            total_deductible_interest: ded_exp,
            net_interest_adjustment: exp - ded_exp,
        };
    }

    let default_rol = if constants.accounting_rol_regime {
        // 2016..=2018 Accounting ROL (civil A - B + B10a/b depreciation & finance-lease principal).
        let acc_vehicle_depr_and_lease: Money = input
            .partially_deductible_costs
            .iter()
            .map(|item| match *item {
                BusinessCostItem::OwnedVehicle {
                    purchase_cost,
                    depreciation_rate,
                    ..
                } => purchase_cost
                    .max_amount(Money::ZERO)
                    .mul_rate(depreciation_rate)
                    .round_cents(),
                BusinessCostItem::LeasedVehicle {
                    annual_lease_principal,
                    ..
                } => annual_lease_principal.max_amount(Money::ZERO),
                _ => Money::ZERO,
            })
            .sum();
        let non_depr_acc_partial = cost_adjustments
            .accounting_total
            .saturating_sub_zero(acc_vehicle_depr_and_lease);
        (input.revenue
            - input.deductible_operating_costs
            - non_depr_acc_partial
            - total_staff_and_inail
            - input.imu_paid_instrumental
            - input.non_deductible_writedowns_and_provisions
            - total_director_company_cost)
            .max_amount(Money::ZERO)
    } else {
        // 2019..=2026 Fiscal ROL (D.Lgs. 142/2018): items measured at TUIR tax-recognized values.
        let non_depr_partial_fiscal = cost_adjustments
            .fiscal_deductible_total
            .saturating_sub_zero(cost_adjustments.rol_addback_depreciation_and_lease);
        let deductible_imu = input
            .imu_paid_instrumental
            .max_amount(Money::ZERO)
            .mul_rate(constants.imu_deductible_rate)
            .round_cents();
        (input.revenue
            - input.deductible_operating_costs
            - non_depr_partial_fiscal
            - total_staff_and_inail
            - deductible_imu
            - total_director_company_cost)
            .max_amount(Money::ZERO)
    };
    let fiscal_rol = input
        .fiscal_rol_override
        .unwrap_or(default_rol)
        .max_amount(Money::ZERO);
    let current_rol_capacity = fiscal_rol
        .mul_rate(constants.rol_deductibility_rate)
        .round_cents();

    // Purge expired ROL buckets.
    ledger.rol_carryovers.retain(|r| r.is_usable_in(year));

    let curr_exp = input.interest_expense.max_amount(Money::ZERO);
    let curr_inc = input.interest_income.max_amount(Money::ZERO);
    let passive_pool = curr_exp + ledger.excess_interest_expense.max_amount(Money::ZERO);
    let active_pool = if constants.accounting_rol_regime {
        curr_inc
    } else {
        curr_inc + ledger.excess_interest_income.max_amount(Money::ZERO)
    };
    let rol_expiry = if constants.accounting_rol_regime {
        i32::MAX
    } else {
        year + constants.rol_carryover_years
    };

    let (
        deducted_vs_inc,
        used_curr_rol,
        used_prior_rol,
        total_deductible,
    ) = if passive_pool <= active_pool {
        ledger.excess_interest_income = if constants.accounting_rol_regime {
            Money::ZERO
        } else {
            active_pool - passive_pool
        };
        ledger.excess_interest_expense = Money::ZERO;
        if current_rol_capacity.is_positive() {
            ledger.rol_carryovers.push(RolCarryover {
                origin_year: year,
                residual: current_rol_capacity,
                expiry_year: rol_expiry,
            });
        }
        (passive_pool, Money::ZERO, Money::ZERO, passive_pool)
    } else {
        let excess = passive_pool - active_pool;
        ledger.excess_interest_income = Money::ZERO;

        let used_curr = excess.min_amount(current_rol_capacity);
        let rem_after_curr = excess - used_curr;

        if current_rol_capacity > used_curr {
            ledger.rol_carryovers.push(RolCarryover {
                origin_year: year,
                residual: current_rol_capacity - used_curr,
                expiry_year: rol_expiry,
            });
        }

        let used_prior = if rem_after_curr.is_positive() {
            consume_rol_fifo(year, rem_after_curr, &mut ledger.rol_carryovers)
        } else {
            Money::ZERO
        };

        ledger.excess_interest_expense = rem_after_curr - used_prior;
        let total_ded = active_pool + used_curr + used_prior;
        (active_pool, used_curr, used_prior, total_ded)
    };

    let net_interest_adjustment = curr_exp - total_deductible;

    RolBreakdown {
        fiscal_rol,
        current_rol_capacity,
        active_interest_pool: active_pool,
        passive_interest_pool: passive_pool,
        deducted_against_interest_income: deducted_vs_inc,
        deducted_against_current_rol: used_curr_rol,
        deducted_against_prior_rol_fifo: used_prior_rol,
        total_deductible_interest: total_deductible,
        net_interest_adjustment,
    }
}

fn consume_rol_fifo(year: i32, needed: Money, basket: &mut Vec<RolCarryover>) -> Money {
    basket.sort_by_key(|r| r.origin_year);
    let mut remaining = needed;
    let mut consumed = Money::ZERO;

    for slot in basket.iter_mut() {
        if !remaining.is_positive() {
            break;
        }
        if !slot.is_usable_in(year) {
            continue;
        }
        let take = slot.residual.min_amount(remaining);
        slot.residual = slot.residual - take;
        remaining = remaining - take;
        consumed = consumed + take;
    }

    basket.retain(|r| r.is_usable_in(year));
    consumed
}

fn compute_tuir_adjustments(
    entity_kind: CorporateEntityKind,
    input: &CorporateInput,
    cost_adjustments: &CostAdjustmentBreakdown,
    rol: &RolBreakdown,
    irap: &IrapBreakdown,
    ires_constants: &IresConstants,
) -> (Money, Money) {
    let clean_imu = input.imu_paid_instrumental.max_amount(Money::ZERO);
    let deductible_imu = clean_imu.mul_rate(ires_constants.imu_deductible_rate).round_cents();
    let non_deductible_imu = clean_imu.saturating_sub_zero(deductible_imu);

    let mut upward = cost_adjustments.upward_adjustment
        + input
            .non_deductible_writedowns_and_provisions
            .max_amount(Money::ZERO)
        + non_deductible_imu;
    let mut downward = irap.total_deductible_from_income_tax;

    if rol.net_interest_adjustment.is_positive() {
        upward = upward + rol.net_interest_adjustment;
    } else if rol.net_interest_adjustment.is_negative() {
        downward = downward + (-rol.net_interest_adjustment);
    }

    if entity_kind.is_corporation() {
        // Art. 89 c. 2 & Art. 87 TUIR: 95% exemption on qualifying dividends and PEX gains;
        // Art. 101 c. 1 TUIR: 100% non-deductibility of PEX capital losses.
        let div_exempt = input
            .qualifying_dividends_received
            .max_amount(Money::ZERO)
            .mul_rate(ires_constants.pex_exempt_share)
            .round_cents();
        let pex_gain_exempt = input
            .pex_capital_gains
            .max_amount(Money::ZERO)
            .mul_rate(ires_constants.pex_exempt_share)
            .round_cents();
        downward = downward + div_exempt + pex_gain_exempt;
        upward = upward + input.pex_capital_losses.max_amount(Money::ZERO);
    } else if matches!(
        entity_kind,
        CorporateEntityKind::PartnershipSnc | CorporateEntityKind::PartnershipSas
    ) {
        // Art. 58 & 59 TUIR: 58.14% taxable -> 41.86% exempt for commercial partnerships.
        let exempt_rate = Rate::from_fraction(
            Rate::ONE_HUNDRED_PERCENT.decimal()
                - ires_constants.partnership_pex_taxable_share.decimal(),
        );
        let div_exempt = input
            .qualifying_dividends_received
            .max_amount(Money::ZERO)
            .mul_rate(exempt_rate)
            .round_cents();
        let pex_gain_exempt = input
            .pex_capital_gains
            .max_amount(Money::ZERO)
            .mul_rate(exempt_rate)
            .round_cents();
        downward = downward + div_exempt + pex_gain_exempt;
        let non_ded_pex_loss = input
            .pex_capital_losses
            .max_amount(Money::ZERO)
            .mul_rate(exempt_rate)
            .round_cents();
        upward = upward + non_ded_pex_loss;
    }

    (upward, downward)
}

fn is_within_startup_loss_window(
    year: i32,
    incorporation_year: Option<i32>,
    new_productive_activity: bool,
    startup_periods: i32,
) -> bool {
    if !new_productive_activity {
        return false;
    }
    match incorporation_year {
        Some(inc_year) if startup_periods > 0 => year >= inc_year && (year - inc_year) < startup_periods,
        _ => false,
    }
}

#[allow(clippy::too_many_arguments)]
fn compute_ires(
    profile: &CorporateProfile,
    input: &CorporateInput,
    accounting_profit_before_tax: Money,
    upward_adjustments: Money,
    downward_adjustments: Money,
    fiscal_income_before_losses: Money,
    is_startup_period: bool,
    shell_company: Option<&ShellCompanyBreakdown>,
    constants: &IresConstants,
    ledger: &mut CorporateLedger,
) -> IresBreakdown {
    let shell_min_income = shell_company
        .filter(|s| s.is_non_operative)
        .map_or(Money::ZERO, |s| s.minimum_presumed_income);
    let is_shell = shell_company.is_some_and(|s| s.is_non_operative);

    if !profile.entity_kind.is_opaque_ires() {
        // Transparent entities (TransparentSrl, SNC, SAS, Studio Associato):
        // - Standard IRES is 0% (income passes through to members under Art. 5 / Art. 115–116 TUIR).
        // - Note: TransparentSrl can still consume prior opaque SRL losses before imputing positive income.
        // - Exception (D.L. 138/2011 art. 2, cc. 36-quinquies–36-septies & Circ. AdE n. 7/E/2013):
        //   a non-operative (`is_shell`) TransparentSrl MUST autonomously liquidate and pay the 10.50%
        //   shell-company IRES surtax at entity level, while still imputing `net_base` to shareholders!
        let (ordinary_used, startup_used, net_base) =
            if profile.entity_kind == CorporateEntityKind::TransparentSrl
                && fiscal_income_before_losses.is_positive()
            {
                consume_corporate_losses(
                    fiscal_income_before_losses,
                    shell_min_income,
                    constants,
                    ledger,
                )
            } else {
                let base = if is_shell {
                    fiscal_income_before_losses.max_amount(shell_min_income)
                } else {
                    fiscal_income_before_losses
                };
                (Money::ZERO, Money::ZERO, base)
            };

        let is_transparent_srl_shell =
            profile.entity_kind == CorporateEntityKind::TransparentSrl && is_shell;
        let applied_rate = if is_transparent_srl_shell {
            constants.shell_company_surtax_rate
        } else {
            Rate::ZERO
        };
        let gross_tax = if is_transparent_srl_shell {
            net_base
                .max_amount(Money::ZERO)
                .mul_rate(applied_rate)
                .round_cents()
        } else {
            Money::ZERO
        };
        let net_tax =
            gross_tax.saturating_sub_zero(input.ires_tax_credits.max_amount(Money::ZERO));

        return IresBreakdown {
            accounting_profit_before_tax,
            upward_adjustments,
            downward_adjustments,
            fiscal_income_before_losses,
            ordinary_losses_used: ordinary_used,
            startup_losses_used: startup_used,
            taxable_base: net_base,
            applied_rate,
            premiale_applied: false,
            shell_surtax_applied: is_transparent_srl_shell,
            gross_tax,
            net_tax,
            withholding_taxes_credited: Money::ZERO,
            advance_reference_tax: net_tax,
        };
    }

    // Opaque SRL / SPA:
    let (ordinary_losses_used, startup_losses_used, taxable_base) =
        if fiscal_income_before_losses.is_negative() {
            let loss = -fiscal_income_before_losses;
            if is_startup_period {
                ledger.startup_ires_losses = ledger.startup_ires_losses + loss;
            } else {
                ledger.ordinary_ires_losses = ledger.ordinary_ires_losses + loss;
            }
            (Money::ZERO, Money::ZERO, shell_min_income)
        } else if fiscal_income_before_losses.is_positive() {
            consume_corporate_losses(
                fiscal_income_before_losses,
                shell_min_income,
                constants,
                ledger,
            )
        } else {
            (Money::ZERO, Money::ZERO, shell_min_income)
        };

    // Determine IRES rate: 34.50% shell company vs 20% 2025 IRES Premiale vs 24% standard.
    let premiale_eligible = !is_shell
        && constants.premiale_rate.is_some()
        && match input.ires_premiale_check.as_ref() {
            Some(check) => check.is_eligible(constants),
            None => profile.ires_premiale_requested,
        };

    let applied_rate = if is_shell {
        Rate::from_fraction(
            constants.standard_rate.decimal() + constants.shell_company_surtax_rate.decimal(),
        )
    } else if let Some(prem_rate) = constants.premiale_rate.filter(|_| premiale_eligible) {
        prem_rate
    } else {
        constants.standard_rate
    };

    // Art. 79 & Art. 80 TUIR, Art. 2425 voce 20 c.c., Modello Redditi SC Quadro RN righi RN11–RN17:
    // - `net_tax` (`RN11`) is actual corporate IRES expense after entity tax credits (`ires_tax_credits`),
    //   governing civil P&L post-tax profit and distributable dividends.
    // - `withholding_taxes_credited` (`RN14`) are prepayments deducted at Saldo liquidation and from `RN17`
    //   (`advance_reference_tax`), NOT a reduction of corporate IRES expense!
    let gross_tax = taxable_base.mul_rate(applied_rate).round_cents();
    let entity_credits = input.ires_tax_credits.max_amount(Money::ZERO);
    let withholding_taxes_credited = input.client_withholding_taxes.max_amount(Money::ZERO);
    let net_tax = gross_tax.saturating_sub_zero(entity_credits);

    // L. 207/2024 art. 1 c. 443: when 20% IRES Premiale applies in 2025, next-year 2026 historical
    // IRES advance (`RN17`) MUST be calculated on virtual 24% ordinary IRES net of credits & withholdings!
    let advance_gross_base = if premiale_eligible {
        taxable_base.mul_rate(constants.standard_rate).round_cents()
    } else {
        gross_tax
    };
    let advance_reference_tax =
        advance_gross_base.saturating_sub_zero(entity_credits + withholding_taxes_credited);

    IresBreakdown {
        accounting_profit_before_tax,
        upward_adjustments,
        downward_adjustments,
        fiscal_income_before_losses,
        ordinary_losses_used,
        startup_losses_used,
        taxable_base,
        applied_rate,
        premiale_applied: premiale_eligible,
        shell_surtax_applied: is_shell,
        gross_tax,
        net_tax,
        withholding_taxes_credited,
        advance_reference_tax,
    }
}

/// Optimal Art. 84 TUIR loss offset (*Circ. AdE 53/E/2011 & 25/E/2012 par. 5.8*):
/// 1) Consumes `80%`-capped ordinary losses FIRST (computed on gross taxable income `G`),
/// 2) Consumes `100%`-uncapped startup losses SECOND on the remaining `20%+` slice,
///
/// Never drops below any `shell_min_income` floor (*L. 724/1994 art. 30 c. 3*).
fn consume_corporate_losses(
    gross_income: Money,
    shell_min_income: Money,
    constants: &IresConstants,
    ledger: &mut CorporateLedger,
) -> (Money, Money, Money) {
    if gross_income <= shell_min_income {
        return (Money::ZERO, Money::ZERO, shell_min_income);
    }
    let offsettable_above_shell = gross_income - shell_min_income;
    let cap_80 = gross_income
        .mul_rate(constants.ordinary_loss_offset_cap)
        .round_cents()
        .min_amount(offsettable_above_shell);

    let used_80 = ledger
        .ordinary_ires_losses
        .max_amount(Money::ZERO)
        .min_amount(cap_80);
    ledger.ordinary_ires_losses = ledger.ordinary_ires_losses.saturating_sub_zero(used_80);

    let remaining_offsettable = offsettable_above_shell - used_80;
    let used_100 = ledger
        .startup_ires_losses
        .max_amount(Money::ZERO)
        .min_amount(remaining_offsettable);
    ledger.startup_ires_losses = ledger.startup_ires_losses.saturating_sub_zero(used_100);

    let net_base = gross_income - used_80 - used_100;
    (used_80, used_100, net_base)
}

/// Optimal Art. 8, c. 3 TUIR carried-forward partner loss offset (*L. 145/2018 art. 1 cc. 23–26*
/// & *Circ. AdE n. 8/E del 10 aprile 2019*):
/// 1) Consumes `80%`-capped (`2018..=2026`) or `100%`-capped (`2016..=2017`) ordinary partner losses FIRST,
/// 2) Consumes `100%`-uncapped startup partner losses (*Art. 84, c. 2 TUIR*) SECOND on the residual slice.
fn consume_partner_losses(
    partner_name: &str,
    positive_biz_income: Money,
    constants: &IresConstants,
    ledger: &mut CorporateLedger,
) -> (Money, Money) {
    if !positive_biz_income.is_positive() {
        return (Money::ZERO, Money::ZERO);
    }
    let cap_ord = positive_biz_income
        .mul_rate(constants.partnership_loss_offset_cap)
        .round_cents();
    let avail_ord = ledger
        .partner_ordinary_losses
        .get(partner_name)
        .copied()
        .unwrap_or(Money::ZERO)
        .max_amount(Money::ZERO);
    let used_ord = avail_ord.min_amount(cap_ord);
    let rem_ord = avail_ord.saturating_sub_zero(used_ord);
    if rem_ord.is_positive() {
        ledger
            .partner_ordinary_losses
            .insert(partner_name.to_owned(), rem_ord);
    } else {
        ledger.partner_ordinary_losses.remove(partner_name);
    }

    let rem_income = positive_biz_income - used_ord;
    let avail_start = ledger
        .partner_startup_losses
        .get(partner_name)
        .copied()
        .unwrap_or(Money::ZERO)
        .max_amount(Money::ZERO);
    let used_start = avail_start.min_amount(rem_income);
    let rem_start = avail_start.saturating_sub_zero(used_start);
    if rem_start.is_positive() {
        ledger
            .partner_startup_losses
            .insert(partner_name.to_owned(), rem_start);
    } else {
        ledger.partner_startup_losses.remove(partner_name);
    }

    let total_used = used_ord + used_start;
    (total_used, positive_biz_income - total_used)
}

fn record_partner_loss_carryforward(
    partner_name: &str,
    carry: Money,
    is_startup_period: bool,
    ledger: &mut CorporateLedger,
) {
    if !carry.is_positive() {
        return;
    }
    let target_map = if is_startup_period {
        &mut ledger.partner_startup_losses
    } else {
        &mut ledger.partner_ordinary_losses
    };
    let prev = target_map
        .get(partner_name)
        .copied()
        .unwrap_or(Money::ZERO)
        .max_amount(Money::ZERO);
    target_map.insert(partner_name.to_owned(), prev + carry);
}

/// Reconciles provisional payroll IRPEF (*Art. 24 D.P.R. 600/1973*) across directors linked to the
/// same physical shareholder so `sum(linked_dir.personal_irpef.net_tax)` never exceeds `unified_net_tax`.
fn reconcile_linked_directors_irpef(
    directors: &mut [DirectorBreakdown],
    linked_indices: &[usize],
    unified_net_tax: Money,
) -> Money {
    let raw_sum: Money = linked_indices
        .iter()
        .filter_map(|&idx| directors[idx].personal_irpef.as_ref().map(|ir| ir.net_tax))
        .sum();
    if raw_sum <= unified_net_tax {
        return raw_sum;
    }

    // Shareholder deductions or horizontal losses lowered total Quadro RN IRPEF below provisional
    // payroll IRPEF: cap linked directors' net_tax pro-rata so total member tax equals `unified_net_tax`.
    let mut allocated = Money::ZERO;
    for (pos, &idx) in linked_indices.iter().enumerate() {
        let new_net = if pos + 1 == linked_indices.len() {
            unified_net_tax.saturating_sub_zero(allocated)
        } else if raw_sum.is_positive() {
            let orig = directors[idx]
                .personal_irpef
                .as_ref()
                .map_or(Money::ZERO, |ir| ir.net_tax);
            unified_net_tax.mul_rate(orig.ratio_to(raw_sum)).round_cents()
        } else {
            Money::ZERO
        };
        if let Some(ir) = directors[idx].personal_irpef.as_mut() {
            ir.net_tax = new_net;
        }
        directors[idx].net_cash_to_director = directors[idx]
            .gross_fee
            .saturating_sub_zero(directors[idx].director_inps_share)
            .saturating_sub_zero(new_net);
        allocated = allocated + new_net;
    }
    allocated
}

fn collect_linked_director_data(
    sh_idx: usize,
    role: ShareholderRole,
    director_specs: &[DirectorCompensation],
    directors: &[DirectorBreakdown],
) -> (Vec<usize>, Money, u16) {
    if matches!(role, ShareholderRole::CorporateHolding { .. }) {
        return (Vec::new(), Money::ZERO, 0);
    }
    let mut indices = Vec::new();
    let mut total_taxable = Money::ZERO;
    let mut total_days: u32 = 0;
    for (d_idx, spec) in director_specs.iter().enumerate() {
        if !spec.invoiced_via_professional_vat && spec.linked_shareholder_index == Some(sh_idx) {
            indices.push(d_idx);
            let d = &directors[d_idx];
            total_taxable = total_taxable + d.gross_fee.saturating_sub_zero(d.director_inps_share);
            total_days += u32::from(spec.work_days);
        }
    }
    let clamped_days = total_days.min(365) as u16;
    (indices, total_taxable, clamped_days)
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn compute_shareholders(
    year: i32,
    profile: &CorporateProfile,
    input: &CorporateInput,
    ires: &IresBreakdown,
    net_profit_after_entity_taxes: Money,
    distributed_dividends: Money,
    is_startup_period: bool,
    is_shell: bool,
    director_specs: &[DirectorCompensation],
    directors: &mut [DirectorBreakdown],
    irpef_brackets: &[IrpefBracket],
    irpef_credits: &IrpefCreditConstants,
    ss_constants: &SocialSecurityConstants,
    ires_constants: &IresConstants,
    ledger: &mut CorporateLedger,
) -> (Vec<ShareholderBreakdown>, Money) {
    if profile.shareholders.is_empty() {
        return (Vec::new(), Money::ZERO);
    }

    let mut total_shareholder_actual_tax = Money::ZERO;

    if profile.entity_kind.is_opaque_ires() {
        let breakdowns = profile
            .shareholders
            .iter()
            .enumerate()
            .map(|(sh_idx, sh)| {
                let gross_div = distributed_dividends.mul_rate(sh.profit_share).round_cents();
                let dividend_tax = match sh.role {
                    ShareholderRole::CorporateHolding { pex_eligible: true } => {
                        let taxable_share = Rate::from_fraction(
                            Rate::ONE_HUNDRED_PERCENT.decimal()
                                - ires_constants.pex_exempt_share.decimal(),
                        );
                        gross_div
                            .mul_rate(taxable_share)
                            .round_cents()
                            .mul_rate(ires_constants.standard_rate)
                            .round_cents()
                    }
                    ShareholderRole::CorporateHolding {
                        pex_eligible: false,
                    } => gross_div.mul_rate(ires_constants.standard_rate).round_cents(),
                    _ => gross_div
                        .mul_rate(ires_constants.individual_dividend_withholding_rate)
                        .round_cents(),
                };

                let other_biz = sh.other_business_income.max_amount(Money::ZERO);
                let other_ov = sh.other_overall_income.max_amount(Money::ZERO);

                let social_security = match sh.role {
                    ShareholderRole::WorkingShareholder {
                        fund,
                        inps_discount,
                        pre_1996_seniority,
                    } => {
                        let srl_base = match profile.inps_srl_base_policy {
                            InpsSrlBasePolicy::InpsCircularPrassi => ires
                                .taxable_base
                                .max_amount(Money::ZERO)
                                .mul_rate(sh.profit_share)
                                .round_cents(),
                            InpsSrlBasePolicy::CassazioneDistributedOnly => gross_div,
                        };
                        let settings = SocialSecuritySettings {
                            fund,
                            inps_discount,
                            other_mandatory_coverage: false,
                            pre_1996_seniority,
                        };
                        Some(compute_social_security(
                            ss_constants,
                            &settings,
                            srl_base + other_biz,
                            Money::ZERO,
                            false,
                        ))
                    }
                    _ => None,
                };

                let (linked_dirs, linked_dir_taxable, dir_days) =
                    collect_linked_director_data(sh_idx, sh.role, director_specs, directors);
                let sh_has_own_irpef_items = other_biz.is_positive()
                    || other_ov.is_positive()
                    || sh.deducted_contributions.is_positive()
                    || !sh.tax_credits.is_empty();

                // Art. 3, Art. 8 & Art. 13 TUIR: unify progressive IRPEF across linked director fees
                // and any personal non-dividend IRPEF income/deductions/credits held by the shareholder.
                let (prior_losses_used, personal_irpef, sh_incremental_irpef) =
                    if !matches!(sh.role, ShareholderRole::CorporateHolding { .. })
                        && (sh_has_own_irpef_items || linked_dirs.len() > 1)
                    {
                        let (used_prior, net_other_biz) =
                            consume_partner_losses(&sh.name, other_biz, ires_constants, ledger);
                        let unified_gross = net_other_biz + other_ov + linked_dir_taxable;
                        let mut all_credits = Vec::with_capacity(sh.tax_credits.len() + 1);
                        if linked_dir_taxable.is_positive() {
                            all_credits.push(TaxCredit::employment_income_for_year(
                                year,
                                unified_gross,
                                dir_days,
                                true,
                            ));
                        }
                        all_credits.extend_from_slice(&sh.tax_credits);
                        let effective_credits =
                            apply_irpef_credit_rules(&all_credits, unified_gross, irpef_credits);
                        let irpef = compute_irpef(
                            irpef_brackets,
                            unified_gross,
                            Money::ZERO,
                            sh.deducted_contributions.max_amount(Money::ZERO),
                            &effective_credits,
                        );
                        let dir_irpef_sum = reconcile_linked_directors_irpef(
                            directors,
                            &linked_dirs,
                            irpef.net_tax,
                        );
                        let incr = irpef.net_tax.saturating_sub_zero(dir_irpef_sum);
                        (used_prior, Some(irpef), incr)
                    } else {
                        (Money::ZERO, None, Money::ZERO)
                    };

                total_shareholder_actual_tax =
                    total_shareholder_actual_tax + dividend_tax + sh_incremental_irpef;

                let out_of_pocket_ss = social_security.as_ref().map_or(Money::ZERO, |s| {
                    s.total_due.saturating_sub_zero(s.client_billed_integrative)
                });
                let net_val = (gross_div + other_biz + other_ov)
                    - dividend_tax
                    - sh_incremental_irpef
                    - out_of_pocket_ss;

                ShareholderBreakdown {
                    name: sh.name.clone(),
                    profit_share: sh.profit_share,
                    role: sh.role,
                    gross_dividend: gross_div,
                    dividend_tax,
                    imputed_transparent_income: Money::ZERO,
                    imputed_transparent_loss: Money::ZERO,
                    loss_absorbed_current_year: Money::ZERO,
                    prior_partner_losses_used: prior_losses_used,
                    partner_loss_carryforward: Money::ZERO,
                    personal_irpef,
                    net_personal_irpef_after_withholdings: sh_incremental_irpef,
                    personal_withholding_tax_credit: Money::ZERO,
                    social_security,
                    net_after_tax_and_contributions: net_val,
                }
            })
            .collect();
        return (breakdowns, total_shareholder_actual_tax);
    }

    // Transparent Entity Imputation (TransparentSrl, PartnershipSnc, PartnershipSas, ProfessionalAssociation):
    let entity_result = ires.taxable_base;
    let allocated_losses = if entity_result.is_negative() && !is_shell {
        allocate_transparent_losses(
            profile.entity_kind,
            -entity_result,
            &profile.shareholders,
            is_startup_period,
            ledger,
        )
    } else {
        vec![Money::ZERO; profile.shareholders.len()]
    };

    let breakdowns = profile
        .shareholders
        .iter()
        .enumerate()
        .zip(allocated_losses)
        .map(|((sh_idx, sh), imputed_loss)| {
            let imputed_income = if entity_result.is_positive() {
                entity_result.mul_rate(sh.profit_share).round_cents()
            } else {
                Money::ZERO
            };

            let other_biz = sh.other_business_income.max_amount(Money::ZERO);
            let other_ov = sh.other_overall_income.max_amount(Money::ZERO);
            let (linked_dirs, linked_dir_taxable, dir_days) =
                collect_linked_director_data(sh_idx, sh.role, director_specs, directors);

            let (loss_absorbed, prior_losses_used, loss_carryforward, unified_irpef_gross, net_biz_for_corp) =
                if profile.entity_kind == CorporateEntityKind::ProfessionalAssociation {
                    // Art. 8, c. 1 TUIR: Studio Associato losses offset overall IRPEF income 100% horizontally
                    // (including linked director assimilated-employment fees), with 0-year carryforward!
                    let pool = imputed_income + other_biz + other_ov + linked_dir_taxable;
                    let absorbed = imputed_loss.min_amount(pool);
                    (
                        absorbed,
                        Money::ZERO,
                        Money::ZERO,
                        pool - absorbed,
                        (imputed_income + other_biz).saturating_sub_zero(absorbed),
                    )
                } else {
                    // Art. 8, c. 3 TUIR & Circ. AdE n. 8/E del 10 aprile 2019 (SNC, SAS, TransparentSrl):
                    // 1) Same-year business/participation losses offset other business income of the SAME
                    //    tax period at 100% (uncapped!).
                    // 2) Only unabsorbed excess (`carry`) is carried forward in `CorporateLedger`, where
                    //    subsequent periods apply the 80% cap (ordinary) or 100% (startup).
                    let biz_pool = imputed_income + other_biz;
                    let absorbed = imputed_loss.min_amount(biz_pool);
                    let carry = imputed_loss - absorbed;
                    record_partner_loss_carryforward(&sh.name, carry, is_startup_period, ledger);

                    let rem_biz = biz_pool - absorbed;
                    let (used_prior, net_biz) =
                        consume_partner_losses(&sh.name, rem_biz, ires_constants, ledger);
                    (
                        absorbed,
                        used_prior,
                        carry,
                        net_biz + other_ov + linked_dir_taxable,
                        net_biz,
                    )
                };

            // Member social security:
            let social_security = match sh.role {
                ShareholderRole::GeneralPartner {
                    fund,
                    inps_discount,
                    pre_1996_seniority,
                }
                | ShareholderRole::WorkingShareholder {
                    fund,
                    inps_discount,
                    pre_1996_seniority,
                } => {
                    let enterprise_ss_base = (imputed_income + other_biz)
                        .saturating_sub_zero(imputed_loss)
                        .saturating_sub_zero(prior_losses_used);
                    let settings = SocialSecuritySettings {
                        fund,
                        inps_discount,
                        other_mandatory_coverage: false,
                        pre_1996_seniority,
                    };
                    Some(compute_social_security(
                        ss_constants,
                        &settings,
                        enterprise_ss_base,
                        Money::ZERO,
                        false,
                    ))
                }
                ShareholderRole::ProfessionalAssociate { fund } => {
                    let pro_quota_turnover = input
                        .revenue
                        .max_amount(Money::ZERO)
                        .mul_rate(sh.profit_share)
                        .round_cents();
                    let settings = SocialSecuritySettings::new(fund);
                    Some(compute_social_security(
                        ss_constants,
                        &settings,
                        imputed_income,
                        pro_quota_turnover,
                        false,
                    ))
                }
                ShareholderRole::IndividualInvestor
                | ShareholderRole::LimitedPartner { .. }
                | ShareholderRole::CorporateHolding { .. } => None,
            };

            // Personal progressive IRPEF (or corporate IRES if a CorporateHolding holds a transparent stake):
            // Art. 22 & Art. 5, c. 3 / Art. 115, c. 3 TUIR: client withholdings pass through pro-quota.
            let pro_quota_withholding = input
                .client_withholding_taxes
                .max_amount(Money::ZERO)
                .mul_rate(sh.profit_share)
                .round_cents();

            let (
                personal_irpef,
                net_irpef_after_wh,
                wh_credit,
                corp_partner_tax,
                actual_member_tax,
            ) = match sh.role {
                ShareholderRole::CorporateHolding { .. } => {
                    let gross_corp_tax = net_biz_for_corp
                        .mul_rate(ires_constants.standard_rate)
                        .round_cents();
                    let net_due = gross_corp_tax.saturating_sub_zero(pro_quota_withholding);
                    let credit = pro_quota_withholding.saturating_sub_zero(gross_corp_tax);
                    (None, Money::ZERO, credit, net_due, gross_corp_tax)
                }
                _ => {
                    let mut all_credits = Vec::with_capacity(sh.tax_credits.len() + 1);
                    if linked_dir_taxable.is_positive() {
                        // Art. 50, c. 1, lett. c-bis & Art. 13 TUIR: assimilated-employment credit
                        // tested against unified gross *Reddito Complessivo*!
                        all_credits.push(TaxCredit::employment_income_for_year(
                            year,
                            unified_irpef_gross,
                            dir_days,
                            true,
                        ));
                    }
                    all_credits.extend_from_slice(&sh.tax_credits);

                    // Art. 16-ter TUIR & L. 199/2025 art. 1 c. 4: high-income credit caps are tested on
                    // gross *Reddito Complessivo* (`unified_irpef_gross`) BEFORE Art. 10 deductions!
                    let effective_credits =
                        apply_irpef_credit_rules(&all_credits, unified_irpef_gross, irpef_credits);
                    let irpef = compute_irpef(
                        irpef_brackets,
                        unified_irpef_gross,
                        Money::ZERO,
                        sh.deducted_contributions.max_amount(Money::ZERO),
                        &effective_credits,
                    );
                    let dir_irpef_sum = reconcile_linked_directors_irpef(
                        directors,
                        &linked_dirs,
                        irpef.net_tax,
                    );
                    let sh_incremental_tax = irpef.net_tax.saturating_sub_zero(dir_irpef_sum);
                    let net_after_wh =
                        sh_incremental_tax.saturating_sub_zero(pro_quota_withholding);
                    let credit = pro_quota_withholding.saturating_sub_zero(sh_incremental_tax);
                    (
                        Some(irpef),
                        net_after_wh,
                        credit,
                        Money::ZERO,
                        sh_incremental_tax,
                    )
                }
            };

            total_shareholder_actual_tax = total_shareholder_actual_tax + actual_member_tax;

            let out_of_pocket_ss = social_security.as_ref().map_or(Money::ZERO, |s| {
                s.total_due.saturating_sub_zero(s.client_billed_integrative)
            });

            // Economic share of real post-IRAP / post-entity-surtax civil profit (`net_profit_after_entity_taxes`),
            // respecting civil limited liability for SAS `LimitedPartner` (Art. 2313 c.c.) and `TransparentSrl` (Art. 2462 c.c.).
            let raw_pro_quota_entity = net_profit_after_entity_taxes
                .mul_rate(sh.profit_share)
                .round_cents();
            let pro_quota_entity_economic = if raw_pro_quota_entity.is_negative() {
                match sh.role {
                    ShareholderRole::LimitedPartner { capital_share } => {
                        raw_pro_quota_entity.max_amount(-capital_share.max_amount(Money::ZERO))
                    }
                    _ if profile.entity_kind == CorporateEntityKind::TransparentSrl => {
                        match sh.net_equity_share {
                            Some(eq) => raw_pro_quota_entity.max_amount(-eq.max_amount(Money::ZERO)),
                            None => raw_pro_quota_entity,
                        }
                    }
                    _ => raw_pro_quota_entity,
                }
            } else {
                raw_pro_quota_entity
            };

            let net_val = (pro_quota_entity_economic + other_biz + other_ov)
                - actual_member_tax
                - out_of_pocket_ss;

            ShareholderBreakdown {
                name: sh.name.clone(),
                profit_share: sh.profit_share,
                role: sh.role,
                gross_dividend: Money::ZERO,
                dividend_tax: corp_partner_tax,
                imputed_transparent_income: imputed_income,
                imputed_transparent_loss: imputed_loss,
                loss_absorbed_current_year: loss_absorbed,
                prior_partner_losses_used: prior_losses_used,
                partner_loss_carryforward: loss_carryforward,
                personal_irpef,
                net_personal_irpef_after_withholdings: net_irpef_after_wh,
                personal_withholding_tax_credit: wh_credit,
                social_security,
                net_after_tax_and_contributions: net_val,
            }
        })
        .collect();

    (breakdowns, total_shareholder_actual_tax)
}

/// Allocates a transparent entity's fiscal loss `total_loss > 0` across members:
/// - `TransparentSrl` (*Art. 116 TUIR*): caps each shareholder's loss at `net_equity_share` (when set),
///   retaining any unimputed excess inside the SRL's [`CorporateLedger`]!
/// - `PartnershipSas` (*Art. 8, c. 2 TUIR* & *AdE Ris. 152/E/2001*): caps each `LimitedPartner` (*accomandante*)
///   at `capital_share`, and reallocates `100%` of the excess pro-rata across `GeneralPartner`s (*accomandatari*)!
/// - `PartnershipSnc` / `ProfessionalAssociation`: straight pro-quota `total_loss * profit_share`.
fn allocate_transparent_losses(
    entity_kind: CorporateEntityKind,
    total_loss: Money,
    shareholders: &[Shareholder],
    is_startup_period: bool,
    ledger: &mut CorporateLedger,
) -> Vec<Money> {
    if entity_kind == CorporateEntityKind::TransparentSrl {
        let mut allocated = Vec::with_capacity(shareholders.len());
        let mut retained_in_srl = Money::ZERO;
        for sh in shareholders {
            let theo = total_loss.mul_rate(sh.profit_share).round_cents();
            let capped = match sh.net_equity_share {
                Some(eq) => theo.min_amount(eq.max_amount(Money::ZERO)),
                None => theo,
            };
            retained_in_srl = retained_in_srl + (theo - capped);
            allocated.push(capped);
        }
        if retained_in_srl.is_positive() {
            if is_startup_period {
                ledger.startup_ires_losses = ledger.startup_ires_losses + retained_in_srl;
            } else {
                ledger.ordinary_ires_losses = ledger.ordinary_ires_losses + retained_in_srl;
            }
        }
        return allocated;
    }

    if entity_kind == CorporateEntityKind::PartnershipSas {
        let mut allocated = vec![Money::ZERO; shareholders.len()];
        let mut excess_from_limited = Money::ZERO;
        let mut general_indices = Vec::new();
        let mut general_share_sum = Decimal::ZERO;

        for (idx, sh) in shareholders.iter().enumerate() {
            let theo = total_loss.mul_rate(sh.profit_share).round_cents();
            match sh.role {
                ShareholderRole::LimitedPartner { capital_share } => {
                    let cap = capital_share.max_amount(Money::ZERO);
                    let allowed = theo.min_amount(cap);
                    allocated[idx] = allowed;
                    excess_from_limited = excess_from_limited + (theo - allowed);
                }
                ShareholderRole::GeneralPartner { .. } => {
                    allocated[idx] = theo;
                    general_indices.push(idx);
                    general_share_sum += sh.profit_share.decimal();
                }
                _ => {
                    allocated[idx] = theo;
                }
            }
        }

        if excess_from_limited.is_positive()
            && !general_indices.is_empty()
            && !general_share_sum.is_zero()
        {
            let mut distributed_excess = Money::ZERO;
            for (pos, &g_idx) in general_indices.iter().enumerate() {
                let add = if pos + 1 == general_indices.len() {
                    excess_from_limited - distributed_excess
                } else {
                    let weight = Rate::from_fraction(
                        shareholders[g_idx].profit_share.decimal() / general_share_sum,
                    );
                    excess_from_limited.mul_rate(weight).round_cents()
                };
                allocated[g_idx] = allocated[g_idx] + add;
                distributed_excess = distributed_excess + add;
            }
        }
        return allocated;
    }

    shareholders
        .iter()
        .map(|sh| total_loss.mul_rate(sh.profit_share).round_cents())
        .collect()
}

//! Compile-time Italian statutory constants across the **10+ year window `2016..=2026`**:
//! - Progressive *IRPEF* brackets: 5 brackets (`2016..=2021`), 4 brackets (`2022..=2023`),
//!   3 brackets (`2024..=2025`), and 2026 `33%` middle bracket (*L. 199/2025*)
//! - *IRPEF* credit traceability (`2020+` *L. 160/2019*), *Art. 15 c. 3-bis* `120k..240k €` phase-out,
//!   and flat high-income cuts (`-260 €` in 2024 > `50k €`; `-440 €` in 2026 > `200k €`)
//! - Flat-rate (*Regime Forfettario*) ATECO-specific caps (`25k..50k €` in `2016..=2018`),
//!   `65,000 €` (`2019..=2022`), and `85,000 €` + `100,000 €` immediate retroactive exit (`2023..=2026`)
//! - Official *INPS* circulars (`2016..=2026`) for Artisans, Merchants, *Gestione Separata*, and Directors,
//!   plus private professional *Casse* and supplementary pension caps (`5,164.57 €` -> `5,300.00 €` in 2026)
//! - Financial investments (*Quadri RT, Crypto 2,000 € franchise in 2023–2024 -> 26% 2025 -> 33% 2026,
//!   RM, RL, RW & IVAFE 0.20% -> 0.40% black-list from 2024*)
//! - Corporate & partnership taxation (*IRES* `27.50%` in 2016 -> `24.00%` in `2017..=2026` + 2025 `20%`
//!   *IRES Premiale*, *IRAP* incl. 2026 bank/insurance hike, instrumental *IMU* deductibility `20% -> 50% -> 60% -> 100%`,
//!   accounting *ROL* `2016..=2018` vs 5-year fiscal *ROL* `2019..=2026`, *Società di Comodo* pre-2024 vs
//!   halved `2024..=2026` coefficients, and *TUIR* fuel `2018+` & hospitality/rep `2025+` traceability)
//! - VAT (*IVA*) rates, objective detractability, periodic *LIPE* thresholds (`25.82 €` in `2016..=2023` ->
//!   `100.00 €` + Dec 16 stop in `2024..=2026`), `1%` quarterly interest, and `88%` Dec 27 *Acconto IVA*
//! - *Saldo e Acconto* thresholds & historical `40%/60%` (`2016..=2017`), `90%` transitional (`2018->2019`),
//!   and `50%/50%` *ISA/Forfettario* (`2019..=2026`) splits

use crate::error::{Result, TaxError};
use crate::money::{Money, Rate};

/// Earliest calendar tax year with built-in statutory constants (`2016`).
pub const MIN_SUPPORTED_YEAR: i32 = 2016;
/// Latest calendar tax year with finalized annual statutory & *INPS* circular constants (`2026`).
pub const LATEST_FINALIZED_YEAR: i32 = 2026;
/// Maximum forward forecast horizon beyond [`LATEST_FINALIZED_YEAR`] (`+1` year = `2027`;
/// `2028+` returns [`TaxError::UnsupportedYear`] because `2027` has not yet concluded).
pub const MAX_FORECAST_YEARS_AHEAD: i32 = 1;
/// Latest calendar tax year accepted by [`YearConstants::for_year`] (`2027` = `LATEST_FINALIZED_YEAR + 1`).
pub const MAX_SUPPORTED_YEAR: i32 = LATEST_FINALIZED_YEAR + MAX_FORECAST_YEARS_AHEAD;

/// Single progressive *IRPEF* bracket (`upper_bound == None` denotes the top unbounded bracket).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IrpefBracket {
    /// Upper income bound of this bracket (`None` for the top bracket).
    pub upper_bound: Option<Money>,
    /// Marginal tax rate applied to the slice of income inside this bracket.
    pub rate: Rate,
}

/// Year-specific *IRPEF* tax credit traceability and high-income sterilization rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IrpefCreditConstants {
    /// Whether `19%` *Art. 15 TUIR* credits require traceable payment (`false` in `2016..=2019`,
    /// `true` from `2020` onwards per *L. 160/2019 art. 1 cc. 679–680*, except NHS/drugs/medical devices).
    pub require_traceable_19pct: bool,
    /// Whether the linear `120,000 € .. 240,000 €` *Art. 15, c. 3-bis TUIR* credit phase-out is active
    /// (`false` in `2016..=2019`, `true` in `2020..=2026`, exempting healthcare).
    pub phaseout_120k_240k_active: bool,
    /// Optional overall-income threshold triggering a flat credit reduction (`Some(50,000 €)` in `2024`,
    /// `Some(200,000 €)` in `2026`, `None` in other years).
    pub flat_cut_income_threshold: Option<Money>,
    /// Flat credit reduction subtracted above `flat_cut_income_threshold` (`260 €` in `2024`, `440 €` in `2026`).
    pub flat_cut_amount: Money,
}

/// Statutory parameters for the Italian flat-rate regime (*Regime Forfettario*, *L. 190/2014*).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlatRateConstants {
    /// Standard substitute tax rate (`15%`).
    pub ordinary_rate: Rate,
    /// Reduced startup substitute tax rate (`5%`).
    pub startup_rate: Rate,
    /// Number of tax years the startup rate applies (`5`).
    pub startup_years: i32,
    /// Default annual revenue cap (`65,000 €` in `2019..=2022`; `85,000 €` in `2023..=2026`;
    /// fallback `30,000 €` in `2016..=2018` when `sector_revenue_caps` is consulted per sector).
    pub revenue_cap: Money,
    /// Optional ATECO-sector-specific revenue caps active in `2016..=2018` (*L. 208/2015 art. 1 c. 112*),
    /// ordered `[FoodIndustry, WholesaleAndRetail, StreetVendingFood, StreetVendingOther,
    /// ConstructionAndRealEstate, CommerceIntermediaries, HospitalityAndRestaurants, Professional, OtherActivities]`.
    pub sector_revenue_caps: Option<[Money; 9]>,
    /// Immediate same-year retroactive disqualification threshold (`None` in `2016..=2022`;
    /// `Some(100,000 €)` in `2023..=2026` per *L. 197/2022* / *Art. 1 c. 71 L. 190/2014*).
    pub immediate_exit_cap: Option<Money>,
    /// Maximum concurrent gross employment/pension income allowed (`Some(30,000 €)` in `2016..=2018` &
    /// `2020..=2024`; `None` in `2019`; `Some(35,000 €)` in `2025..=2026`).
    pub employment_income_cap: Option<Money>,
}

/// Statutory parameters for *INPS Artigiani* and *INPS Commercianti* (*IVS* schemes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InpsIvsConstants {
    /// Total *IVS* rate (`23.10% -> 24.00%` Artisans; `23.19% -> 24.09% -> 24.48%` Merchants).
    pub base_rate: Rate,
    /// Pure pension *IVS* component (`23.10%` 2016, `23.55%` 2017, `24.00%` `2018..=2026`).
    pub pure_ivs_rate: Rate,
    /// Minimum pensionable income (*minimale*) subject to fixed quarterly contributions.
    pub minimum_income: Money,
    /// Maximum pensionable income (*massimale*) for workers with pre-1996 seniority.
    pub cap_pre_1996: Money,
    /// Maximum pensionable income (*massimale*) for workers enrolled from 1996 onwards.
    pub cap_post_1996: Money,
    /// Income threshold above which the `+1%` surcharge rate applies.
    pub surcharge_threshold: Money,
    /// Additional surcharge rate above `surcharge_threshold` (`1%`).
    pub surcharge_rate: Rate,
    /// Optional contribution discount granted to *forfettario* taxpayers (`35%`).
    pub flat_rate_discount: Rate,
    /// Optional contribution discount for pensioners aged 65+ or eligible 2025 first-time enrollees (`50%`).
    pub fifty_percent_discount: Rate,
    /// Fixed annual maternity contribution (`7.44 €` = `0.62 €/month × 12`, *Art. 84 D.Lgs. 151/2001*;
    /// *Circ. INPS n. 38/2025* & *Circ. INPS n. 14/2026*), never reduced by `-35%` or `-50%` discounts
    /// (*Circ. INPS n. 29/2015 § 5* & *Circ. INPS n. 83/2025*).
    pub fixed_maternity_contribution: Money,
    /// Whether the 36-month `-50%` first-enrollment *IVS* discount (*L. 207/2024 art. 1 c. 186* &
    /// *Circ. INPS n. 83/2025*) is in force in this tax year (`false` in `2016..=2024`, `true` in `2025..=2026`).
    pub allow_2025_first_enrollment_discount: bool,
}

/// Statutory parameters for *INPS Gestione Separata* (freelancers without a dedicated *Cassa*).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InpsSeparateConstants {
    /// Full rate for uncovered *Partita IVA* freelancers (`27.72%` 2016, `25.72%` `2017..=2020`,
    /// `25.98%` 2021, `26.23%` `2022..=2023`, `26.07%` `2024..=2026`).
    pub full_rate: Rate,
    /// Reduced rate for pensioners or individuals with other mandatory coverage (`24.00%`).
    pub reduced_rate: Rate,
    /// Annual contribution ceiling (*massimale*).
    pub income_cap: Money,
    /// Minimum income for 12-month pension accreditation (*minimale di accredito*).
    pub accreditation_minimum: Money,
}

/// Single-rate social-security parameters with an optional ceiling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SingleRateFundConstants {
    /// Worker contribution rate.
    pub rate: Rate,
    /// Optional pensionable income ceiling.
    pub income_cap: Option<Money>,
}

/// Statutory parameters for a private professional fund (*Cassa Professionale*).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProfessionalFundConstants {
    /// Subjective contribution rate (*contributo soggettivo* on net/profitability income, deductible).
    pub subjective_rate: Rate,
    /// Integrative rate (*contributo integrativo* on gross turnover, billed to clients via *rivalsa*).
    pub integrative_rate: Rate,
    /// Minimum annual subjective contribution (100% deductible).
    pub minimum_subjective: Money,
    /// Minimum annual integrative contribution (unrecovered excess above `turnover * integrative_rate`
    /// is deductible per *AdE Ris. 69/E/2006*).
    pub minimum_integrative: Money,
    /// Fixed annual contribution (*Quota A*, e.g. *ENPAM*), 100% deductible.
    pub fixed_quota_a: Money,
    /// Initial slice of income already covered by `fixed_quota_a` before `subjective_rate` applies (*ENPAM*).
    pub quota_a_covered_income: Money,
    /// Optional ceiling on the ordinary subjective contribution base.
    pub income_cap: Option<Money>,
    /// Compulsory solidarity contribution rate applied to net professional income exceeding `income_cap`
    /// (`3.00%` *Cassa Forense* per *Art. 26 Reg. Unico*; `1.00%` *ENPAM Quota B* per *Art. 4 Reg. FPG*;
    /// `3.50%` *CIPAG* per *Tabella A Reg. Contribuzione*; `0%` *Inarcassa* / *CNPADC*; 100% deductible
    /// under *Art. 10, c. 1, lett. e TUIR*).
    pub excess_solidarity_rate: Rate,
}

/// Complete social-security parameter set for a tax year.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SocialSecurityConstants {
    /// *INPS Artigiani*.
    pub artisans: InpsIvsConstants,
    /// *INPS Commercianti*.
    pub merchants: InpsIvsConstants,
    /// *INPS Gestione Separata*.
    pub separate_scheme: InpsSeparateConstants,
    /// *INPS Coltivatori Diretti / IAP* (agriculture).
    pub agriculture: SingleRateFundConstants,
    /// *INPS FPLD / AGO* (private-sector employee share).
    pub employees_fpld: SingleRateFundConstants,
    /// *INPS Gestione Dipendenti Pubblici* (ex-INPDAP employee share).
    pub public_employees: SingleRateFundConstants,
    /// *INPS Fondo Spettacolo/Sport* (ex-ENPALS employee share).
    pub entertainment: SingleRateFundConstants,
    /// Annual deductibility ceiling for supplementary pension contributions (`5,164.57 €` in `2016..=2025`; `5,300.00 €` in 2026).
    pub complementary_deductibility_cap: Money,

    /// *Cassa Forense* (lawyers).
    pub cassa_forense: ProfessionalFundConstants,
    /// *Inarcassa* (engineers and architects).
    pub inarcassa: ProfessionalFundConstants,
    /// *ENPAM* (physicians).
    pub enpam: ProfessionalFundConstants,
    /// *CNPADC* (chartered accountants).
    pub cnpadc: ProfessionalFundConstants,
    /// *CIPAG* (surveyors).
    pub cipag: ProfessionalFundConstants,
    /// *ENPACL* (labour consultants).
    pub enpacl: ProfessionalFundConstants,
    /// *ENPAP* (psychologists).
    pub enpap: ProfessionalFundConstants,
    /// *ENPAB* (biologists).
    pub enpab: ProfessionalFundConstants,
}

/// Statutory parameters for financial investment taxation (*Quadri RT, RM, RL, RW*).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvestmentConstants {
    /// Standard substitute tax rate on capital gains and investment income (`26%`).
    pub standard_rate: Rate,
    /// Substitute tax rate on crypto-assets (*Quadro RT*: `26%` up to 2025, `33%` in 2026).
    pub crypto_rate: Rate,
    /// Annual statutory franchise (*franchigia*) on net crypto capital gains and carryforward losses
    /// (`2,000.00 €` in `2023..=2024` per *L. 197/2022 art. 1 c. 126* & *AdE FAQ 30/04/2025*; `0.00 €` otherwise).
    pub crypto_exemption_franchise: Money,
    /// Reduced rate on white-list sovereign/supranational bond coupons (`12.5%`).
    pub white_list_rate: Rate,
    /// Taxable-base inclusion ratio for white-list capital gains/losses (`48.08%`, yielding ~`12.5%` at `26%`).
    pub white_list_base_ratio: Rate,
    /// Conventional foreign withholding tax credit cap (`15%`, applicable to *Quadro RL* IRPEF income).
    pub foreign_credit_cap_rate: Rate,
    /// Standard proportional *IVAFE* rate on foreign financial assets (`0.20%`).
    pub ivafe_product_rate: Rate,
    /// Proportional *IVAFE* rate on financial assets held in black-list jurisdictions
    /// (`0.20%` in `2016..=2023`; `0.40%` from `2024..=2026` per *L. 213/2023 art. 1 c. 91*).
    pub ivafe_black_list_rate: Rate,
    /// Fixed annual *IVAFE* on foreign bank/deposit accounts (`34.20 €`).
    pub ivafe_fixed_account_tax: Money,
    /// Average-balance threshold triggering fixed *IVAFE* on foreign bank accounts (`5,000 €`).
    pub ivafe_account_threshold: Money,
    /// Peak-value threshold triggering *Quadro RW* monitoring on exempt foreign bank accounts (`15,000 €`).
    pub rw_bank_monitoring_threshold: Money,
    /// Number of subsequent tax years *Quadro RT* capital losses may be carried forward (`4`).
    pub loss_carryover_years: i32,
}

/// Statutory parameters for balance and advance payments (*Saldo e Acconto*).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdvanceConstants {
    /// Total historical advance rate for ordinary/non-ISA taxpayers (`100%` of reference tax).
    pub total_advance_rate: Rate,
    /// Total historical advance rate for *Forfettario* / *ISA* taxpayers (`100%` normally;
    /// `90%` in `year == 2018` for the transitional `2019` *D.L. 124/2019 art. 58 c. 2* `40% + 50%` advance).
    pub flat_rate_total_advance_rate: Rate,
    /// Whether *Forfettario* / *ISA* next-year advances use the `50% / 50%` (`<= 206 €` single Nov) regime
    /// (`false` in `2016..=2018` where `40%` June & `< 257.52 €` single Nov applied; `true` in `2019..=2026`).
    pub isa_uses_50_50_split: bool,
    /// Reference tax threshold at or below which NO advance is due (`51.65 €` individuals/SP; `20.66 €` SC).
    pub exemption_threshold: Money,
    /// First-installment share for `40%/60%` taxes (`40%` June).
    pub ordinary_first_share: Rate,
    /// Single-installment threshold for `40%/60%` taxes (`257.52 €` — below this, paid in November).
    pub ordinary_single_installment_threshold: Money,
    /// First-installment share for `50%/50%` *Forfettario* / *ISA* taxpayers (`50%` June).
    pub flat_rate_first_share: Rate,
    /// Single-installment ceiling for `50%/50%` *Forfettario* / *ISA* advances (`206.00 €`).
    pub flat_rate_single_installment_max: Money,
}

/// Statutory corporate income tax (*IRES*) and shareholder distribution parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IresConstants {
    /// Standard *IRES* rate (`27.50%` in `2016`; `24.00%` in `2017..=2026`, *Art. 77, c. 1 TUIR*).
    pub standard_rate: Rate,
    /// Reduced *IRES Premiale* rate (`Some(20%)` in **2025 only**, `None` in all other years).
    pub premiale_rate: Option<Rate>,
    /// Minimum share of 2024 accounting profit retained in an undistributable reserve (`80%`).
    pub premiale_min_profit_reserve_share: Rate,
    /// Minimum qualifying Transition 4.0/5.0 CAPEX share of reserved 2024 profit (`30%`).
    pub premiale_min_capex_of_reserve_share: Rate,
    /// Alternative minimum CAPEX share of 2023 net accounting profit (`24%`).
    pub premiale_min_capex_of_2023_profit_share: Rate,
    /// Absolute statutory floor for qualifying 4.0/5.0 CAPEX (`20,000.00 €`).
    pub premiale_min_capex_floor: Money,
    /// Minimum permanent-staff hiring increase vs 2024 average permanent workforce (`1%`, floor `1` hire).
    pub premiale_min_permanent_hire_rate: Rate,
    /// Additional *IRES* surtax applied to non-operative shell companies (`+10.50%` -> `38.00%` in 2016, `34.50%` in `2017..=2026`).
    pub shell_company_surtax_rate: Rate,
    /// Ordinary corporate prior-year tax loss offset ceiling (`80%`, *Art. 84, c. 1 TUIR*).
    pub ordinary_loss_offset_cap: Rate,
    /// Commercial partnership (*Art. 8, c. 3 TUIR*) ordinary business-loss offset cap (`100%` in `2016..=2017`, `80%` in `2018..=2026`).
    pub partnership_loss_offset_cap: Rate,
    /// Startup prior-year tax loss offset ceiling for the first 3 tax periods (`100%`, *Art. 84, c. 2 TUIR*).
    pub startup_loss_offset_cap: Rate,
    /// Number of initial tax periods from incorporation qualifying for uncapped startup losses (`3`).
    pub startup_loss_periods: i32,
    /// Net excess interest deductibility ceiling as a percentage of *ROL* (`30%`, *Art. 96 TUIR*).
    pub rol_deductibility_rate: Rate,
    /// Whether pre-ATAD accounting *ROL* rules apply (`true` in `2016..=2018`: accounting *ROL*, unlimited
    /// *ROL* carryover, zero active-interest carryover; `false` in `2019..=2026` per *D.Lgs. 142/2018*:
    /// fiscal *ROL*, 5-year *ROL* carryover, unlimited active-interest carryover).
    pub accounting_rol_regime: bool,
    /// Number of subsequent tax periods unused `30%` *ROL* may be carried forward (`5` in `2019..=2026`).
    pub rol_carryover_years: i32,
    /// Deductible share of passive interest for *IRES* in banks/financial intermediaries
    /// (`96%` in `2016` per *L. 208/2015*; `100%` in `2017..=2025` per *Art. 96, c. 12 TUIR*;
    /// **`96%` in `2026`** per *L. 199/2025 art. 1, cc. 133–134*).
    pub bank_interest_deductible_share: Rate,
    /// Deductible share of passive interest for *IRES* in insurance undertakings
    /// (`96%` across `2016..=2026` per *Art. 96, c. 13 TUIR*).
    pub insurance_interest_deductible_share: Rate,
    /// Share of cash *IMU* paid on instrumental real estate deductible from *IRES* / business income
    /// (`20%` in `2016..=2018`, `50%` in `2019`, `60%` in `2020..=2021`, `100%` in `2022..=2026`).
    pub imu_deductible_rate: Rate,
    /// Corporate *PEX* (*Art. 87*) & corporate dividend exclusion share (*Art. 89, c. 2*): `95%`.
    pub pex_exempt_share: Rate,
    /// Partnership (*SNC*/*SAS*) taxable inclusion share for dividends and *PEX* gains
    /// (`49.72%` in `2016..=2017`, `58.14%` in `2018..=2026` per *D.M. 26/05/2017*).
    pub partnership_pex_taxable_share: Rate,
    /// Final substitute withholding tax rate on dividends paid to non-entrepreneur individuals (`26%`).
    pub individual_dividend_withholding_rate: Rate,
    /// Corporate *IRES* *Saldo e Acconto* schedule (`20.66 €` exemption).
    pub advances: AdvanceConstants,
}

/// Statutory *IRAP* (*Imposta Regionale sulle Attività Produttive*, *D.Lgs. 446/1997*) parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IrapConstants {
    /// Ordinary baseline national *IRAP* rate (`3.90%`, *Art. 16, c. 1*).
    pub ordinary_rate: Rate,
    /// Public-works / non-motorway concessionaires baseline rate (`4.20%`, *Art. 16, c. 1-bis lett. a*).
    pub concessionaire_rate: Rate,
    /// Industrial holdings (*Art. 6, c. 9*) and *SIM/SGR/SICAV* rate (`4.65%`).
    pub industrial_holding_rate: Rate,
    /// Banks and financial intermediaries baseline rate (`4.65%` in `2016..=2025`; **`6.65%` in 2026**).
    pub bank_financial_rate: Rate,
    /// Next-year *IRAP* rate used for historical *acconto* recalculation on banks/financial intermediaries.
    pub next_year_bank_financial_rate: Rate,
    /// Insurance companies baseline rate (`5.90%` in `2016..=2025`; **`7.90%` in 2026**).
    pub insurance_rate: Rate,
    /// Next-year *IRAP* rate used for historical *acconto* recalculation on insurance undertakings.
    pub next_year_insurance_rate: Rate,
    /// Deductible share of eligible seasonal-worker costs (`70%`, *Art. 11, c. 4-octies*).
    pub seasonal_worker_deductible_share: Rate,
    /// Deductible share of passive interest for industrial holdings (`96%`, *Art. 6, c. 9*).
    pub holding_interest_expense_deductible_share: Rate,
    /// Deductible share of passive interest for *IRAP* in banks/financial intermediaries
    /// (`96%` in `2016`; `100%` in `2017..=2025` per *Art. 6, c. 1 & L. 208/2015*;
    /// **`96%` in `2026`** per *L. 199/2025 art. 1, cc. 135–136*).
    pub bank_interest_expense_deductible_share: Rate,
    /// Deductible share of passive interest for *IRAP* in insurance undertakings
    /// (`96%` across `2016..=2026` per *Art. 7, c. 2 D.Lgs. 446/1997*).
    pub insurance_interest_expense_deductible_share: Rate,
    /// Forfait *IRES* / *IRPEF* deduction rate on paid *IRAP* in the presence of net interest expense (`10%`).
    pub flat_interest_ires_deduction_rate: Rate,
    /// Four progressive *VPN* upper bounds for *Art. 11, c. 4-bis* lump-sum base deductions.
    pub deduction_band_uppers: [Money; 4],
    /// Lump-sum *IRAP* base deductions for corporations (`SRL`/`SPA`: `8,000 / 6,000 / 4,000 / 2,000 €`).
    pub corporation_lump_sum_deductions: [Money; 4],
    /// Lump-sum *IRAP* base deductions for partnerships & *Studi Associati* (`13,000 / 9,750 / 6,500 / 3,250 €`).
    pub partnership_lump_sum_deductions: [Money; 4],
}

/// Presumed revenue and minimum income coefficients for a shell-company asset bucket
/// (*Società di Comodo*, *L. 724/1994 art. 30*).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShellAssetCoefficients {
    /// Coefficient applied to 3-year average asset cost for the operativity test (*ricavi presunti*).
    pub revenue_rate: Rate,
    /// Coefficient applied to current-year asset cost for minimum taxable income (*reddito minimo*).
    pub income_rate: Rate,
}

/// Statutory shell-company (*Società non operative*) coefficients (`2016..=2023` full vs `2024..=2026` halved).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShellCompanyConstants {
    /// Shares, participations, financial instruments, and financing receivables.
    pub financial_participations: ShellAssetCoefficients,
    /// Ordinary real estate and building rights.
    pub ordinary_real_estate: ShellAssetCoefficients,
    /// Cadastral category `A/10` offices.
    pub office_a10_real_estate: ShellAssetCoefficients,
    /// Residential property acquired or revalued in the current or prior two years.
    pub recent_residential_real_estate: ShellAssetCoefficients,
    /// Real estate in municipalities with `< 1,000` inhabitants.
    pub small_municipality_real_estate: ShellAssetCoefficients,
    /// Non-instrumental ships and pleasure craft (`6.00%` rev / `4.75%` inc).
    pub ships: ShellAssetCoefficients,
    /// All other tangible and intangible fixed assets (`15.00%` rev / `12.00%` inc).
    pub other_fixed_assets: ShellAssetCoefficients,
}

/// Statutory *INPS Gestione Separata* parameters for corporate directors (*amministratori di società*).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DirectorConstants {
    /// Full *Gestione Separata* rate for directors without other mandatory coverage
    /// (`31.72%` 2016, `33.23%` 2017, `34.23%` `2018..=2021`, `35.03%` `2022..=2026`).
    pub uncovered_rate: Rate,
    /// Reduced *Gestione Separata* rate for covered directors / pensioners (`24.00%`).
    pub covered_rate: Rate,
    /// Annual contribution ceiling (*massimale*).
    pub income_cap: Money,
}

/// Statutory *TUIR* partial cost deductibility parameters (*Art. 164, 102 c. 9, 109 c. 5, 108 c. 2, 54-septies*).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CostDeductibilityConstants {
    /// Unassigned corporate vehicle deductibility rate (`20%`, *Art. 164, c. 1, lett. b*).
    pub vehicle_unassigned_rate: Rate,
    /// Purchase / financial-lease vehicle cost ceiling for unassigned cars (`18,075.99 €`).
    pub vehicle_unassigned_cost_cap: Money,
    /// Annual pure-hire (*noleggio*) ceiling for unassigned cars (`3,615.20 €`).
    pub vehicle_unassigned_hire_cap: Money,
    /// Employee mixed-use fringe-benefit vehicle deductibility rate (`70%`, uncapped).
    pub vehicle_employee_fringe_rate: Rate,
    /// Commercial agent / representative vehicle deductibility rate (`80%`).
    pub vehicle_agent_rate: Rate,
    /// Purchase / financial-lease vehicle cost ceiling for commercial agents (`25,822.84 €`).
    pub vehicle_agent_cost_cap: Money,
    /// Annual pure-hire (*noleggio*) ceiling for commercial agents (`5,164.57 €`).
    pub vehicle_agent_hire_cap: Money,
    /// Whether vehicle fuel/running expenses require traceable payment (`false` in `2016..=2017`;
    /// `true` from `2018..=2026` per *Art. 164 c. 1-bis TUIR* / *D.L. 79/2018*).
    pub require_fuel_traceability: bool,
    /// Telephony and electronic communication deductibility rate (`80%`, *Art. 102, c. 9*).
    pub telephony_rate: Rate,
    /// Hotel and restaurant hospitality deductibility rate (`75%`, *Art. 109, c. 5*).
    pub hospitality_rate: Rate,
    /// Whether domestic hospitality, representation expenses, and client gifts require traceable payment
    /// (`false` in `2016..=2024`; `true` from `2025..=2026` per *L. 207/2024 art. 1 c. 81* & *D.L. 84/2025*).
    pub require_hospitality_and_rep_traceability: bool,
    /// Unit-value threshold at or below which client gifts (*omaggi*) are `100%` deductible outside plafond (`50.00 €`).
    pub gift_exempt_unit_cap: Money,
    /// First characteristic-revenue band ceiling for representation expenses (`10,000,000.00 €`).
    pub rep_band_1_max: Money,
    /// Second characteristic-revenue band ceiling for representation expenses (`50,000,000.00 €`).
    pub rep_band_2_max: Money,
    /// Representation ceiling rate on the first `10,000,000 €` of revenues (`1.50%`).
    pub rep_rate_1: Rate,
    /// Representation ceiling rate on `(10,000,000 €, 50,000,000 €]` (`0.60%`).
    pub rep_rate_2: Rate,
    /// Representation ceiling rate above `50,000,000 €` (`0.40%`).
    pub rep_rate_3: Rate,
    /// Professional association (*Studio Associato*) representation cap on collected fees (`1.00%`).
    pub professional_rep_cap_rate: Rate,
    /// Professional association (*Studio Associato*) hospitality cap on collected fees (`2.00%`).
    pub professional_hospitality_cap_rate: Rate,
}

/// Complete corporate and partnership statutory constant bundle for a tax year.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CorporateConstants {
    /// Corporate income tax (*IRES*), *PEX*, *ROL*, *IMU*, and loss carryover rules.
    pub ires: IresConstants,
    /// Regional production tax (*IRAP*) sector rates and base deductions.
    pub irap: IrapConstants,
    /// Shell-company (*Società di Comodo*) operativity and minimum-income coefficients.
    pub shell_company: ShellCompanyConstants,
    /// Corporate director *INPS Gestione Separata* rates and caps.
    pub director: DirectorConstants,
    /// *TUIR* partial cost deductibility caps, percentages, and traceability gates.
    pub cost_deductibility: CostDeductibilityConstants,
}

/// Statutory payment-calendar regime for electronic-invoice virtual stamp duty
/// (*Imposta di bollo sulle fatture elettroniche*, *Art. 6 D.M. 17 giugno 2014*).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StampDutyScheduleRegime {
    /// **`2016..=2018`** (original *Art. 6, c. 2, D.M. 17 giugno 2014* before *D.M. 28 dicembre 2018*):
    /// single annual F24 payment within `120` days of fiscal-year close (`April 30`, or `April 29`
    /// when `year + 1` is a leap year) using tribute code **`2501`**.
    Annual120Days2501,
    /// **`2019..=2020`** (*D.M. 28 dicembre 2018* & *Risoluzione AdE n. 42/E del 9 febbraio 2019*):
    /// quarterly F24 payments due on the `20th` day following each quarter (`20/04`, `20/07`, `20/10`,
    /// `20/01` of `year + 1`) using codes **`2521`..`2524`** (with `250.00 €` Q1/Q1+Q2 deferral in `2020`
    /// per *Art. 26 D.L. 23/2020*).
    Quarterly20thDay,
    /// **`2021..=2027`** (*D.M. 4 dicembre 2020* amending *Art. 6, c. 2, D.M. 17 giugno 2014* &
    /// *Risoluzione AdE n. 42/E/2019*): quarterly F24 payments on `31/05` (`2521`), `30/09` (`2522`),
    /// `30/11` (`2523`), and the last day of February of `year + 1` (`28/02` or `29/02`, code `2524`),
    /// with cumulative Q1 -> `30/09` and Q1+Q2 -> `30/11` deferral up to `stamp_duty_deferral_threshold`
    /// (`250.00 €` in `2021..=2022`; `5,000.00 €` from `2023` per *Art. 3, c. 4, D.L. 73/2022*).
    ModernQuarterly,
}

/// Statutory Value-Added Tax (*IVA*, *D.P.R. 633/1972*) rates, objective detractability,
/// periodic *LIPE* thresholds, *Acconto IVA*, and electronic-invoice virtual stamp duty
/// (*Imposta di bollo sulle fatture elettroniche*, *D.P.R. 642/1972* & *D.M. 17 giugno 2014*).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VatConstants {
    /// Ordinary VAT rate (`22%`).
    pub standard_rate: Rate,
    /// Reduced VAT rate (`10%`).
    pub reduced_rate: Rate,
    /// Super-reduced Tabella A II-bis VAT rate (`5%`, active across `2016..=2026`).
    pub super_reduced_rate: Rate,
    /// Minimum Tabella A II VAT rate (`4%`).
    pub minimum_rate: Rate,
    /// Objective VAT detractability rate for mixed-use/unassigned passenger vehicles (`40%`, *Art. 19-bis1 lett. c*).
    pub mixed_vehicle_detractable_rate: Rate,
    /// Presumptive mixed-use mobile telephony VAT detractability rate (`50%`, *Art. 19, c. 4*).
    pub presumptive_telephony_detractable_rate: Rate,
    /// Minimum periodic *LIPE* payment threshold (`25.82 €` in `2016..=2023`;
    /// **`100.00 €` in `2024..=2026`** per *D.Lgs. 1/2024 art. 9*).
    pub periodic_payment_threshold: Money,
    /// Whether carried-over small periodic VAT debts (`<= 100.00 €`) must be settled at latest by December 16
    /// (`false` in `2016..=2023`; `true` in `2024..=2026` per *D.Lgs. 1/2024 art. 9*).
    pub december_16_small_debt_settlement: bool,
    /// Annual VAT return (*Quadro VX*) *de minimis* non-payment threshold (`10.33 €`).
    pub annual_balance_exemption_threshold: Money,
    /// Quarterly-by-option interest surcharge (`1.00%`, *Art. 7 D.P.R. 542/1999*).
    pub quarterly_interest_rate: Rate,
    /// Historical December 27 VAT advance rate (`88%`, *Art. 6 L. 405/1990*).
    pub advance_rate: Rate,
    /// Exemption floor below which NO December 27 VAT advance is due (`103.29 €`).
    pub advance_exemption_threshold: Money,
    /// Prior-year *volume d'affari* cap to opt for quarterly VAT in services/professions
    /// (`400,000 €` in `2016..=2022`; `500,000 €` in `2023..=2026` per *L. 197/2022*).
    pub quarterly_services_turnover_cap: Money,
    /// Prior-year *volume d'affari* cap to opt for quarterly VAT in goods/other sectors
    /// (`700,000 €` in `2016..=2022`; `800,000 €` in `2023..=2026` per *L. 197/2022*).
    pub quarterly_goods_turnover_cap: Money,
    /// Fixed virtual stamp-duty amount per VAT-exempt electronic invoice above threshold
    /// (`2.00 €`, *Art. 13, Nota 2-bis, Tariffa Parte I allegata al D.P.R. 642/1972*).
    pub stamp_duty_amount: Money,
    /// VAT-exempt invoice ceiling at or below which NO stamp duty applies (`77.47 €` — triggers strictly above `77.47 €`).
    pub stamp_duty_exemption_threshold: Money,
    /// Cumulative Q1 / Q1+Q2 stamp-duty deferral ceiling (`0.00 €` in `2016..=2019`; `250.00 €` in `2020..=2022`
    /// per *Art. 26 D.L. 23/2020* & *D.M. 4/12/2020*; **`5,000.00 €` in `2023..=2027`** per *Art. 3, c. 4, D.L. 73/2022*).
    pub stamp_duty_deferral_threshold: Money,
    /// Historical F24 calendar & tribute-code regime for electronic-invoice stamp duty.
    pub stamp_duty_schedule_regime: StampDutyScheduleRegime,
}

/// Complete compile-time statutory constant bundle for a single Italian tax year (`2016..=2027`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct YearConstants {
    /// Calendar tax year (`2016..=2027`).
    pub year: i32,
    /// `true` when `year > LATEST_FINALIZED_YEAR` (e.g. `2027` `+1` forecast year combining already-enacted
    /// multi-year provisions with `2026` *legislazione vigente* pre-ISTAT social-security thresholds).
    pub is_provisional_forecast: bool,
    /// Progressive *IRPEF* brackets.
    pub irpef_brackets: &'static [IrpefBracket],
    /// *IRPEF* tax credit traceability and high-income phase-out rules.
    pub irpef_credits: IrpefCreditConstants,
    /// Flat-rate (*forfettario*) constants.
    pub flat_rate: FlatRateConstants,
    /// Social-security (*INPS* and *Casse*) constants.
    pub social_security: SocialSecurityConstants,
    /// Financial investment tax constants.
    pub investments: InvestmentConstants,
    /// *Saldo e Acconto* schedule constants for individuals and partnerships.
    pub advances: AdvanceConstants,
    /// Corporate and partnership (*IRES*, *IRAP*, *PEX*, *ROL*, *TUIR* costs) constants.
    pub corporate: CorporateConstants,
    /// Value-Added Tax (*IVA*) and periodic liquidation constants.
    pub vat: VatConstants,
}

impl YearConstants {
    /// Returns the built-in statutory constants for any calendar tax year in **`2016..=2027`**
    /// (`2016..=2026` finalized + `2027` `+1` *legislazione vigente* forecast).
    ///
    /// # Errors
    ///
    /// Returns [`TaxError::UnsupportedYear`] if `year < 2016` or `year > 2027` (e.g. `2028+`,
    /// since `2027` has not yet concluded).
    pub const fn for_year(year: i32) -> Result<Self> {
        match year {
            2016 => Ok(CONSTANTS_2016),
            2017 => Ok(CONSTANTS_2017),
            2018 => Ok(CONSTANTS_2018),
            2019 => Ok(CONSTANTS_2019),
            2020 => Ok(CONSTANTS_2020),
            2021 => Ok(CONSTANTS_2021),
            2022 => Ok(CONSTANTS_2022),
            2023 => Ok(CONSTANTS_2023),
            2024 => Ok(CONSTANTS_2024),
            2025 => Ok(CONSTANTS_2025),
            2026 => Ok(CONSTANTS_2026),
            2027 => Ok(CONSTANTS_2027),
            _ => Err(TaxError::UnsupportedYear { year }),
        }
    }

    /// Resolves constants for `year` in `2016..=2027`, or projects [`CONSTANTS_2027`] forward with
    /// `is_provisional_forecast = true` when `year > MAX_SUPPORTED_YEAR` (useful for `year + 1`
    /// F24 advance calculations or explicit custom multi-year projections).
    ///
    /// # Errors
    ///
    /// Returns [`TaxError::UnsupportedYear`] only if `year < MIN_SUPPORTED_YEAR` (`< 2016`).
    pub const fn for_year_or_latest(year: i32) -> Result<Self> {
        if year < MIN_SUPPORTED_YEAR {
            return Err(TaxError::UnsupportedYear { year });
        }
        if year > MAX_SUPPORTED_YEAR {
            return Ok(Self {
                year,
                is_provisional_forecast: true,
                ..CONSTANTS_2027
            });
        }
        Self::for_year(year)
    }
}

// =============================================================================
// Deductions, Tax Credits & General Statutory Constants
// =============================================================================

/// Standard `19%` *IRPEF* tax credit rate (*Art. 15 TUIR*).
pub const STANDARD_CREDIT_RATE: Rate = Rate::from_percent(19);
/// Statutory franchise subtracted from gross healthcare expenses before applying `19%` (`129.11 €`).
pub const HEALTHCARE_FRANCHISE: Money = Money::from_cents(12_911);
/// High-income 2026 *IRPEF* credit sterilization threshold (`200,000 €`, *L. 199/2025 art. 1 c. 4*).
pub const HIGH_INCOME_2026_THRESHOLD: Money = Money::from_euros(200_000);
/// Flat *IRPEF* credit reduction above `200,000 €` in 2026 (`440.00 €`).
pub const HIGH_INCOME_2026_CREDIT_CUT: Money = Money::from_euros(440);

// =============================================================================
// Activity Sector Profitability Coefficients (ATECO — Regime Forfettario)
// =============================================================================

/// Food and beverage manufacturing profitability coefficient (`40%`).
pub const COEFF_FOOD_INDUSTRY: Rate = Rate::from_percent(40);
/// Wholesale and retail trade profitability coefficient (`40%`).
pub const COEFF_WHOLESALE_RETAIL: Rate = Rate::from_percent(40);
/// Food and beverage street-vending profitability coefficient (`40%`).
pub const COEFF_STREET_VENDING_FOOD: Rate = Rate::from_percent(40);
/// Non-food street-vending profitability coefficient (`54%`).
pub const COEFF_STREET_VENDING_OTHER: Rate = Rate::from_percent(54);
/// Construction and real-estate profitability coefficient (`86%`).
pub const COEFF_CONSTRUCTION_REAL_ESTATE: Rate = Rate::from_percent(86);
/// Trade intermediaries / agents profitability coefficient (`62%`).
pub const COEFF_COMMERCE_INTERMEDIARIES: Rate = Rate::from_percent(62);
/// Hospitality and restaurant services profitability coefficient (`40%`).
pub const COEFF_HOSPITALITY_RESTAURANTS: Rate = Rate::from_percent(40);
/// Professional, scientific, technical, IT/consulting, and healthcare coefficient (`78%`).
pub const COEFF_PROFESSIONAL: Rate = Rate::from_percent(78);
/// Other economic activities profitability coefficient (`67%`).
pub const COEFF_OTHER_ACTIVITIES: Rate = Rate::from_percent(67);

// =============================================================================
// Progressive IRPEF Bracket Slices (2016..=2026)
// =============================================================================

/// Progressive *IRPEF* brackets for **`2016..=2021`** (`23%`, `27%`, `38%`, `41%`, `43%`).
pub const IRPEF_BRACKETS_2016_2021: &[IrpefBracket] = &[
    IrpefBracket {
        upper_bound: Some(Money::from_euros(15_000)),
        rate: Rate::from_percent(23),
    },
    IrpefBracket {
        upper_bound: Some(Money::from_euros(28_000)),
        rate: Rate::from_percent(27),
    },
    IrpefBracket {
        upper_bound: Some(Money::from_euros(55_000)),
        rate: Rate::from_percent(38),
    },
    IrpefBracket {
        upper_bound: Some(Money::from_euros(75_000)),
        rate: Rate::from_percent(41),
    },
    IrpefBracket {
        upper_bound: None,
        rate: Rate::from_percent(43),
    },
];

/// Progressive *IRPEF* brackets for **`2022..=2023`** (`23%`, `25%`, `35%`, `43%` — *L. 234/2021*).
pub const IRPEF_BRACKETS_2022_2023: &[IrpefBracket] = &[
    IrpefBracket {
        upper_bound: Some(Money::from_euros(15_000)),
        rate: Rate::from_percent(23),
    },
    IrpefBracket {
        upper_bound: Some(Money::from_euros(28_000)),
        rate: Rate::from_percent(25),
    },
    IrpefBracket {
        upper_bound: Some(Money::from_euros(50_000)),
        rate: Rate::from_percent(35),
    },
    IrpefBracket {
        upper_bound: None,
        rate: Rate::from_percent(43),
    },
];

/// Progressive *IRPEF* brackets for **`2024..=2025`** (`23%`, `35%`, `43%` — *D.Lgs. 216/2023* & *L. 207/2024*).
pub const IRPEF_BRACKETS_2025: &[IrpefBracket] = &[
    IrpefBracket {
        upper_bound: Some(Money::from_euros(28_000)),
        rate: Rate::from_percent(23),
    },
    IrpefBracket {
        upper_bound: Some(Money::from_euros(50_000)),
        rate: Rate::from_percent(35),
    },
    IrpefBracket {
        upper_bound: None,
        rate: Rate::from_percent(43),
    },
];

/// Progressive *IRPEF* brackets for **2026** (`23%`, `33%`, `43%` — *L. 199/2025 art. 1 c. 3*).
pub const IRPEF_BRACKETS_2026: &[IrpefBracket] = &[
    IrpefBracket {
        upper_bound: Some(Money::from_euros(28_000)),
        rate: Rate::from_percent(23),
    },
    IrpefBracket {
        upper_bound: Some(Money::from_euros(50_000)),
        rate: Rate::from_percent(33),
    },
    IrpefBracket {
        upper_bound: None,
        rate: Rate::from_percent(43),
    },
];

// =============================================================================
// IRPEF Credit Rules, Forfettario Caps, Investments, Advances & VAT (2016..=2026)
// =============================================================================

const CREDITS_2016_2019: IrpefCreditConstants = IrpefCreditConstants {
    require_traceable_19pct: false,
    phaseout_120k_240k_active: false,
    flat_cut_income_threshold: None,
    flat_cut_amount: Money::ZERO,
};

const CREDITS_2020_2023_AND_2025: IrpefCreditConstants = IrpefCreditConstants {
    require_traceable_19pct: true,
    phaseout_120k_240k_active: true,
    flat_cut_income_threshold: None,
    flat_cut_amount: Money::ZERO,
};

const CREDITS_2024: IrpefCreditConstants = IrpefCreditConstants {
    require_traceable_19pct: true,
    phaseout_120k_240k_active: true,
    flat_cut_income_threshold: Some(Money::from_euros(50_000)),
    flat_cut_amount: Money::from_euros(260),
};

const CREDITS_2026: IrpefCreditConstants = IrpefCreditConstants {
    require_traceable_19pct: true,
    phaseout_120k_240k_active: true,
    flat_cut_income_threshold: Some(HIGH_INCOME_2026_THRESHOLD),
    flat_cut_amount: HIGH_INCOME_2026_CREDIT_CUT,
};

const SECTOR_CAPS_2016_2018: [Money; 9] = [
    Money::from_euros(45_000), // FoodIndustry
    Money::from_euros(50_000), // WholesaleAndRetail
    Money::from_euros(40_000), // StreetVendingFood
    Money::from_euros(30_000), // StreetVendingOther
    Money::from_euros(25_000), // ConstructionAndRealEstate
    Money::from_euros(25_000), // CommerceIntermediaries
    Money::from_euros(50_000), // HospitalityAndRestaurants
    Money::from_euros(30_000), // Professional
    Money::from_euros(30_000), // OtherActivities
];

const FLAT_RATE_2016_2018: FlatRateConstants = FlatRateConstants {
    ordinary_rate: Rate::from_percent(15),
    startup_rate: Rate::from_percent(5),
    startup_years: 5,
    revenue_cap: Money::from_euros(30_000),
    sector_revenue_caps: Some(SECTOR_CAPS_2016_2018),
    immediate_exit_cap: None,
    employment_income_cap: Some(Money::from_euros(30_000)),
};

const FLAT_RATE_2019: FlatRateConstants = FlatRateConstants {
    revenue_cap: Money::from_euros(65_000),
    sector_revenue_caps: None,
    immediate_exit_cap: None,
    employment_income_cap: None,
    ..FLAT_RATE_2016_2018
};

const FLAT_RATE_2020_2022: FlatRateConstants = FlatRateConstants {
    employment_income_cap: Some(Money::from_euros(30_000)),
    ..FLAT_RATE_2019
};

const FLAT_RATE_2023_2024: FlatRateConstants = FlatRateConstants {
    revenue_cap: Money::from_euros(85_000),
    immediate_exit_cap: Some(Money::from_euros(100_000)),
    ..FLAT_RATE_2020_2022
};

/// Standard flat-rate (*forfettario*) constants for **2025 & 2026** (`85k` cap, `100k` immediate exit, `35k` emp).
pub const FLAT_RATE_CONSTANTS: FlatRateConstants = FlatRateConstants {
    employment_income_cap: Some(Money::from_euros(35_000)),
    ..FLAT_RATE_2023_2024
};

/// Financial investment tax constants for **2025** (`26%` standard & crypto, `0.40%` black-list IVAFE).
pub const INVESTMENT_CONSTANTS_2025: InvestmentConstants = InvestmentConstants {
    standard_rate: Rate::from_percent(26),
    crypto_rate: Rate::from_percent(26),
    crypto_exemption_franchise: Money::ZERO,
    white_list_rate: Rate::from_bps(1_250),
    white_list_base_ratio: Rate::from_bps(4_808),
    foreign_credit_cap_rate: Rate::from_percent(15),
    ivafe_product_rate: Rate::from_bps(20),
    ivafe_black_list_rate: Rate::from_bps(40),
    ivafe_fixed_account_tax: Money::from_cents(3_420),
    ivafe_account_threshold: Money::from_euros(5_000),
    rw_bank_monitoring_threshold: Money::from_euros(15_000),
    loss_carryover_years: 4,
};

const INVESTMENT_CONSTANTS_2016_2022: InvestmentConstants = InvestmentConstants {
    ivafe_black_list_rate: Rate::from_bps(20),
    ..INVESTMENT_CONSTANTS_2025
};

const INVESTMENT_CONSTANTS_2023: InvestmentConstants = InvestmentConstants {
    crypto_exemption_franchise: Money::from_euros(2_000),
    ivafe_black_list_rate: Rate::from_bps(20),
    ..INVESTMENT_CONSTANTS_2025
};

const INVESTMENT_CONSTANTS_2024: InvestmentConstants = InvestmentConstants {
    crypto_exemption_franchise: Money::from_euros(2_000),
    ..INVESTMENT_CONSTANTS_2025
};

/// Financial investment tax constants for **2026** (`33%` crypto substitute tax per *L. 207/2024 & L. 199/2025*).
pub const INVESTMENT_CONSTANTS_2026: InvestmentConstants = InvestmentConstants {
    crypto_rate: Rate::from_percent(33),
    ..INVESTMENT_CONSTANTS_2025
};

/// Statutory *Saldo e Acconto* schedule constants (`2019..=2026` `50%/50%` ISA/Forfettario).
pub const ADVANCE_CONSTANTS: AdvanceConstants = AdvanceConstants {
    total_advance_rate: Rate::ONE_HUNDRED_PERCENT,
    flat_rate_total_advance_rate: Rate::ONE_HUNDRED_PERCENT,
    isa_uses_50_50_split: true,
    exemption_threshold: Money::from_cents(5_165),
    ordinary_first_share: Rate::from_percent(40),
    ordinary_single_installment_threshold: Money::from_cents(25_752),
    flat_rate_first_share: Rate::from_percent(50),
    flat_rate_single_installment_max: Money::from_euros(206),
};

const ADVANCE_CONSTANTS_2016_2017: AdvanceConstants = AdvanceConstants {
    isa_uses_50_50_split: false,
    ..ADVANCE_CONSTANTS
};

const ADVANCE_CONSTANTS_2018_FOR_2019: AdvanceConstants = AdvanceConstants {
    flat_rate_total_advance_rate: Rate::from_percent(90), // D.L. 124/2019 art. 58 c. 2: 40% June + 50% Nov = 90%
    isa_uses_50_50_split: false,
    ..ADVANCE_CONSTANTS
};

/// Corporate *IRES* / SC *IRAP* advance schedule (`2019..=2026`, `20.66 €` exemption).
pub const CORPORATE_ADVANCE_CONSTANTS: AdvanceConstants = AdvanceConstants {
    exemption_threshold: Money::from_cents(2_066),
    ..ADVANCE_CONSTANTS
};

const CORPORATE_ADVANCE_2016_2017: AdvanceConstants = AdvanceConstants {
    exemption_threshold: Money::from_cents(2_066),
    ..ADVANCE_CONSTANTS_2016_2017
};

const CORPORATE_ADVANCE_2018_FOR_2019: AdvanceConstants = AdvanceConstants {
    exemption_threshold: Money::from_cents(2_066),
    ..ADVANCE_CONSTANTS_2018_FOR_2019
};

/// VAT (*IVA*) & electronic-invoice stamp-duty constants for **`2024..=2027`**
/// (`100.00 €` periodic threshold & Dec 16 settlement, `500k`/`800k` caps, `5,000.00 €` bollo deferral).
pub const VAT_CONSTANTS_2024_2026: VatConstants = VatConstants {
    standard_rate: Rate::from_percent(22),
    reduced_rate: Rate::from_percent(10),
    super_reduced_rate: Rate::from_percent(5),
    minimum_rate: Rate::from_percent(4),
    mixed_vehicle_detractable_rate: Rate::from_percent(40),
    presumptive_telephony_detractable_rate: Rate::from_percent(50),
    periodic_payment_threshold: Money::from_euros(100),
    december_16_small_debt_settlement: true,
    annual_balance_exemption_threshold: Money::from_cents(1_033),
    quarterly_interest_rate: Rate::from_percent(1),
    advance_rate: Rate::from_percent(88),
    advance_exemption_threshold: Money::from_cents(10_329),
    quarterly_services_turnover_cap: Money::from_euros(500_000),
    quarterly_goods_turnover_cap: Money::from_euros(800_000),
    stamp_duty_amount: Money::from_euros(2),
    stamp_duty_exemption_threshold: Money::from_cents(7_747),
    stamp_duty_deferral_threshold: Money::from_euros(5_000),
    stamp_duty_schedule_regime: StampDutyScheduleRegime::ModernQuarterly,
};

const VAT_CONSTANTS_2023: VatConstants = VatConstants {
    periodic_payment_threshold: Money::from_cents(2_582),
    december_16_small_debt_settlement: false,
    ..VAT_CONSTANTS_2024_2026
};

/// `2021..=2022`: *D.M. 4 dicembre 2020* modern quarterly calendar (`31/05`, `30/09`, `30/11`, `28/02`)
/// with **`250.00 €`** Q1 / Q1+Q2 deferral threshold before *D.L. 73/2022* raised it to `5,000.00 €`.
const VAT_CONSTANTS_2021_2022: VatConstants = VatConstants {
    quarterly_services_turnover_cap: Money::from_euros(400_000),
    quarterly_goods_turnover_cap: Money::from_euros(700_000),
    stamp_duty_deferral_threshold: Money::from_euros(250),
    ..VAT_CONSTANTS_2023
};

/// `2020`: `20th`-day quarterly calendar (*D.M. 28/12/2018*) + `250.00 €` deferral (*Art. 26 D.L. 23/2020*).
const VAT_CONSTANTS_2020: VatConstants = VatConstants {
    stamp_duty_schedule_regime: StampDutyScheduleRegime::Quarterly20thDay,
    ..VAT_CONSTANTS_2021_2022
};

/// `2019`: `20th`-day quarterly calendar (*D.M. 28/12/2018* & *Ris. AdE 42/E/2019*) with `0.00 €` deferral.
const VAT_CONSTANTS_2019: VatConstants = VatConstants {
    stamp_duty_deferral_threshold: Money::ZERO,
    ..VAT_CONSTANTS_2020
};

/// `2016..=2018`: original *Art. 6 D.M. 17 giugno 2014* single annual F24 `2501` within 120 days of FY close.
const VAT_CONSTANTS_2016_2018: VatConstants = VatConstants {
    stamp_duty_deferral_threshold: Money::ZERO,
    stamp_duty_schedule_regime: StampDutyScheduleRegime::Annual120Days2501,
    ..VAT_CONSTANTS_2021_2022
};

// =============================================================================
// Helper Constructors for Historical Social Security & Corporate Tables
// =============================================================================

const fn prof_cassa(
    subj_bps: u32,
    integ_pct: u32,
    min_subj_eur: i64,
    min_integ_eur: i64,
    cap_eur: Option<i64>,
    solidarity_bps: u32,
) -> ProfessionalFundConstants {
    ProfessionalFundConstants {
        subjective_rate: Rate::from_bps(subj_bps),
        integrative_rate: Rate::from_percent(integ_pct),
        minimum_subjective: Money::from_euros(min_subj_eur),
        minimum_integrative: Money::from_euros(min_integ_eur),
        fixed_quota_a: Money::ZERO,
        quota_a_covered_income: Money::ZERO,
        income_cap: match cap_eur {
            Some(c) => Some(Money::from_euros(c)),
            None => None,
        },
        excess_solidarity_rate: Rate::from_bps(solidarity_bps),
    }
}

const fn enpam_cassa(
    subj_bps: u32,
    quota_a_cents: i64,
    covered_cents: i64,
    cap_eur: i64,
) -> ProfessionalFundConstants {
    ProfessionalFundConstants {
        subjective_rate: Rate::from_bps(subj_bps),
        integrative_rate: Rate::ZERO,
        minimum_subjective: Money::ZERO,
        minimum_integrative: Money::ZERO,
        fixed_quota_a: Money::from_cents(quota_a_cents),
        quota_a_covered_income: Money::from_cents(covered_cents),
        income_cap: Some(Money::from_euros(cap_eur)),
        // Art. 4 Regolamento Fondo Previdenza Generale ENPAM: 1.00% solidarity above Quota B cap.
        excess_solidarity_rate: Rate::from_percent(1),
    }
}

#[allow(clippy::too_many_arguments)]
const fn build_social_security(
    art_bps: u32,
    mer_bps: u32,
    pure_ivs_bps: u32,
    min_inc_eur: i64,
    surcharge_thr_eur: i64,
    cap_pre96_eur: i64,
    cap_post96_eur: i64,
    gs_piva_bps: u32,
    comp_cap_cents: i64,
    allow_2025_first_enrollment: bool,
    cassa_forense: ProfessionalFundConstants,
    inarcassa: ProfessionalFundConstants,
    enpam: ProfessionalFundConstants,
    cnpadc: ProfessionalFundConstants,
    cipag: ProfessionalFundConstants,
    enpacl: ProfessionalFundConstants,
    enpap: ProfessionalFundConstants,
    enpab: ProfessionalFundConstants,
) -> SocialSecurityConstants {
    // Art. 84 D.Lgs. 151/2001, Circ. INPS 38/2025 & 14/2026: fixed €7.44/yr (€0.62/mo) maternity.
    let maternity = Money::from_cents(744);
    SocialSecurityConstants {
        artisans: InpsIvsConstants {
            base_rate: Rate::from_bps(art_bps),
            pure_ivs_rate: Rate::from_bps(pure_ivs_bps),
            minimum_income: Money::from_euros(min_inc_eur),
            cap_pre_1996: Money::from_euros(cap_pre96_eur),
            cap_post_1996: Money::from_euros(cap_post96_eur),
            surcharge_threshold: Money::from_euros(surcharge_thr_eur),
            surcharge_rate: Rate::from_percent(1),
            flat_rate_discount: Rate::from_percent(35),
            fifty_percent_discount: Rate::from_percent(50),
            fixed_maternity_contribution: maternity,
            allow_2025_first_enrollment_discount: allow_2025_first_enrollment,
        },
        merchants: InpsIvsConstants {
            base_rate: Rate::from_bps(mer_bps),
            pure_ivs_rate: Rate::from_bps(pure_ivs_bps),
            minimum_income: Money::from_euros(min_inc_eur),
            cap_pre_1996: Money::from_euros(cap_pre96_eur),
            cap_post_1996: Money::from_euros(cap_post96_eur),
            surcharge_threshold: Money::from_euros(surcharge_thr_eur),
            surcharge_rate: Rate::from_percent(1),
            flat_rate_discount: Rate::from_percent(35),
            fifty_percent_discount: Rate::from_percent(50),
            fixed_maternity_contribution: maternity,
            allow_2025_first_enrollment_discount: allow_2025_first_enrollment,
        },
        separate_scheme: InpsSeparateConstants {
            full_rate: Rate::from_bps(gs_piva_bps),
            reduced_rate: Rate::from_percent(24),
            income_cap: Money::from_euros(cap_post96_eur),
            accreditation_minimum: Money::from_euros(min_inc_eur),
        },
        agriculture: SingleRateFundConstants {
            rate: Rate::from_percent(24),
            income_cap: None,
        },
        employees_fpld: SingleRateFundConstants {
            rate: Rate::from_bps(919),
            income_cap: None,
        },
        public_employees: SingleRateFundConstants {
            rate: Rate::from_bps(880),
            income_cap: None,
        },
        entertainment: SingleRateFundConstants {
            rate: Rate::from_bps(919),
            income_cap: None,
        },
        complementary_deductibility_cap: Money::from_cents(comp_cap_cents),
        cassa_forense,
        inarcassa,
        enpam,
        cnpadc,
        cipag,
        enpacl,
        enpap,
        enpab,
    }
}

/// *Cassa Forense* 2025 (`16%` subjective up to `130,000 €` + `3%` solidarity above cap per *Art. 26 Reg. Unico*, `4%` integrative).
pub const CASSA_FORENSE_2025: ProfessionalFundConstants =
    prof_cassa(1_600, 4, 2_750, 350, Some(130_000), 300);
/// *Cassa Forense* 2026 (`17%` subjective up to `131,800 €` + `3%` solidarity above cap, `2,790 €` min subj, `355 €` min integ).
pub const CASSA_FORENSE_2026: ProfessionalFundConstants =
    prof_cassa(1_700, 4, 2_790, 355, Some(131_800), 300);
/// *Cassa Forense* 2027 (`18%` a-regime subjective rate per *Art. 26 Reg. Unico Previdenza Forense* + `3%` solidarity above cap;
/// pre-ISTAT `131,800 €` cap & `2,790 €` min subj carried provisionally from 2026).
pub const CASSA_FORENSE_2027: ProfessionalFundConstants =
    prof_cassa(1_800, 4, 2_790, 355, Some(131_800), 300);
/// *Inarcassa* 2025 (`14.5%` subjective up to `145,550 €`, `0%` above cap per *Art. 4 Reg. Gen.*, `4%` integrative).
pub const INARCASSA_2025: ProfessionalFundConstants =
    prof_cassa(1_450, 4, 2_750, 835, Some(145_550), 0);
/// *Inarcassa* 2026 (`14.5%` subjective up to `147,300 €`, `0%` above cap, `2,785 €` min subj, `850 €` min integ).
pub const INARCASSA_2026: ProfessionalFundConstants =
    prof_cassa(1_450, 4, 2_785, 850, Some(147_300), 0);
/// *ENPAM* 2025 (`1,961.56 €` Quota A covering `10,059.28 €`, `19.5%` Quota B up to `150,000 €` + `1%` solidarity above cap).
pub const ENPAM_2025: ProfessionalFundConstants =
    enpam_cassa(1_950, 196_156, 1_005_928, 150_000);
/// *ENPAM* 2026 (`2,049.83 €` over-40 Quota A covering `10,511.95 €`, `19.5%` Quota B up to `160,000 €` + `1%` solidarity above cap).
pub const ENPAM_2026: ProfessionalFundConstants =
    enpam_cassa(1_950, 204_983, 1_051_195, 160_000);
/// *CNPADC* 2025 (`12%` subjective up to `206,800 €`, `0%` above cap, `4%` integrative).
pub const CNPADC_2025: ProfessionalFundConstants =
    prof_cassa(1_200, 4, 3_140, 942, Some(206_800), 0);
/// *CNPADC* 2026 (`12%` subjective up to `209,300 €`, `0%` above cap, `3,180 €` min subj, `954 €` min integ).
pub const CNPADC_2026: ProfessionalFundConstants =
    prof_cassa(1_200, 4, 3_180, 954, Some(209_300), 0);
/// *CIPAG* 2025 (`20%` subjective up to `182,100 €` + `3.50%` solidarity above cap per *Tabella A Reg. CIPAG*, `5%` integrative).
pub const CIPAG_2025: ProfessionalFundConstants =
    prof_cassa(2_000, 5, 4_205, 1_940, Some(182_100), 350);
/// *CIPAG* 2026 (`20%` subjective up to `183,550 €` + `3.50%` solidarity above cap, `4,240 €` min subj, `1,955 €` min integ).
pub const CIPAG_2026: ProfessionalFundConstants =
    prof_cassa(2_000, 5, 4_240, 1_955, Some(183_550), 350);
/// *ENPACL* 2025 (`12%` subjective, `4%` integrative, `2,620 €` min subj, `380 €` min integ).
pub const ENPACL_2025: ProfessionalFundConstants = prof_cassa(1_200, 4, 2_620, 380, None, 0);
/// *ENPAP* 2025 (`10%` subjective, `2%` integrative, `856 €` min subj).
pub const ENPAP_2025: ProfessionalFundConstants = prof_cassa(1_000, 2, 856, 0, None, 0);
/// *ENPAB* 2025 (`15%` subjective, `4%` integrative, `1,309 €` min subj, `106 €` min integ).
pub const ENPAB_2025: ProfessionalFundConstants = prof_cassa(1_500, 4, 1_309, 106, None, 0);

const SOCIAL_SECURITY_2016: SocialSecurityConstants = build_social_security(
    2_310, 2_319, 2_310, 15_548, 46_123, 76_872, 100_324, 2_772, 516_457, false,
    prof_cassa(1_400, 4, 2_815, 355, Some(98_050), 300),
    prof_cassa(1_450, 4, 2_280, 675, Some(121_600), 0),
    enpam_cassa(1_550, 149_106, 961_974, 100_324),
    prof_cassa(1_200, 4, 2_590, 777, Some(172_000), 0),
    prof_cassa(1_400, 5, 3_000, 1_500, Some(152_650), 350),
    prof_cassa(1_200, 4, 1_954, 284, None, 0),
    prof_cassa(1_000, 2, 780, 0, None, 0),
    prof_cassa(1_500, 4, 1_050, 100, None, 0),
);

const SOCIAL_SECURITY_2017: SocialSecurityConstants = build_social_security(
    2_355, 2_364, 2_355, 15_548, 46_123, 76_872, 100_324, 2_572, 516_457, false,
    prof_cassa(1_450, 4, 2_815, 700, Some(98_050), 300),
    prof_cassa(1_450, 4, 2_280, 675, Some(121_600), 0),
    enpam_cassa(1_650, 151_044, 915_418, 100_324),
    prof_cassa(1_200, 4, 2_610, 783, Some(173_050), 0),
    prof_cassa(1_500, 5, 3_250, 1_625, Some(152_650), 350),
    prof_cassa(1_200, 4, 2_067, 301, None, 0),
    prof_cassa(1_000, 2, 780, 0, None, 0),
    prof_cassa(1_500, 4, 1_050, 100, None, 0),
);

const SOCIAL_SECURITY_2018: SocialSecurityConstants = build_social_security(
    2_400, 2_409, 2_400, 15_710, 46_630, 77_717, 101_427, 2_572, 516_457, false,
    prof_cassa(1_450, 4, 2_815, 0, Some(98_050), 300),
    prof_cassa(1_450, 4, 2_310, 685, Some(122_950), 0),
    enpam_cassa(1_750, 148_733, 849_903, 101_427),
    prof_cassa(1_200, 4, 2_630, 789, Some(174_100), 0),
    prof_cassa(1_500, 5, 3_250, 1_625, Some(152_650), 350),
    prof_cassa(1_200, 4, 2_052, 298, None, 0),
    prof_cassa(1_000, 2, 780, 0, None, 0),
    prof_cassa(1_500, 4, 1_100, 100, None, 0),
);

const SOCIAL_SECURITY_2019: SocialSecurityConstants = build_social_security(
    2_400, 2_409, 2_400, 15_878, 47_143, 78_572, 102_543, 2_572, 516_457, false,
    prof_cassa(1_450, 4, 2_875, 0, Some(100_200), 300),
    prof_cassa(1_450, 4, 2_340, 695, Some(124_350), 0),
    enpam_cassa(1_850, 152_303, 823_259, 102_543),
    prof_cassa(1_200, 4, 2_655, 797, Some(175_700), 0),
    prof_cassa(1_800, 5, 3_285, 1_645, Some(154_350), 350),
    prof_cassa(1_200, 4, 2_112, 307, None, 0),
    prof_cassa(1_000, 2, 780, 0, None, 0),
    prof_cassa(1_500, 4, 1_100, 100, None, 0),
);

const SOCIAL_SECURITY_2020: SocialSecurityConstants = build_social_security(
    2_400, 2_409, 2_400, 15_953, 47_379, 78_965, 103_055, 2_572, 516_457, false,
    prof_cassa(1_450, 4, 2_890, 0, Some(100_700), 300),
    prof_cassa(1_450, 4, 2_365, 705, Some(125_000), 0),
    enpam_cassa(1_950, 155_159, 795_687, 103_055),
    prof_cassa(1_200, 4, 2_685, 806, Some(177_650), 0),
    prof_cassa(1_800, 5, 3_320, 1_660, Some(156_050), 350),
    prof_cassa(1_200, 4, 2_148, 312, None, 0),
    prof_cassa(1_000, 2, 780, 0, None, 0),
    prof_cassa(1_500, 4, 1_127, 102, None, 0),
);

const SOCIAL_SECURITY_2021: SocialSecurityConstants = build_social_security(
    2_400, 2_409, 2_400, 15_953, 47_379, 78_965, 103_055, 2_598, 516_457, false,
    prof_cassa(1_500, 4, 2_890, 0, Some(105_000), 300),
    prof_cassa(1_450, 4, 2_385, 710, Some(125_150), 0),
    enpam_cassa(1_950, 157_486, 807_621, 103_055),
    prof_cassa(1_200, 4, 2_690, 807, Some(177_850), 0),
    prof_cassa(1_800, 5, 3_340, 1_670, Some(156_800), 350),
    prof_cassa(1_200, 4, 2_184, 312, None, 0),
    prof_cassa(1_000, 2, 780, 0, None, 0),
    prof_cassa(1_500, 4, 1_127, 102, None, 0),
);

const SOCIAL_SECURITY_2022: SocialSecurityConstants = build_social_security(
    2_400, 2_448, 2_400, 16_243, 48_279, 80_465, 105_014, 2_623, 516_457, false,
    prof_cassa(1_500, 4, 2_945, 0, Some(107_000), 300),
    prof_cassa(1_450, 4, 2_475, 745, Some(125_450), 0),
    enpam_cassa(1_950, 161_502, 828_215, 105_014),
    prof_cassa(1_200, 4, 2_700, 810, Some(178_250), 0),
    prof_cassa(1_800, 5, 3_340, 1_670, Some(156_800), 350),
    prof_cassa(1_200, 4, 2_231, 324, None, 0),
    prof_cassa(1_000, 2, 780, 0, None, 0),
    prof_cassa(1_500, 4, 1_167, 104, None, 0),
);

const SOCIAL_SECURITY_2023: SocialSecurityConstants = build_social_security(
    2_400, 2_448, 2_400, 17_504, 52_190, 86_983, 113_520, 2_623, 516_457, false,
    prof_cassa(1_500, 4, 3_185, 805, Some(115_650), 300),
    prof_cassa(1_450, 4, 2_645, 795, Some(131_100), 0),
    enpam_cassa(1_950, 173_372, 889_087, 130_000),
    prof_cassa(1_200, 4, 2_825, 848, Some(186_300), 0),
    prof_cassa(1_800, 5, 3_405, 1_705, Some(159_800), 350),
    prof_cassa(1_200, 4, 2_309, 335, None, 0),
    prof_cassa(1_000, 2, 780, 0, None, 0),
    prof_cassa(1_500, 4, 1_220, 105, None, 0),
);

const SOCIAL_SECURITY_2024: SocialSecurityConstants = build_social_security(
    2_400, 2_448, 2_400, 18_415, 55_008, 91_680, 119_650, 2_607, 516_457, false,
    prof_cassa(1_500, 4, 3_355, 850, Some(121_900), 300),
    prof_cassa(1_450, 4, 2_695, 820, Some(142_650), 0),
    enpam_cassa(1_950, 188_975, 969_103, 140_000),
    prof_cassa(1_200, 4, 3_075, 923, Some(202_700), 0),
    prof_cassa(1_800, 5, 3_680, 1_840, Some(172_750), 350),
    prof_cassa(1_200, 4, 2_454, 356, None, 0),
    ENPAP_2025,
    ENPAB_2025,
);

/// Social-security constants for tax year **2025** (*Circolari INPS 27/2025 & 38/2025*).
pub const SOCIAL_SECURITY_2025: SocialSecurityConstants = build_social_security(
    2_400, 2_448, 2_400, 18_555, 55_448, 92_413, 120_607, 2_607, 516_457, true,
    CASSA_FORENSE_2025,
    INARCASSA_2025,
    ENPAM_2025,
    CNPADC_2025,
    CIPAG_2025,
    ENPACL_2025,
    ENPAP_2025,
    ENPAB_2025,
);

/// Social-security constants for tax year **2026** (*Circolari INPS 8/2026 & 14/2026; L. 199/2025*).
pub const SOCIAL_SECURITY_2026: SocialSecurityConstants = build_social_security(
    2_400, 2_448, 2_400, 18_808, 56_224, 93_707, 122_295, 2_607, 530_000, true,
    CASSA_FORENSE_2026,
    INARCASSA_2026,
    ENPAM_2026,
    CNPADC_2026,
    CIPAG_2026,
    ENPACL_2025,
    ENPAP_2025,
    ENPAB_2025,
);

/// Provisional social-security constants for forecast tax year **2027**
/// (incorporates enacted *Cassa Forense* `18%` rate per *Art. 26 Reg. Unico*; pre-ISTAT *INPS* caps from 2026).
pub const SOCIAL_SECURITY_2027: SocialSecurityConstants = SocialSecurityConstants {
    cassa_forense: CASSA_FORENSE_2027,
    ..SOCIAL_SECURITY_2026
};

// =============================================================================
// Corporate, IRAP, Shell-Company & TUIR Cost Constants (2016..=2026)
// =============================================================================

/// Corporate *IRES* constants for **2025** (`24%` standard, `20%` *IRES Premiale*, `100%` IMU).
pub const IRES_CONSTANTS_2025: IresConstants = IresConstants {
    standard_rate: Rate::from_percent(24),
    premiale_rate: Some(Rate::from_percent(20)),
    premiale_min_profit_reserve_share: Rate::from_percent(80),
    premiale_min_capex_of_reserve_share: Rate::from_percent(30),
    premiale_min_capex_of_2023_profit_share: Rate::from_percent(24),
    premiale_min_capex_floor: Money::from_euros(20_000),
    premiale_min_permanent_hire_rate: Rate::from_percent(1),
    shell_company_surtax_rate: Rate::from_bps(1_050),
    ordinary_loss_offset_cap: Rate::from_percent(80),
    partnership_loss_offset_cap: Rate::from_percent(80),
    startup_loss_offset_cap: Rate::ONE_HUNDRED_PERCENT,
    startup_loss_periods: 3,
    rol_deductibility_rate: Rate::from_percent(30),
    accounting_rol_regime: false,
    rol_carryover_years: 5,
    bank_interest_deductible_share: Rate::ONE_HUNDRED_PERCENT,
    insurance_interest_deductible_share: Rate::from_percent(96),
    imu_deductible_rate: Rate::ONE_HUNDRED_PERCENT,
    pex_exempt_share: Rate::from_percent(95),
    partnership_pex_taxable_share: Rate::from_bps(5_814),
    individual_dividend_withholding_rate: Rate::from_percent(26),
    advances: CORPORATE_ADVANCE_CONSTANTS,
};

/// Corporate *IRES* constants for **2026** (*IRES Premiale* expired; `96%` bank passive-interest cap per *L. 199/2025 art. 1 cc. 133–134*; `95%` *PEX* preserved per *D.L. 38/2026*).
pub const IRES_CONSTANTS_2026: IresConstants = IresConstants {
    premiale_rate: None,
    bank_interest_deductible_share: Rate::from_percent(96),
    ..IRES_CONSTANTS_2025
};

/// Corporate *IRES* constants for **2027** (`97%` bank & financial intermediary passive-interest deductibility per *L. 199/2025 art. 1 cc. 133–134*).
pub const IRES_CONSTANTS_2027: IresConstants = IresConstants {
    bank_interest_deductible_share: Rate::from_percent(97),
    ..IRES_CONSTANTS_2026
};

const IRES_CONSTANTS_2022_2024: IresConstants = IresConstants {
    premiale_rate: None,
    ..IRES_CONSTANTS_2025
};

const IRES_CONSTANTS_2020_2021: IresConstants = IresConstants {
    imu_deductible_rate: Rate::from_percent(60),
    ..IRES_CONSTANTS_2022_2024
};

const IRES_CONSTANTS_2019: IresConstants = IresConstants {
    imu_deductible_rate: Rate::from_percent(50),
    ..IRES_CONSTANTS_2022_2024
};

const IRES_CONSTANTS_2018: IresConstants = IresConstants {
    accounting_rol_regime: true,
    imu_deductible_rate: Rate::from_percent(20),
    advances: CORPORATE_ADVANCE_2018_FOR_2019,
    ..IRES_CONSTANTS_2022_2024
};

const IRES_CONSTANTS_2017: IresConstants = IresConstants {
    partnership_loss_offset_cap: Rate::ONE_HUNDRED_PERCENT,
    accounting_rol_regime: true,
    imu_deductible_rate: Rate::from_percent(20),
    partnership_pex_taxable_share: Rate::from_bps(4_972),
    advances: CORPORATE_ADVANCE_2016_2017,
    ..IRES_CONSTANTS_2022_2024
};

const IRES_CONSTANTS_2016: IresConstants = IresConstants {
    standard_rate: Rate::from_bps(2_750), // 27.50% IRES in 2016!
    bank_interest_deductible_share: Rate::from_percent(96), // L. 208/2015 transitional 96% in 2016
    ..IRES_CONSTANTS_2017
};

/// *IRAP* constants for **2025** (includes `6.65%`/`7.90%` next-year *acconto* rate for banks/insurance).
pub const IRAP_CONSTANTS_2025: IrapConstants = IrapConstants {
    ordinary_rate: Rate::from_bps(390),
    concessionaire_rate: Rate::from_bps(420),
    industrial_holding_rate: Rate::from_bps(465),
    bank_financial_rate: Rate::from_bps(465),
    next_year_bank_financial_rate: Rate::from_bps(665),
    insurance_rate: Rate::from_bps(590),
    next_year_insurance_rate: Rate::from_bps(790),
    seasonal_worker_deductible_share: Rate::from_percent(70),
    holding_interest_expense_deductible_share: Rate::from_percent(96),
    bank_interest_expense_deductible_share: Rate::ONE_HUNDRED_PERCENT,
    insurance_interest_expense_deductible_share: Rate::from_percent(96),
    flat_interest_ires_deduction_rate: Rate::from_percent(10),
    deduction_band_uppers: [
        Money::from_cents(18_075_991),
        Money::from_cents(18_083_991),
        Money::from_cents(18_091_991),
        Money::from_cents(18_099_991),
    ],
    corporation_lump_sum_deductions: [
        Money::from_euros(8_000),
        Money::from_euros(6_000),
        Money::from_euros(4_000),
        Money::from_euros(2_000),
    ],
    partnership_lump_sum_deductions: [
        Money::from_euros(13_000),
        Money::from_euros(9_750),
        Money::from_euros(6_500),
        Money::from_euros(3_250),
    ],
};

const IRAP_CONSTANTS_2017_2024: IrapConstants = IrapConstants {
    next_year_bank_financial_rate: Rate::from_bps(465),
    next_year_insurance_rate: Rate::from_bps(590),
    ..IRAP_CONSTANTS_2025
};

const IRAP_CONSTANTS_2016: IrapConstants = IrapConstants {
    bank_interest_expense_deductible_share: Rate::from_percent(96),
    ..IRAP_CONSTANTS_2017_2024
};

/// *IRAP* constants for **2026** (`6.65%` banks & `7.90%` insurance per *L. 199/2025 art. 1 cc. 74–75*;
/// `96%` bank passive-interest deductibility per *L. 199/2025 art. 1 cc. 135–136*).
pub const IRAP_CONSTANTS_2026: IrapConstants = IrapConstants {
    bank_financial_rate: Rate::from_bps(665),
    insurance_rate: Rate::from_bps(790),
    bank_interest_expense_deductible_share: Rate::from_percent(96),
    ..IRAP_CONSTANTS_2025
};

/// *IRAP* constants for **2027** (`6.65%` banks & `7.90%` insurance active across `2026–2028` per *L. 199/2025 art. 1 cc. 74–75*;
/// `97%` bank passive-interest deductibility per *L. 199/2025 art. 1 cc. 135–136*).
pub const IRAP_CONSTANTS_2027: IrapConstants = IrapConstants {
    bank_interest_expense_deductible_share: Rate::from_percent(97),
    ..IRAP_CONSTANTS_2026
};

/// Pre-reform shell-company (*Società di Comodo*) full coefficients active in **`2016..=2023`**.
pub const SHELL_COMPANY_CONSTANTS_PRE_2024: ShellCompanyConstants = ShellCompanyConstants {
    financial_participations: ShellAssetCoefficients {
        revenue_rate: Rate::from_percent(2),
        income_rate: Rate::from_bps(150),
    },
    ordinary_real_estate: ShellAssetCoefficients {
        revenue_rate: Rate::from_percent(6),
        income_rate: Rate::from_bps(475),
    },
    office_a10_real_estate: ShellAssetCoefficients {
        revenue_rate: Rate::from_percent(5),
        income_rate: Rate::from_percent(4),
    },
    recent_residential_real_estate: ShellAssetCoefficients {
        revenue_rate: Rate::from_percent(4),
        income_rate: Rate::from_percent(3),
    },
    small_municipality_real_estate: ShellAssetCoefficients {
        revenue_rate: Rate::from_percent(1),
        income_rate: Rate::from_bps(90),
    },
    ships: ShellAssetCoefficients {
        revenue_rate: Rate::from_percent(6),
        income_rate: Rate::from_bps(475),
    },
    other_fixed_assets: ShellAssetCoefficients {
        revenue_rate: Rate::from_percent(15),
        income_rate: Rate::from_percent(12),
    },
};

/// Halved shell-company (*Società di Comodo*) coefficients active in **`2024..=2026`** (*D.Lgs. 192/2024 art. 20*).
pub const SHELL_COMPANY_CONSTANTS: ShellCompanyConstants = ShellCompanyConstants {
    financial_participations: ShellAssetCoefficients {
        revenue_rate: Rate::from_percent(1),
        income_rate: Rate::from_bps(75),
    },
    ordinary_real_estate: ShellAssetCoefficients {
        revenue_rate: Rate::from_percent(3),
        income_rate: Rate::from_bps(238),
    },
    office_a10_real_estate: ShellAssetCoefficients {
        revenue_rate: Rate::from_bps(250),
        income_rate: Rate::from_percent(2),
    },
    recent_residential_real_estate: ShellAssetCoefficients {
        revenue_rate: Rate::from_percent(2),
        income_rate: Rate::from_bps(150),
    },
    small_municipality_real_estate: ShellAssetCoefficients {
        revenue_rate: Rate::from_bps(50),
        income_rate: Rate::from_bps(45),
    },
    ..SHELL_COMPANY_CONSTANTS_PRE_2024
};

/// *TUIR* partial cost deductibility constants for **`2025..=2026`** (both fuel & hospitality/rep traceability active).
pub const COST_DEDUCTIBILITY_CONSTANTS: CostDeductibilityConstants = CostDeductibilityConstants {
    vehicle_unassigned_rate: Rate::from_percent(20),
    vehicle_unassigned_cost_cap: Money::from_cents(1_807_599),
    vehicle_unassigned_hire_cap: Money::from_cents(361_520),
    vehicle_employee_fringe_rate: Rate::from_percent(70),
    vehicle_agent_rate: Rate::from_percent(80),
    vehicle_agent_cost_cap: Money::from_cents(2_582_284),
    vehicle_agent_hire_cap: Money::from_cents(516_457),
    require_fuel_traceability: true,
    telephony_rate: Rate::from_percent(80),
    hospitality_rate: Rate::from_percent(75),
    require_hospitality_and_rep_traceability: true,
    gift_exempt_unit_cap: Money::from_euros(50),
    rep_band_1_max: Money::from_euros(10_000_000),
    rep_band_2_max: Money::from_euros(50_000_000),
    rep_rate_1: Rate::from_bps(150),
    rep_rate_2: Rate::from_bps(60),
    rep_rate_3: Rate::from_bps(40),
    professional_rep_cap_rate: Rate::from_percent(1),
    professional_hospitality_cap_rate: Rate::from_percent(2),
};

const COST_DEDUCTIBILITY_2018_2024: CostDeductibilityConstants = CostDeductibilityConstants {
    require_hospitality_and_rep_traceability: false,
    ..COST_DEDUCTIBILITY_CONSTANTS
};

const COST_DEDUCTIBILITY_2016_2017: CostDeductibilityConstants = CostDeductibilityConstants {
    require_fuel_traceability: false,
    require_hospitality_and_rep_traceability: false,
    ..COST_DEDUCTIBILITY_CONSTANTS
};

const fn director_const(uncov_bps: u32, cap_eur: i64) -> DirectorConstants {
    DirectorConstants {
        uncovered_rate: Rate::from_bps(uncov_bps),
        covered_rate: Rate::from_percent(24),
        income_cap: Money::from_euros(cap_eur),
    }
}

/// Corporate & partnership constants for **2025**.
pub const CORPORATE_CONSTANTS_2025: CorporateConstants = CorporateConstants {
    ires: IRES_CONSTANTS_2025,
    irap: IRAP_CONSTANTS_2025,
    shell_company: SHELL_COMPANY_CONSTANTS,
    director: director_const(3_503, 120_607),
    cost_deductibility: COST_DEDUCTIBILITY_CONSTANTS,
};

/// Corporate & partnership constants for **2026**.
pub const CORPORATE_CONSTANTS_2026: CorporateConstants = CorporateConstants {
    ires: IRES_CONSTANTS_2026,
    irap: IRAP_CONSTANTS_2026,
    shell_company: SHELL_COMPANY_CONSTANTS,
    director: director_const(3_503, 122_295),
    cost_deductibility: COST_DEDUCTIBILITY_CONSTANTS,
};

/// Corporate & partnership constants for **2027** (*L. 199/2025* multi-year rules + 2026 pre-ISTAT director cap).
pub const CORPORATE_CONSTANTS_2027: CorporateConstants = CorporateConstants {
    ires: IRES_CONSTANTS_2027,
    irap: IRAP_CONSTANTS_2027,
    ..CORPORATE_CONSTANTS_2026
};

// =============================================================================
// Full 12-Year Statutory & +1 Forecast Constant Bundles (2016..=2027)
// =============================================================================

/// Complete statutory constants for tax year **2016**.
pub const CONSTANTS_2016: YearConstants = YearConstants {
    year: 2016,
    is_provisional_forecast: false,
    irpef_brackets: IRPEF_BRACKETS_2016_2021,
    irpef_credits: CREDITS_2016_2019,
    flat_rate: FLAT_RATE_2016_2018,
    social_security: SOCIAL_SECURITY_2016,
    investments: INVESTMENT_CONSTANTS_2016_2022,
    advances: ADVANCE_CONSTANTS_2016_2017,
    corporate: CorporateConstants {
        ires: IRES_CONSTANTS_2016,
        irap: IRAP_CONSTANTS_2016,
        shell_company: SHELL_COMPANY_CONSTANTS_PRE_2024,
        director: director_const(3_172, 100_324),
        cost_deductibility: COST_DEDUCTIBILITY_2016_2017,
    },
    vat: VAT_CONSTANTS_2016_2018,
};

/// Complete statutory constants for tax year **2017**.
pub const CONSTANTS_2017: YearConstants = YearConstants {
    year: 2017,
    is_provisional_forecast: false,
    irpef_brackets: IRPEF_BRACKETS_2016_2021,
    irpef_credits: CREDITS_2016_2019,
    flat_rate: FLAT_RATE_2016_2018,
    social_security: SOCIAL_SECURITY_2017,
    investments: INVESTMENT_CONSTANTS_2016_2022,
    advances: ADVANCE_CONSTANTS_2016_2017,
    corporate: CorporateConstants {
        ires: IRES_CONSTANTS_2017,
        irap: IRAP_CONSTANTS_2017_2024,
        shell_company: SHELL_COMPANY_CONSTANTS_PRE_2024,
        director: director_const(3_323, 100_324),
        cost_deductibility: COST_DEDUCTIBILITY_2016_2017,
    },
    vat: VAT_CONSTANTS_2016_2018,
};

/// Complete statutory constants for tax year **2018**.
pub const CONSTANTS_2018: YearConstants = YearConstants {
    year: 2018,
    is_provisional_forecast: false,
    irpef_brackets: IRPEF_BRACKETS_2016_2021,
    irpef_credits: CREDITS_2016_2019,
    flat_rate: FLAT_RATE_2016_2018,
    social_security: SOCIAL_SECURITY_2018,
    investments: INVESTMENT_CONSTANTS_2016_2022,
    advances: ADVANCE_CONSTANTS_2018_FOR_2019,
    corporate: CorporateConstants {
        ires: IRES_CONSTANTS_2018,
        irap: IRAP_CONSTANTS_2017_2024,
        shell_company: SHELL_COMPANY_CONSTANTS_PRE_2024,
        director: director_const(3_423, 101_427),
        cost_deductibility: COST_DEDUCTIBILITY_2018_2024,
    },
    vat: VAT_CONSTANTS_2016_2018,
};

/// Complete statutory constants for tax year **2019**.
pub const CONSTANTS_2019: YearConstants = YearConstants {
    year: 2019,
    is_provisional_forecast: false,
    irpef_brackets: IRPEF_BRACKETS_2016_2021,
    irpef_credits: CREDITS_2016_2019,
    flat_rate: FLAT_RATE_2019,
    social_security: SOCIAL_SECURITY_2019,
    investments: INVESTMENT_CONSTANTS_2016_2022,
    advances: ADVANCE_CONSTANTS,
    corporate: CorporateConstants {
        ires: IRES_CONSTANTS_2019,
        irap: IRAP_CONSTANTS_2017_2024,
        shell_company: SHELL_COMPANY_CONSTANTS_PRE_2024,
        director: director_const(3_423, 102_543),
        cost_deductibility: COST_DEDUCTIBILITY_2018_2024,
    },
    vat: VAT_CONSTANTS_2019,
};

/// Complete statutory constants for tax year **2020**.
pub const CONSTANTS_2020: YearConstants = YearConstants {
    year: 2020,
    is_provisional_forecast: false,
    irpef_brackets: IRPEF_BRACKETS_2016_2021,
    irpef_credits: CREDITS_2020_2023_AND_2025,
    flat_rate: FLAT_RATE_2020_2022,
    social_security: SOCIAL_SECURITY_2020,
    investments: INVESTMENT_CONSTANTS_2016_2022,
    advances: ADVANCE_CONSTANTS,
    corporate: CorporateConstants {
        ires: IRES_CONSTANTS_2020_2021,
        irap: IRAP_CONSTANTS_2017_2024,
        shell_company: SHELL_COMPANY_CONSTANTS_PRE_2024,
        director: director_const(3_423, 103_055),
        cost_deductibility: COST_DEDUCTIBILITY_2018_2024,
    },
    vat: VAT_CONSTANTS_2020,
};

/// Complete statutory constants for tax year **2021**.
pub const CONSTANTS_2021: YearConstants = YearConstants {
    year: 2021,
    is_provisional_forecast: false,
    irpef_brackets: IRPEF_BRACKETS_2016_2021,
    irpef_credits: CREDITS_2020_2023_AND_2025,
    flat_rate: FLAT_RATE_2020_2022,
    social_security: SOCIAL_SECURITY_2021,
    investments: INVESTMENT_CONSTANTS_2016_2022,
    advances: ADVANCE_CONSTANTS,
    corporate: CorporateConstants {
        ires: IRES_CONSTANTS_2020_2021,
        irap: IRAP_CONSTANTS_2017_2024,
        shell_company: SHELL_COMPANY_CONSTANTS_PRE_2024,
        director: director_const(3_423, 103_055),
        cost_deductibility: COST_DEDUCTIBILITY_2018_2024,
    },
    vat: VAT_CONSTANTS_2021_2022,
};

/// Complete statutory constants for tax year **2022**.
pub const CONSTANTS_2022: YearConstants = YearConstants {
    year: 2022,
    is_provisional_forecast: false,
    irpef_brackets: IRPEF_BRACKETS_2022_2023,
    irpef_credits: CREDITS_2020_2023_AND_2025,
    flat_rate: FLAT_RATE_2020_2022,
    social_security: SOCIAL_SECURITY_2022,
    investments: INVESTMENT_CONSTANTS_2016_2022,
    advances: ADVANCE_CONSTANTS,
    corporate: CorporateConstants {
        ires: IRES_CONSTANTS_2022_2024,
        irap: IRAP_CONSTANTS_2017_2024,
        shell_company: SHELL_COMPANY_CONSTANTS_PRE_2024,
        director: director_const(3_503, 105_014),
        cost_deductibility: COST_DEDUCTIBILITY_2018_2024,
    },
    vat: VAT_CONSTANTS_2021_2022,
};

/// Complete statutory constants for tax year **2023**.
pub const CONSTANTS_2023: YearConstants = YearConstants {
    year: 2023,
    is_provisional_forecast: false,
    irpef_brackets: IRPEF_BRACKETS_2022_2023,
    irpef_credits: CREDITS_2020_2023_AND_2025,
    flat_rate: FLAT_RATE_2023_2024,
    social_security: SOCIAL_SECURITY_2023,
    investments: INVESTMENT_CONSTANTS_2023,
    advances: ADVANCE_CONSTANTS,
    corporate: CorporateConstants {
        ires: IRES_CONSTANTS_2022_2024,
        irap: IRAP_CONSTANTS_2017_2024,
        shell_company: SHELL_COMPANY_CONSTANTS_PRE_2024,
        director: director_const(3_503, 113_520),
        cost_deductibility: COST_DEDUCTIBILITY_2018_2024,
    },
    vat: VAT_CONSTANTS_2023,
};

/// Complete statutory constants for tax year **2024**.
pub const CONSTANTS_2024: YearConstants = YearConstants {
    year: 2024,
    is_provisional_forecast: false,
    irpef_brackets: IRPEF_BRACKETS_2025,
    irpef_credits: CREDITS_2024,
    flat_rate: FLAT_RATE_2023_2024,
    social_security: SOCIAL_SECURITY_2024,
    investments: INVESTMENT_CONSTANTS_2024,
    advances: ADVANCE_CONSTANTS,
    corporate: CorporateConstants {
        ires: IRES_CONSTANTS_2022_2024,
        irap: IRAP_CONSTANTS_2017_2024,
        shell_company: SHELL_COMPANY_CONSTANTS,
        director: director_const(3_503, 119_650),
        cost_deductibility: COST_DEDUCTIBILITY_2018_2024,
    },
    vat: VAT_CONSTANTS_2024_2026,
};

/// Complete statutory constants for tax year **2025**.
pub const CONSTANTS_2025: YearConstants = YearConstants {
    year: 2025,
    is_provisional_forecast: false,
    irpef_brackets: IRPEF_BRACKETS_2025,
    irpef_credits: CREDITS_2020_2023_AND_2025,
    flat_rate: FLAT_RATE_CONSTANTS,
    social_security: SOCIAL_SECURITY_2025,
    investments: INVESTMENT_CONSTANTS_2025,
    advances: ADVANCE_CONSTANTS,
    corporate: CORPORATE_CONSTANTS_2025,
    vat: VAT_CONSTANTS_2024_2026,
};

/// Complete statutory constants for tax year **2026**.
pub const CONSTANTS_2026: YearConstants = YearConstants {
    year: 2026,
    is_provisional_forecast: false,
    irpef_brackets: IRPEF_BRACKETS_2026,
    irpef_credits: CREDITS_2026,
    flat_rate: FLAT_RATE_CONSTANTS,
    social_security: SOCIAL_SECURITY_2026,
    investments: INVESTMENT_CONSTANTS_2026,
    advances: ADVANCE_CONSTANTS,
    corporate: CORPORATE_CONSTANTS_2026,
    vat: VAT_CONSTANTS_2024_2026,
};

/// Complete `+1` *legislazione vigente* forecast constants for tax year **2027** (`is_provisional_forecast: true`):
/// - Enacted 2027 *Cassa Forense* `18.00%` subjective rate (*Art. 26 Reg. Unico Previdenza Forense*),
/// - Enacted 2027 `97.00%` bank & financial intermediary passive-interest deductibility for *IRES* and *IRAP*
///   (*L. 199/2025 art. 1, cc. 133–136*),
/// - Enacted 2026–2028 `6.65%` bank & `7.90%` insurance *IRAP* rates (*L. 199/2025 art. 1, cc. 74–75*),
/// - Provisional 2026 *legislazione vigente* *IRPEF*, *Forfettario*, *IVA*, and pre-ISTAT *INPS* caps.
pub const CONSTANTS_2027: YearConstants = YearConstants {
    year: 2027,
    is_provisional_forecast: true,
    irpef_brackets: IRPEF_BRACKETS_2026,
    irpef_credits: CREDITS_2026,
    flat_rate: FLAT_RATE_CONSTANTS,
    social_security: SOCIAL_SECURITY_2027,
    investments: INVESTMENT_CONSTANTS_2026,
    advances: ADVANCE_CONSTANTS,
    corporate: CORPORATE_CONSTANTS_2027,
    vat: VAT_CONSTANTS_2024_2026,
};

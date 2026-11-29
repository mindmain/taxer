//! Taxpayer profile configuration: income regime, *ATECO* profitability sector,
//! social-security fund (*INPS* or professional *Cassa*), mutually exclusive *INPS*
//! reductions, and optional owner identity.

use serde::{Deserialize, Serialize};

use crate::constants::{
    YearConstants, COEFF_COMMERCE_INTERMEDIARIES, COEFF_CONSTRUCTION_REAL_ESTATE,
    COEFF_FOOD_INDUSTRY, COEFF_HOSPITALITY_RESTAURANTS, COEFF_OTHER_ACTIVITIES, COEFF_PROFESSIONAL,
    COEFF_STREET_VENDING_FOOD, COEFF_STREET_VENDING_OTHER, COEFF_WHOLESALE_RETAIL,
};
use crate::engine::{compute_report, TaxReport, YearInput};
use crate::error::{Result, TaxError};
use crate::money::{Money, Rate};

/// Validated profile owner identifier used to prevent mixing ledgers across taxpayers.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ProfileId(String);

impl ProfileId {
    /// Parses and validates a non-empty profile identifier free of control characters.
    ///
    /// # Errors
    ///
    /// Returns [`TaxError::InvalidProfileId`] if `raw` is empty, whitespace-only,
    /// or contains control characters.
    pub fn new(raw: impl Into<String>) -> Result<Self> {
        let s = raw.into();
        let trimmed = s.trim();
        if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
            return Err(TaxError::InvalidProfileId(s));
        }
        Ok(Self(trimmed.to_owned()))
    }

    /// Returns the identifier as a string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Economic activity sector (*gruppo ATECO*) determining the statutory profitability
/// coefficient (*coefficiente di redditività*) under the flat-rate regime (*Regime Forfettario*).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ActivitySector {
    /// Food and beverage manufacturing (`40%`).
    FoodIndustry,
    /// Wholesale and retail trade (`40%`).
    WholesaleAndRetail,
    /// Street vending of food and beverages (`40%`).
    StreetVendingFood,
    /// Street vending of other goods (`54%`).
    StreetVendingOther,
    /// Construction and real-estate activities (`86%`).
    ConstructionAndRealEstate,
    /// Trade intermediaries and commercial agents (`62%`).
    CommerceIntermediaries,
    /// Hospitality and restaurant services (`40%`).
    HospitalityAndRestaurants,
    /// Professional, scientific, technical, legal/accounting, healthcare, education, financial,
    /// and insurance activities (`78%`, *Gruppo 8 Allegato 4 L. 190/2014*: divisions `64–66`,
    /// `69–75`, `85`, `86–88`; note that software/ICT divisions `58–63` belong to
    /// [`Self::OtherActivities`] at `67%`).
    #[default]
    Professional,
    /// Other economic activities (`67%`, *Gruppo 9 Allegato 4 L. 190/2014*: including ICT/software
    /// divisions `58–63`, non-food manufacturing, crafts, transport, and personal services).
    OtherActivities,
    /// Explicit custom profitability coefficient.
    Custom(Rate),
}

impl ActivitySector {
    /// Official Italian statutory group title (*Allegato 4 L. 190/2014* / *Allegato 2 L. 145/2018*).
    #[must_use]
    pub const fn title_it(self) -> &'static str {
        match self {
            Self::FoodIndustry => "Industrie alimentari e delle bevande",
            Self::WholesaleAndRetail => "Commercio all'ingrosso e al dettaglio",
            Self::StreetVendingFood => "Commercio ambulante di prodotti alimentari e bevande",
            Self::StreetVendingOther => "Commercio ambulante di altri prodotti",
            Self::ConstructionAndRealEstate => "Costruzioni e attività immobiliari",
            Self::CommerceIntermediaries => "Intermediari del commercio",
            Self::HospitalityAndRestaurants => "Attività dei servizi di alloggio e di ristorazione",
            Self::Professional => {
                "Attività professionali, scientifiche, tecniche, sanitarie, di istruzione, servizi finanziari ed assicurativi"
            }
            Self::OtherActivities => "Altre attività economiche",
            Self::Custom(_) => "Coefficiente personalizzato",
        }
    }

    /// English statutory group title.
    #[must_use]
    pub const fn title_en(self) -> &'static str {
        match self {
            Self::FoodIndustry => "Food and beverage manufacturing",
            Self::WholesaleAndRetail => "Wholesale and retail trade",
            Self::StreetVendingFood => "Street vending of food and beverages",
            Self::StreetVendingOther => "Street vending of non-food goods",
            Self::ConstructionAndRealEstate => "Construction and real-estate activities",
            Self::CommerceIntermediaries => "Trade intermediaries and commercial agents",
            Self::HospitalityAndRestaurants => "Hospitality and restaurant services",
            Self::Professional => {
                "Professional, scientific, technical, healthcare, education, financial, and insurance activities"
            }
            Self::OtherActivities => "Other economic activities (including ICT/software 58-63)",
            Self::Custom(_) => "Custom profitability coefficient",
        }
    }

    /// Returns the statutory profitability coefficient associated with this sector.
    #[must_use]
    pub const fn profitability_coefficient(self) -> Rate {
        match self {
            Self::FoodIndustry => COEFF_FOOD_INDUSTRY,
            Self::WholesaleAndRetail => COEFF_WHOLESALE_RETAIL,
            Self::StreetVendingFood => COEFF_STREET_VENDING_FOOD,
            Self::StreetVendingOther => COEFF_STREET_VENDING_OTHER,
            Self::ConstructionAndRealEstate => COEFF_CONSTRUCTION_REAL_ESTATE,
            Self::CommerceIntermediaries => COEFF_COMMERCE_INTERMEDIARIES,
            Self::HospitalityAndRestaurants => COEFF_HOSPITALITY_RESTAURANTS,
            Self::Professional => COEFF_PROFESSIONAL,
            Self::OtherActivities => COEFF_OTHER_ACTIVITIES,
            Self::Custom(rate) => rate,
        }
    }

    /// Returns the statutory *Regime Forfettario* annual revenue cap for this sector in `year`
    /// (`25,000 € .. 50,000 €` in `2016..=2018`, `65,000 €` in `2019..=2022`, `85,000 €` in `2023+`).
    ///
    /// # Errors
    ///
    /// Returns [`TaxError::UnsupportedYear`] if `year` is outside the supported statutory horizon.
    pub fn revenue_cap_for_year(self, year: i32) -> Result<Money> {
        let c = YearConstants::for_year(year)?;
        let cap = match (c.flat_rate.sector_revenue_caps, self.sector_index()) {
            (Some(caps), Some(idx)) => caps[idx],
            _ => c.flat_rate.revenue_cap,
        };
        Ok(cap)
    }

    /// Index into `FlatRateConstants::sector_revenue_caps` (`0..=8`) for `2016..=2018` ATECO caps.
    #[must_use]
    pub const fn sector_index(self) -> Option<usize> {
        match self {
            Self::FoodIndustry => Some(0),
            Self::WholesaleAndRetail => Some(1),
            Self::StreetVendingFood => Some(2),
            Self::StreetVendingOther => Some(3),
            Self::ConstructionAndRealEstate => Some(4),
            Self::CommerceIntermediaries => Some(5),
            Self::HospitalityAndRestaurants => Some(6),
            Self::Professional => Some(7),
            Self::OtherActivities => Some(8),
            Self::Custom(_) => None,
        }
    }
}

/// Configuration specific to the Italian flat-rate regime (*Regime Forfettario*).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct FlatRateSettings {
    /// Activity sector determining the profitability coefficient.
    pub sector: ActivitySector,
    /// Whether the taxpayer qualifies for the reduced `5%` startup rate.
    pub startup: bool,
    /// Optional calendar year the business started (used to check the 5-year startup window).
    pub activity_start_year: Option<i32>,
}

/// Primary non-financial income tax regime of a [`TaxProfile`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TaxRegime {
    /// Flat-rate substitute tax (*Regime Forfettario*, `15%` ordinary or `5%` startup).
    FlatRate(FlatRateSettings),
    /// Progressive *IRPEF* brackets (*Regime Ordinario*).
    #[default]
    Ordinary,
    /// No employment or business income (financial investments only).
    InvestmentOnly,
}

/// Italian social-security fund (*Gestione INPS* or private professional *Cassa*).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SocialSecurityFund {
    /// *INPS Gestione Separata* (freelancers without a dedicated professional fund).
    InpsSeparate,
    /// *INPS Gestione Artigiani* (artisans / craftspeople).
    InpsArtisans,
    /// *INPS Gestione Commercianti* (merchants / retail & service businesses).
    InpsMerchants,
    /// *INPS Coltivatori Diretti / IAP* (agriculture).
    InpsAgriculture,
    /// *INPS FPLD / AGO* (private-sector employee share).
    InpsEmployees,
    /// *INPS Gestione Dipendenti Pubblici* (public-sector employee share).
    InpsPublicEmployees,
    /// *INPS Fondo Spettacolo / Sport* (entertainment and sports workers).
    InpsEntertainment,
    /// *Cassa Forense* (lawyers).
    CassaForense,
    /// *Inarcassa* (engineers and architects).
    Inarcassa,
    /// *ENPAM* (physicians and dentists).
    Enpam,
    /// *CNPADC* (chartered accountants — *dottori commercialisti*).
    Cnpadc,
    /// *CIPAG* (surveyors — *geometri*).
    Cipag,
    /// *ENPACL* (labour consultants).
    Enpacl,
    /// *ENPAP* (psychologists).
    Enpap,
    /// *ENPAB* (biologists).
    Enpab,
    /// Voluntary supplementary pension (*Previdenza Complementare*).
    ComplementaryPension,
}

impl SocialSecurityFund {
    /// Human-readable fund name.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::InpsSeparate => "INPS Separate Scheme (Gestione Separata)",
            Self::InpsArtisans => "INPS Artisans (Gestione Artigiani)",
            Self::InpsMerchants => "INPS Merchants (Gestione Commercianti)",
            Self::InpsAgriculture => "INPS Agriculture (Coltivatori Diretti / IAP)",
            Self::InpsEmployees => "INPS Employees (FPLD / AGO)",
            Self::InpsPublicEmployees => "INPS Public Employees (ex-INPDAP)",
            Self::InpsEntertainment => "INPS Entertainment/Sports (ex-ENPALS)",
            Self::CassaForense => "Cassa Forense (Lawyers)",
            Self::Inarcassa => "Inarcassa (Engineers & Architects)",
            Self::Enpam => "ENPAM (Physicians)",
            Self::Cnpadc => "CNPADC (Chartered Accountants)",
            Self::Cipag => "CIPAG (Surveyors)",
            Self::Enpacl => "ENPACL (Labour Consultants)",
            Self::Enpap => "ENPAP (Psychologists)",
            Self::Enpab => "ENPAB (Biologists)",
            Self::ComplementaryPension => "Complementary Pension Fund",
        }
    }
}

/// Mutually exclusive statutory contribution discounts on *INPS Artigiani / Commercianti* (*IVS*).
///
/// Encoding discounts as an enum guarantees non-cumulability at the type level
/// (*L. 190/2014*, *L. 449/1997*, *L. 207/2024 art. 1 c. 186*, *Circ. INPS 83/2025*).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum InpsDiscount {
    /// No *IVS* discount applied (`100%` contribution).
    #[default]
    None,
    /// Optional `-35%` reduction for *Regime Forfettario* artisans and merchants (*L. 190/2014*).
    FlatRate35Percent,
    /// `-50%` reduction for *INPS* pensioners aged 65 and older (*L. 449/1997*).
    SeniorOver65FiftyPercent,
    /// `-50%` reduction on the pure `24%` *IVS* share for 36 months for first-time 2025 enrollees
    /// (*L. 207/2024 art. 1 c. 186* & *Circ. INPS 83/2025*; `0.48%` merchant *indennizzo* stays whole).
    FirstEnrollment2025FiftyPercent,
}

/// Social-security enrollment and reduction settings attached to a [`TaxProfile`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SocialSecuritySettings {
    /// Enrolled social-security fund.
    pub fund: SocialSecurityFund,
    /// Optional mutually exclusive *INPS Artigiani / Commercianti* discount.
    pub inps_discount: InpsDiscount,
    /// Selects the reduced `24%` *INPS Gestione Separata* rate (other mandatory coverage or pensioner).
    pub other_mandatory_coverage: bool,
    /// Indicates contribution seniority prior to 1996 (uses the lower *INPS IVS* ceiling).
    pub pre_1996_seniority: bool,
}

impl SocialSecuritySettings {
    /// Creates default settings for `fund` with no special discounts enabled.
    #[must_use]
    pub const fn new(fund: SocialSecurityFund) -> Self {
        Self {
            fund,
            inps_discount: InpsDiscount::None,
            other_mandatory_coverage: false,
            pre_1996_seniority: false,
        }
    }
}

/// Core taxpayer configuration describing the tax regime and social-security rules.
///
/// Build a `TaxProfile` once using its fluent constructors, then call
/// [`TaxProfile::calculate_revenue`] or [`TaxProfile::calculate`] to obtain a
/// complete [`TaxReport`] (taxable base, income tax, social security, effective rates,
/// and the *Saldo e Acconto* payment schedule).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TaxProfile {
    /// Optional owner identifier for multi-tenant ledger isolation.
    pub owner_id: Option<ProfileId>,
    /// Selected income-tax regime.
    pub regime: TaxRegime,
    /// Optional social-security enrollment configuration.
    pub social_security: Option<SocialSecuritySettings>,
    /// Whether an ordinary *Partita IVA* taxpayer (freelancer / sole proprietor) is subject to
    /// *ISA* (*Indici Sintetici di Affidabilità*), applying the `50% / 50%` (`<= 206.00 €` single
    /// November installment) advance regime under *Art. 58 D.L. 124/2019 (conv. L. 157/2019)* and
    /// *Ris. AdE n. 93/E/2019* instead of the non-ISA `40% / 60%` (`< 257.52 €`) schedule.
    #[serde(default)]
    pub isa_subject: bool,
}

impl TaxProfile {
    /// Creates a flat-rate (*Regime Forfettario*) profile for the given [`ActivitySector`].
    #[must_use]
    pub const fn flat_rate(sector: ActivitySector) -> Self {
        Self {
            owner_id: None,
            regime: TaxRegime::FlatRate(FlatRateSettings {
                sector,
                startup: false,
                activity_start_year: None,
            }),
            social_security: None,
            isa_subject: true,
        }
    }

    /// Creates a flat-rate (*Regime Forfettario*) profile by resolving an official **ATECO** code
    /// (dotted `"62.01.00"` / `"62.10.00"` or undotted `"620100"` / `"621000"`), preferring the
    /// latest `ATECO 2025` edition and falling back across `ATECO 2022`, `2021`, and `2007`.
    ///
    /// # Errors
    ///
    /// Returns [`TaxError::InvalidAtecoCode`] if `ateco_code` is unknown or ambiguous.
    pub fn flat_rate_from_ateco(ateco_code: &str) -> Result<Self> {
        Self::flat_rate_from_ateco_in_year(crate::constants::LATEST_FINALIZED_YEAR, ateco_code)
    }

    /// Creates a flat-rate (*Regime Forfettario*) profile by resolving `ateco_code` for calendar
    /// tax `year` (`2016..=2027`).
    ///
    /// # Errors
    ///
    /// Returns [`TaxError::UnsupportedYear`] if `year` is out of range, or
    /// [`TaxError::InvalidAtecoCode`] if `ateco_code` is unknown or ambiguous.
    pub fn flat_rate_from_ateco_in_year(year: i32, ateco_code: &str) -> Result<Self> {
        let resolved = crate::ateco::resolve_ateco_for_year(year, ateco_code)?;
        Ok(Self::flat_rate(resolved.sector))
    }

    /// Creates an ordinary progressive-*IRPEF* (*Regime Ordinario*) profile.
    #[must_use]
    pub const fn ordinary() -> Self {
        Self {
            owner_id: None,
            regime: TaxRegime::Ordinary,
            social_security: None,
            isa_subject: false,
        }
    }

    /// Creates an investment-only profile (zero work or business income).
    #[must_use]
    pub const fn investment_only() -> Self {
        Self {
            owner_id: None,
            regime: TaxRegime::InvestmentOnly,
            social_security: None,
            isa_subject: false,
        }
    }

    /// Attaches a validated [`ProfileId`] owner for ledger isolation checks.
    #[must_use]
    pub fn with_owner(mut self, owner_id: ProfileId) -> Self {
        self.owner_id = Some(owner_id);
        self
    }

    /// Marks an ordinary *Partita IVA* profile as subject to *ISA* (`50% / 50%` June/November
    /// advance installments from `2019` onwards per *Art. 58 D.L. 124/2019* & *Ris. AdE 93/E/2019*).
    #[must_use]
    pub const fn isa_subject(mut self, enabled: bool) -> Self {
        self.isa_subject = enabled;
        self
    }

    /// Enables or disables the `5%` startup rate (effective when `regime` is [`TaxRegime::FlatRate`]).
    #[must_use]
    pub const fn startup(mut self, enabled: bool) -> Self {
        if let TaxRegime::FlatRate(ref mut settings) = self.regime {
            settings.startup = enabled;
        }
        self
    }

    /// Sets the calendar year the business started to automatically verify the 5-year startup window.
    #[must_use]
    pub const fn activity_start_year(mut self, start_year: i32) -> Self {
        if let TaxRegime::FlatRate(ref mut settings) = self.regime {
            settings.activity_start_year = Some(start_year);
        }
        self
    }

    /// Enrolls the profile in a [`SocialSecurityFund`] with default flags.
    #[must_use]
    pub const fn social_security(mut self, fund: SocialSecurityFund) -> Self {
        self.social_security = Some(SocialSecuritySettings::new(fund));
        self
    }

    /// Enrolls the profile using explicit [`SocialSecuritySettings`].
    #[must_use]
    pub const fn social_security_settings(mut self, settings: SocialSecuritySettings) -> Self {
        self.social_security = Some(settings);
        self
    }

    /// Sets the mutually exclusive [`InpsDiscount`] on the profile's *INPS* scheme.
    #[must_use]
    pub const fn inps_discount(mut self, discount: InpsDiscount) -> Self {
        if let Some(ref mut ss) = self.social_security {
            ss.inps_discount = discount;
        }
        self
    }

    /// Convenience setter for [`InpsDiscount::FlatRate35Percent`] (`-35%` *INPS Artigiani / Commercianti*).
    #[must_use]
    pub const fn flat_rate_inps_discount(self, enabled: bool) -> Self {
        if enabled {
            self.inps_discount(InpsDiscount::FlatRate35Percent)
        } else {
            self.inps_discount(InpsDiscount::None)
        }
    }

    /// Convenience setter for [`InpsDiscount::SeniorOver65FiftyPercent`] (`-50%` over-65 pensioner).
    #[must_use]
    pub const fn senior_over_65(self, enabled: bool) -> Self {
        if enabled {
            self.inps_discount(InpsDiscount::SeniorOver65FiftyPercent)
        } else {
            self.inps_discount(InpsDiscount::None)
        }
    }

    /// Enables or disables the reduced `24%` *INPS Gestione Separata* rate for taxpayers with other coverage.
    #[must_use]
    pub const fn other_mandatory_coverage(mut self, enabled: bool) -> Self {
        if let Some(ref mut ss) = self.social_security {
            ss.other_mandatory_coverage = enabled;
        }
        self
    }

    /// Sets whether the taxpayer has pre-1996 contribution seniority.
    #[must_use]
    pub const fn pre_1996_seniority(mut self, enabled: bool) -> Self {
        if let Some(ref mut ss) = self.social_security {
            ss.pre_1996_seniority = enabled;
        }
        self
    }

    /// Quickest calculation entry point: computes all taxes, contributions, and *Saldo e Acconto*
    /// for `year` from gross turnover/income (`revenue`) alone.
    ///
    /// # Errors
    ///
    /// Returns [`TaxError::UnsupportedYear`] if `year` is not `2025` or `2026`.
    pub fn calculate_revenue(&self, year: i32, revenue: Money) -> Result<TaxReport> {
        let input = YearInput::from_revenue(revenue);
        self.calculate(year, &input)
    }

    /// Computes a full [`TaxReport`] for `year` using built-in statutory constants and `input`.
    ///
    /// # Errors
    ///
    /// Returns [`TaxError::UnsupportedYear`] if `year` has no built-in constants, or
    /// [`TaxError::UnauthorizedProfile`] if `input.ledger` belongs to a different [`ProfileId`].
    pub fn calculate(&self, year: i32, input: &YearInput) -> Result<TaxReport> {
        let constants = YearConstants::for_year(year)?;
        self.calculate_with_constants(&constants, input)
    }

    /// Computes a full [`TaxReport`] using explicit [`YearConstants`] (useful for custom simulations).
    ///
    /// # Errors
    ///
    /// Returns [`TaxError::UnauthorizedProfile`] if `input.ledger` belongs to a different [`ProfileId`].
    pub fn calculate_with_constants(
        &self,
        constants: &YearConstants,
        input: &YearInput,
    ) -> Result<TaxReport> {
        compute_report(self, constants, input)
    }
}

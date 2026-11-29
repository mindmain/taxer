//! Official Italian **ATECO** economic-activity classifications (`ATECO 2007`, `ATECO 2021`,
//! `ATECO 2022`, and `ATECO 2025`), statutory *Regime Forfettario* sector groups
//! (*Allegato 4 L. 190/2014* & *Allegato 2 L. 145/2018*), and year-aware profitability
//! coefficient & revenue-cap resolution (*Art. 1 D.Lgs. 12 giugno 2025, n. 81*).
//!
//! Both dotted ISTAT / *Camera di Commercio* codes (e.g. `"62.01.00"`) and undotted 6-digit
//! *Agenzia delle Entrate / Quadro LM* codes (e.g. `"620100"`) are accepted everywhere.

use serde::{Deserialize, Serialize};

use crate::constants::YearConstants;
use crate::error::{Result, TaxError};
use crate::money::{Money, Rate};
use crate::profile::ActivitySector;

#[path = "ateco_data.rs"]
mod ateco_data;

/// Official ISTAT **ATECO** classification edition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum AtecoVersion {
    /// Original **ATECO 2007** classification (in force `2008..=2020`; baseline referenced by
    /// *Allegato 4 L. 190/2014* and *Allegato 2 L. 145/2018*).
    Ateco2007,
    /// **ATECO 2007 — Aggiornamento 2021** (in force in `2021`).
    Ateco2021,
    /// **ATECO 2007 — Aggiornamento 2022** (in force `2022..=2024`, and transitional fiscal
    /// reference prior to April 1, 2025).
    Ateco2022,
    /// **ATECO 2025** (*NACE Rev. 2.1*, effective January 1, 2025 / operational April 1, 2025),
    /// mapped to *Allegato 4 L. 190/2014* profitability coefficients via the official 2026 ISTAT
    /// bidirectional correspondence table pursuant to *Art. 1 D.Lgs. 12 giugno 2025, n. 81*.
    Ateco2025,
}

impl AtecoVersion {
    /// All bundled official ISTAT **ATECO** editions in chronological order.
    pub const ALL: [Self; 4] = [
        Self::Ateco2007,
        Self::Ateco2021,
        Self::Ateco2022,
        Self::Ateco2025,
    ];

    /// Returns the primary **ATECO** edition in force during calendar tax `year`.
    #[must_use]
    pub const fn for_year(year: i32) -> Self {
        if year <= 2020 {
            Self::Ateco2007
        } else if year == 2021 {
            Self::Ateco2021
        } else if year <= 2024 {
            Self::Ateco2022
        } else {
            Self::Ateco2025
        }
    }

    /// Official Italian label of this **ATECO** edition.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Ateco2007 => "ATECO 2007",
            Self::Ateco2021 => "ATECO 2007 (aggiornamento 2021)",
            Self::Ateco2022 => "ATECO 2007 (aggiornamento 2022)",
            Self::Ateco2025 => "ATECO 2025",
        }
    }

    /// Complete hierarchical list of official ISTAT entries for this edition
    /// (`Sezioni`, `Divisioni`, `Gruppi`, `Classi`, `Categorie`, and 6-digit `Sottocategorie`).
    #[must_use]
    pub fn entries(self) -> &'static [AtecoEntry] {
        match self {
            Self::Ateco2007 => ateco_data::ATECO_2007_ENTRIES,
            Self::Ateco2021 => ateco_data::ATECO_2021_ENTRIES,
            Self::Ateco2022 => ateco_data::ATECO_2022_ENTRIES,
            Self::Ateco2025 => ateco_data::ATECO_2025_ENTRIES,
        }
    }

    /// Iterator over operational 6-digit *Partita IVA* subcategories (`XX.XX.XX`) in this edition.
    pub fn subcategories(self) -> impl Iterator<Item = &'static AtecoEntry> {
        self.entries()
            .iter()
            .filter(|e| e.level == AtecoLevel::Subcategory)
    }

    /// Looks up `code` (dotted `"62.01.00"` or undotted `"620100"`) within this specific edition.
    #[must_use]
    pub fn lookup(self, code: &str) -> Option<&'static AtecoEntry> {
        let norm = normalize_ateco_code(code)?;
        self.entries().iter().find(|e| e.code == norm)
    }
}

/// Hierarchical depth of an [`AtecoEntry`] in the ISTAT tree (`1..=6`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum AtecoLevel {
    /// Level 1 — *Sezione* (single letter `"A"`..`"V"`).
    Section,
    /// Level 2 — *Divisione* (`"01"`..`"99"`).
    Division,
    /// Level 3 — *Gruppo* (`"XX.X"`).
    Group,
    /// Level 4 — *Classe* (`"XX.XX"`).
    Class,
    /// Level 5 — *Categoria* (`"XX.XX.X"`).
    Category,
    /// Level 6 — *Sottocategoria* (`"XX.XX.XX"`, operational 6-digit *Partita IVA* code).
    Subcategory,
}

impl AtecoLevel {
    /// Numeric hierarchy depth (`1` for [`Self::Section`] through `6` for [`Self::Subcategory`]).
    #[must_use]
    pub const fn depth(self) -> u8 {
        match self {
            Self::Section => 1,
            Self::Division => 2,
            Self::Group => 3,
            Self::Class => 4,
            Self::Category => 5,
            Self::Subcategory => 6,
        }
    }
}

/// Single official ISTAT **ATECO** classification node with its Italian/English title and
/// *Regime Forfettario* profitability-sector mapping.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct AtecoEntry {
    /// **ATECO** edition (`2007`, `2021`, `2022`, or `2025`).
    pub version: AtecoVersion,
    /// Canonical dotted ISTAT code (e.g. `"62.01.00"` or `"62.10.00"`).
    pub code: &'static str,
    /// Official Italian ISTAT title (*declaratoria*).
    pub title: &'static str,
    /// Official English ISTAT / *NACE* title when published (`Some` for all `ATECO 2025` entries).
    pub title_en: Option<&'static str>,
    /// Tree hierarchy level (`Section` .. `Subcategory`).
    pub level: AtecoLevel,
    /// Statutory *Regime Forfettario* sector (*Allegato 4 L. 190/2014* / *Allegato 2 L. 145/2018*).
    ///
    /// Always `Some(...)` for every operational 6-digit [`AtecoLevel::Subcategory`] and for every
    /// higher-level node whose descendants all share the same sector; `None` only on mixed headers
    /// (such as Section `"G"` or Division `"46"` / `"47"`).
    pub sector: Option<ActivitySector>,
    /// For `ATECO 2025` subcategories, the primary corresponding `ATECO 2007/2022` 6-digit code
    /// from the official ISTAT correspondence table used under *Art. 1 D.Lgs. 81/2025*.
    pub primary_legacy_2022_code: Option<&'static str>,
    /// Secondary *Regime Forfettario* sectors when an `ATECO 2025` subcategory partially absorbed
    /// activities from another *Allegato 4* group in the ISTAT many-to-many table (empty otherwise).
    pub alternate_sectors: &'static [ActivitySector],
}

impl AtecoEntry {
    /// Returns `true` if this entry is an operational 6-digit *Partita IVA* subcategory (`XX.XX.XX`).
    #[must_use]
    pub const fn is_operational(&self) -> bool {
        matches!(self.level, AtecoLevel::Subcategory)
    }

    /// Returns the undotted compact code used in *Agenzia delle Entrate* filings and *Quadro LM*
    /// (e.g. `"620100"` for `"62.01.00"`).
    #[must_use]
    pub fn compact_code(&self) -> String {
        self.code.chars().filter(|&c| c != '.').collect()
    }

    /// Statutory *Regime Forfettario* profitability coefficient (`40%`, `54%`, `62%`, `67%`,
    /// `78%`, or `86%`), or `None` if this entry is a mixed top-level header.
    ///
    /// Note: Under *Allegato 4 L. 190/2014*, *Allegato 2 L. 145/2018*, and *Art. 1 D.Lgs. 81/2025*,
    /// the profitability percentages of the 9 statutory sectors have remained unchanged across
    /// `2015..=2026` (while annual revenue caps changed across `2015`, `2016..=2018`, `2019..=2022`,
    /// and `2023+`; see [`Self::revenue_cap_for_year`]).
    #[must_use]
    pub const fn profitability_coefficient(&self) -> Option<Rate> {
        match self.sector {
            Some(sec) => Some(sec.profitability_coefficient()),
            None => None,
        }
    }

    /// Validates `year` (`2016..=2027`) and returns the statutory *Regime Forfettario*
    /// profitability coefficient applicable in `year`.
    ///
    /// # Errors
    ///
    /// Returns [`TaxError::UnsupportedYear`] if `year` is outside the supported statutory horizon.
    pub fn profitability_coefficient_for_year(&self, year: i32) -> Result<Option<Rate>> {
        let _ = YearConstants::for_year(year)?;
        Ok(self.profitability_coefficient())
    }

    /// Validates `year` (`2016..=2027`) and returns the statutory *Regime Forfettario* annual
    /// revenue cap applicable to this ATECO entry in `year` (`25,000 € .. 50,000 €` by sector in
    /// `2016..=2018`, `65,000 €` in `2019..=2022`, and `85,000 €` from `2023` onwards).
    ///
    /// # Errors
    ///
    /// Returns [`TaxError::UnsupportedYear`] if `year` is outside the supported statutory horizon.
    pub fn revenue_cap_for_year(&self, year: i32) -> Result<Option<Money>> {
        match self.sector {
            Some(sec) => sec.revenue_cap_for_year(year).map(Some),
            None => {
                let _ = YearConstants::for_year(year)?;
                Ok(None)
            }
        }
    }
}

/// Row of the statutory 9-group *Regime Forfettario* table (*Allegato 4 L. 190/2014* &
/// *Allegato 2 L. 145/2018*), including historical revenue thresholds (`2015`, `2016..=2018`,
/// `2019..=2022`, `2023+`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct AtecoSectorGroup {
    /// Progressive row number (`1..=9`) in *Allegato 4 L. 190/2014* / *Allegato 2 L. 145/2018*.
    pub group_number: u8,
    /// Mapped [`ActivitySector`] enum variant.
    pub sector: ActivitySector,
    /// Official Italian group title (*Gruppo di settore*).
    pub title_it: &'static str,
    /// English group title.
    pub title_en: &'static str,
    /// Official *ATECO 2007* division/code range expression printed in *Allegato 4*.
    pub ateco_2007_codes_label: &'static str,
    /// Statutory profitability coefficient (*coefficiente di redditività*).
    pub profitability_coefficient: Rate,
    /// Original `2015` revenue cap (*Allegato 4 L. 190/2014* initial wording, `15,000 € .. 40,000 €`).
    pub revenue_cap_2015: Money,
    /// `2016..=2018` revenue cap (*L. 208/2015 art. 1 c. 112*, `25,000 € .. 50,000 €`).
    pub revenue_cap_2016_2018: Money,
    /// `2019..=2022` unified revenue cap (*L. 145/2018 art. 1 c. 9*, `65,000 €`).
    pub revenue_cap_2019_2022: Money,
    /// `2023+` unified revenue cap (*L. 197/2022 art. 1 c. 54*, `85,000 €`).
    pub revenue_cap_2023_onwards: Money,
}

/// Complete 9-row statutory table from *Allegato 4 L. 190/2014* and *Allegato 2 L. 145/2018*.
pub const STATUTORY_ATECO_SECTORS: [AtecoSectorGroup; 9] = [
    AtecoSectorGroup {
        group_number: 1,
        sector: ActivitySector::FoodIndustry,
        title_it: "Industrie alimentari e delle bevande",
        title_en: "Food and beverage manufacturing",
        ateco_2007_codes_label: "10 - 11",
        profitability_coefficient: Rate::from_percent(40),
        revenue_cap_2015: Money::from_euros(35_000),
        revenue_cap_2016_2018: Money::from_euros(45_000),
        revenue_cap_2019_2022: Money::from_euros(65_000),
        revenue_cap_2023_onwards: Money::from_euros(85_000),
    },
    AtecoSectorGroup {
        group_number: 2,
        sector: ActivitySector::WholesaleAndRetail,
        title_it: "Commercio all'ingrosso e al dettaglio",
        title_en: "Wholesale and retail trade",
        ateco_2007_codes_label: "45 - da 46.2 a 46.9 - da 47.1 a 47.7 - 47.9",
        profitability_coefficient: Rate::from_percent(40),
        revenue_cap_2015: Money::from_euros(40_000),
        revenue_cap_2016_2018: Money::from_euros(50_000),
        revenue_cap_2019_2022: Money::from_euros(65_000),
        revenue_cap_2023_onwards: Money::from_euros(85_000),
    },
    AtecoSectorGroup {
        group_number: 3,
        sector: ActivitySector::StreetVendingFood,
        title_it: "Commercio ambulante di prodotti alimentari e bevande",
        title_en: "Street vending of food and beverages",
        ateco_2007_codes_label: "47.81",
        profitability_coefficient: Rate::from_percent(40),
        revenue_cap_2015: Money::from_euros(30_000),
        revenue_cap_2016_2018: Money::from_euros(40_000),
        revenue_cap_2019_2022: Money::from_euros(65_000),
        revenue_cap_2023_onwards: Money::from_euros(85_000),
    },
    AtecoSectorGroup {
        group_number: 4,
        sector: ActivitySector::StreetVendingOther,
        title_it: "Commercio ambulante di altri prodotti",
        title_en: "Street vending of non-food goods",
        ateco_2007_codes_label: "da 47.82 a 47.89",
        profitability_coefficient: Rate::from_percent(54),
        revenue_cap_2015: Money::from_euros(20_000),
        revenue_cap_2016_2018: Money::from_euros(30_000),
        revenue_cap_2019_2022: Money::from_euros(65_000),
        revenue_cap_2023_onwards: Money::from_euros(85_000),
    },
    AtecoSectorGroup {
        group_number: 5,
        sector: ActivitySector::ConstructionAndRealEstate,
        title_it: "Costruzioni e attività immobiliari",
        title_en: "Construction and real-estate activities",
        ateco_2007_codes_label: "41 - 42 - 43 - 68",
        profitability_coefficient: Rate::from_percent(86),
        revenue_cap_2015: Money::from_euros(15_000),
        revenue_cap_2016_2018: Money::from_euros(25_000),
        revenue_cap_2019_2022: Money::from_euros(65_000),
        revenue_cap_2023_onwards: Money::from_euros(85_000),
    },
    AtecoSectorGroup {
        group_number: 6,
        sector: ActivitySector::CommerceIntermediaries,
        title_it: "Intermediari del commercio",
        title_en: "Trade intermediaries and commercial agents",
        ateco_2007_codes_label: "46.1",
        profitability_coefficient: Rate::from_percent(62),
        revenue_cap_2015: Money::from_euros(15_000),
        revenue_cap_2016_2018: Money::from_euros(25_000),
        revenue_cap_2019_2022: Money::from_euros(65_000),
        revenue_cap_2023_onwards: Money::from_euros(85_000),
    },
    AtecoSectorGroup {
        group_number: 7,
        sector: ActivitySector::HospitalityAndRestaurants,
        title_it: "Attività dei servizi di alloggio e di ristorazione",
        title_en: "Hospitality and restaurant services",
        ateco_2007_codes_label: "55 - 56",
        profitability_coefficient: Rate::from_percent(40),
        revenue_cap_2015: Money::from_euros(40_000),
        revenue_cap_2016_2018: Money::from_euros(50_000),
        revenue_cap_2019_2022: Money::from_euros(65_000),
        revenue_cap_2023_onwards: Money::from_euros(85_000),
    },
    AtecoSectorGroup {
        group_number: 8,
        sector: ActivitySector::Professional,
        title_it: "Attività professionali, scientifiche, tecniche, sanitarie, di istruzione, servizi finanziari ed assicurativi",
        title_en: "Professional, scientific, technical, healthcare, education, financial, and insurance activities",
        ateco_2007_codes_label: "64 - 65 - 66 - 69 - 70 - 71 - 72 - 73 - 74 - 75 - 85 - 86 - 87 - 88",
        profitability_coefficient: Rate::from_percent(78),
        revenue_cap_2015: Money::from_euros(15_000),
        revenue_cap_2016_2018: Money::from_euros(30_000),
        revenue_cap_2019_2022: Money::from_euros(65_000),
        revenue_cap_2023_onwards: Money::from_euros(85_000),
    },
    AtecoSectorGroup {
        group_number: 9,
        sector: ActivitySector::OtherActivities,
        title_it: "Altre attività economiche",
        title_en: "Other economic activities (including ICT/software 58-63, manufacturing, crafts, transport, personal services)",
        ateco_2007_codes_label: "01 - 02 - 03 - 05 - 06 - 07 - 08 - 09 - da 12 a 33 - 35 - da 36 a 39 - da 49 a 53 - da 58 a 63 - da 77 a 82 - 84 - da 90 a 93 - 94 - 95 - 96 - 97 - 98 - 99",
        profitability_coefficient: Rate::from_percent(67),
        revenue_cap_2015: Money::from_euros(20_000),
        revenue_cap_2016_2018: Money::from_euros(30_000),
        revenue_cap_2019_2022: Money::from_euros(65_000),
        revenue_cap_2023_onwards: Money::from_euros(85_000),
    },
];

/// Year-resolved **ATECO** fiscal metadata for *Regime Forfettario*.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct AtecoYearResolution {
    /// Calendar tax year evaluated.
    pub year: i32,
    /// Matched official ISTAT entry.
    pub entry: &'static AtecoEntry,
    /// Unambiguous statutory [`ActivitySector`].
    pub sector: ActivitySector,
    /// Statutory profitability coefficient active in `year`.
    pub profitability_coefficient: Rate,
    /// Statutory *Regime Forfettario* revenue cap active in `year`.
    pub revenue_cap: Money,
}

/// Normalizes a dotted (`"62.01.00"`), spaced (`"62 01 00"`), hyphenated (`"62-01-00"`), or
/// undotted *Agenzia delle Entrate* (`"620100"`) **ATECO** code into canonical ISTAT notation.
#[must_use]
pub fn normalize_ateco_code(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.len() == 1 && trimmed.chars().all(|c| c.is_ascii_alphabetic()) {
        return Some(trimmed.to_ascii_uppercase());
    }
    let digits_and_dots: String = trimmed
        .chars()
        .filter_map(|c| match c {
            '0'..='9' => Some(c),
            '.' | '-' | '/' | ' ' => Some('.'),
            _ => None,
        })
        .collect();
    if digits_and_dots.len() != trimmed.len() {
        return None;
    }
    let only_digits: String = digits_and_dots.chars().filter(char::is_ascii_digit).collect();
    match only_digits.len() {
        2 => Some(only_digits),
        3 => Some(format!("{}.{}", &only_digits[0..2], &only_digits[2..3])),
        4 => Some(format!("{}.{}", &only_digits[0..2], &only_digits[2..4])),
        5 => Some(format!(
            "{}.{}.{}",
            &only_digits[0..2],
            &only_digits[2..4],
            &only_digits[4..5]
        )),
        6 => Some(format!(
            "{}.{}.{}",
            &only_digits[0..2],
            &only_digits[2..4],
            &only_digits[4..6]
        )),
        _ => None,
    }
}

/// Looks up an **ATECO** code inside a specific [`AtecoVersion`].
#[must_use]
pub fn lookup_ateco(version: AtecoVersion, code: &str) -> Option<&'static AtecoEntry> {
    version.lookup(code)
}

/// Looks up an **ATECO** code preferring the official edition active in `year`
/// ([`AtecoVersion::for_year`]), and gracefully falling back across the remaining ISTAT editions
/// (`Ateco2025`, `Ateco2022`, `Ateco2021`, `Ateco2007`) when a taxpayer record carries a code
/// from an earlier or newer classification.
#[must_use]
pub fn lookup_ateco_for_year(year: i32, code: &str) -> Option<&'static AtecoEntry> {
    let norm = normalize_ateco_code(code)?;
    let primary = AtecoVersion::for_year(year);
    if let Some(hit) = primary.entries().iter().find(|e| e.code == norm) {
        return Some(hit);
    }
    let fallback_order = [
        AtecoVersion::Ateco2025,
        AtecoVersion::Ateco2022,
        AtecoVersion::Ateco2021,
        AtecoVersion::Ateco2007,
    ];
    for ver in fallback_order {
        if ver != primary {
            if let Some(hit) = ver.entries().iter().find(|e| e.code == norm) {
                return Some(hit);
            }
        }
    }
    None
}

/// Resolves `code` for `year` (`2016..=2027`) into its [`AtecoEntry`], [`ActivitySector`],
/// profitability coefficient, and year-specific *Regime Forfettario* revenue cap.
///
/// # Errors
///
/// - [`TaxError::UnsupportedYear`] if `year` is outside `2016..=2027`.
/// - [`TaxError::InvalidAtecoCode`] if `code` is unknown or refers to a mixed top-level header
///   (such as Section `"G"` or Division `"46"` / `"47"`) that spans multiple profitability rates.
pub fn resolve_ateco_for_year(year: i32, code: &str) -> Result<AtecoYearResolution> {
    let _ = YearConstants::for_year(year)?;
    let entry = lookup_ateco_for_year(year, code).ok_or_else(|| TaxError::InvalidAtecoCode {
        code: code.to_owned(),
        reason: "code not found in any official ISTAT ATECO classification (2007, 2021, 2022, 2025)"
            .to_owned(),
    })?;
    let sector = entry.sector.ok_or_else(|| TaxError::InvalidAtecoCode {
        code: code.to_owned(),
        reason: format!(
            "ATECO {} ({:?}) spans multiple profitability coefficients; specify a more granular code",
            entry.code, entry.level
        ),
    })?;
    let revenue_cap = sector.revenue_cap_for_year(year)?;
    Ok(AtecoYearResolution {
        year,
        entry,
        sector,
        profitability_coefficient: sector.profitability_coefficient(),
        revenue_cap,
    })
}

/// Case-insensitive search across `code`, Italian `title`, and optional English `title_en`
/// within `version` (optionally restricted to operational 6-digit *Partita IVA* subcategories).
#[must_use]
pub fn search_ateco(
    version: AtecoVersion,
    query: &str,
    only_operational: bool,
) -> Vec<&'static AtecoEntry> {
    let q = query.trim().to_lowercase();
    let q_norm = normalize_ateco_code(query);
    version
        .entries()
        .iter()
        .filter(|e| !only_operational || e.is_operational())
        .filter(|e| {
            if q.is_empty() {
                return true;
            }
            if let Some(ref n) = q_norm {
                if e.code.starts_with(n) {
                    return true;
                }
            }
            e.code.to_lowercase().contains(&q)
                || e.compact_code().contains(&q)
                || e.title.to_lowercase().contains(&q)
                || e.title_en.is_some_and(|en| en.to_lowercase().contains(&q))
        })
        .collect()
}

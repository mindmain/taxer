# taxer

Minimal, exact-arithmetic **Rust library** for **Italian personal, freelance, partnership, corporate, VAT (*IVA*), and Modello F24 taxation** across the **11-year statutory window `2016..=2026`**:

- **11 Years of Built-In Statutory Constants (`2016..=2026`)**:
  - *IRPEF* brackets (`5` brackets `2016–2021`, `4` brackets `2022–2023`, `3` brackets `2024–2025` & `2026` `33%` middle), `19%` credit traceability (`2020+`), `120k–240k €` phase-out, and high-income cuts (`-260 €` in 2024; `-440 €` in 2026).
  - *Regime Forfettario* ATECO caps (`25k–50k €` in `2016–2018`, `65k €` in `2019–2022`, `85k €` + `100k €` immediate exit in `2023–2026`) and historical `40%/60%` (`2016–2017`), `90%` transitional (`2018->2019`), and `50%/50%` (`2019–2026`) *Saldo e Acconto* splits.
  - Official *INPS* circulars (`2016..=2026`) for Artisans, Merchants, *Gestione Separata*, and Corporate Directors, plus 8 professional *Casse* and supplementary pension caps (`5,164.57 €` -> `5,300.00 €` in 2026).
  - Corporate *IRES* (`27.50%` in 2016 -> `24%` in `2017–2026`, 2025 `20%` *IRES Premiale*), instrumental *IMU* deductibility (`20% -> 50% -> 60% -> 100%`), accounting *ROL* (`2016–2018`) vs 5-year fiscal *ROL* (`2019–2026`), *IRAP* (incl. 2026 bank/insurance hike), *Società di Comodo* (`2016–2023` full vs `2024–2026` halved), and *TUIR* partial cost deductibility & traceability (`2018+` fuel, `2025+` hospitality/representation/gifts).
- **Invoices, VAT (*IVA*) & Chronological Modello F24 (`vat`)**:
  - Evaluates active and passive invoices (*Art. 19-bis1* objective VAT detractability + *Art. 99 c. 1 TUIR* non-detracted VAT capitalization into cost).
  - Monthly (`6001..6012` + `6013`) and Quarterly-by-Option (`6031..6033` + `6035` + `6099` with `+1%` interest) *LIPE* liquidations (`25.82 €` threshold `2016–2023` -> `100.00 €` + Dec 16 settlement `2024–2026`, `88%` Dec 27 *Acconto IVA*).
  - Builds unified chronological **Modello F24** schedules (`Erario`, `Regioni`, `INPS` incl. *Quadro RR* `AF/CF`, `AP/CP` `50%+50%`, and `PXX/P10` `40%+40%=80%`).
- **Multi-Year Engine & Sliding Windows (`multi_year`)**:
  - Processes multi-year invoice/tax archives (`2016..=2026`) or slices to the last `N` years (e.g. last 5 years out of 10), chaining ledgers and advances automatically while emitting structured `SimulationWarning`s when intermediate years are missing.
- **Pure & Safe Library**: zero CLI, zero external JSON/YAML files, minimal dependencies (`rust_decimal`, `serde`, `thiserror`), `#![forbid(unsafe_code)]`, `#![warn(missing_docs)]`, zero panics.

## Personal & Multi-Year Window Example

```rust
use taxer::{
    ActiveInvoice, ActivitySector, Money, PersonalYearEntry, SocialSecurityFund, TaxProfile,
    VatRate,
};

fn main() -> taxer::Result<()> {
    let profile = TaxProfile::flat_rate(ActivitySector::Professional)
        .social_security(SocialSecurityFund::InpsSeparate);

    // 10 years of invoices (2017..=2026), evaluating the most recent 5 years (2022..=2026):
    let entries: Vec<PersonalYearEntry> = (2017..=2026)
        .map(|year| PersonalYearEntry {
            year,
            active_invoices: vec![ActiveInvoice::new(6, Money::from_euros(50_000), VatRate::ZeroExempt)],
            ..Default::default()
        })
        .collect();

    let multi = profile.calculate_multi_year(entries, Some(5))?;
    for yr in &multi.years {
        println!(
            "{}: tax={}, balance={}, F24 events={}",
            yr.year,
            yr.tax_report.total_tax,
            yr.tax_report.payment_schedule.balance_due,
            yr.f24_schedule.events.len()
        );
    }
    Ok(())
}
```

## Corporate Invoices, VAT & F24 Example

```rust
use taxer::{
    compute_invoices_and_vat, ActiveInvoice, CorporateInput, CorporateProfile, ExpenseCategory,
    Money, PassiveInvoice, Rate, Shareholder, VatPeriodicity, VatRate, VehicleCategory,
};

fn main() -> taxer::Result<()> {
    let (agg, vat) = compute_invoices_and_vat(
        2026,
        VatPeriodicity::QuarterlyByOption,
        &[ActiveInvoice::new(3, Money::from_euros(250_000), VatRate::Standard22)],
        &[PassiveInvoice::new(
            3,
            Money::from_euros(20_000),
            VatRate::Standard22,
            ExpenseCategory::VehiclePurchase {
                category: VehicleCategory::UnassignedCorporate,
                depreciation_rate: Rate::from_percent(25),
            },
        )],
        Money::ZERO,
        Money::from_euros(5_000),
    )?;

    let srl = CorporateProfile::srl()
        .isa_subject(true)
        .add_shareholder(Shareholder::individual("Founder", Rate::ONE_HUNDRED_PERCENT));
    let report = srl.calculate(
        2026,
        &CorporateInput {
            revenue: agg.net_revenue,
            deductible_operating_costs: agg.deductible_operating_costs,
            partially_deductible_costs: agg.partially_deductible_costs,
            ..Default::default()
        },
    )?;

    println!("IRES: {} | IRAP: {} | VAT paid: {}", report.ires.net_tax, report.irap.net_tax, vat.total_vat_payments);
    Ok(())
}
```

## Testing

```bash
cargo test
cargo clippy --all-targets --all-features -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps
```

> Informational library: verify statutory rates and thresholds against regulations in force before filing official tax returns.

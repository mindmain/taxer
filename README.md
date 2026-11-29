# taxer

Minimal, exact-arithmetic **Rust library** for **Italian personal, freelance, partnership, corporate, VAT (*IVA*), and Modello F24 taxation** across **`2016..=2027`** (`2016..=2026` finalized statutory constants + **`2027`** `+1` *legislazione vigente* forecast; `2028+` rejected with `UnsupportedYear`):

- **12 Years of Built-In Constants (`2016..=2027`)**:
  - *IRPEF* brackets (`5` brackets `2016–2021`, `4` brackets `2022–2023`, `3` brackets `2024–2025` & `2026–2027` `33%` middle), `19%` credit traceability (`2020+`), `120k–240k €` phase-out, and high-income cuts (`-260 €` in 2024; `-440 €` in 2026–2027).
  - *Regime Forfettario* ATECO caps (`25k–50k €` in `2016–2018`, `65k €` in `2019–2022`, `85k €` + `100k €` immediate exit in `2023–2027`), statutory whole-Euro *Quadro LM* & *Quadro RR* declaration rounding (*Art. 1 c. 137 L. 266/2005*), negative `LM35` recapture (*Risposta AdE 400/E/2019*), and historical `40%/60%` (`2016–2017`), `90%` transitional (`2018->2019`), and `50%/50%` (`2019–2027`) *Saldo e Acconto* splits.
  - **Complete Official ISTAT ATECO Catalog (`ateco`)**: embeds all **4 official ISTAT classifications** — `ATECO 2007` (`3,138` nodes / `1,224` 6-digit subcategories), `ATECO 2021` (`3,140` / `1,226`), `ATECO 2022` (`3,157` / `1,241`), and `ATECO 2025` (`3,257` / `1,290` with Italian & English titles and the 2026 ISTAT bidirectional correspondence table for *Art. 1 D.Lgs. 81/2025* transitional *Allegato 4 L. 190/2014* profitability coefficients), plus `STATUTORY_ATECO_SECTORS`, `resolve_ateco_for_year`, `search_ateco`, and `TaxProfile::flat_rate_from_ateco` (accepting both `"62.01.00"` / `"62.10.00"` and undotted `"620100"` / `"621000"`).
  - Official *INPS* circulars (`2016..=2026` + `2027` pre-ISTAT forecast) for Artisans, Merchants (incl. `7.44 €` fixed maternity), *Gestione Separata*, and Corporate Directors, plus 8 professional *Casse* (incl. enacted 2027 *Cassa Forense* `18%` step-up & solidarity rates) and supplementary pension caps (`5,164.57 €` -> `5,300.00 €`).
  - Corporate *IRES* (`27.50%` in 2016 -> `24%` in `2017–2027`, 2025 `20%` *IRES Premiale*), bank passive-interest deductibility (`96%` in 2026 -> `97%` in 2027 per *L. 199/2025*), instrumental *IMU* deductibility (`20% -> 50% -> 60% -> 100%`), accounting *ROL* (`2016–2018`) vs 5-year fiscal *ROL* (`2019–2027`), *IRAP* (incl. 2026–2028 bank/insurance hike), *Società di Comodo*, and *TUIR* partial cost deductibility & traceability.
- **Invoices, Credit Notes (`TD04`/`TD08`), Electronic-Invoice Stamp Duty, VAT (*IVA*) & Chronological Modello F24 (`vat`)**:
  - Evaluates active and passive invoices and credit notes (*Art. 26 c. 2* & *Art. 19-bis1 D.P.R. 633/1972* + *Art. 99 c. 1 TUIR* non-detracted VAT capitalization into cost).
  - Evaluates electronic-invoice virtual stamp duty (*Imposta di bollo sulle fatture elettroniche*, `2.00 €` above `77.47 €` per *D.P.R. 642/1972* & *Art. 6 D.M. 17/06/2014*): dedicated quarterly F24 codes `2521..2524` (*Ris. AdE 42/E/2019*) and `2016–2018` annual `2501`, cumulative `250 €` (`2020–2022`) & `5,000 €` (`2023–2027`, *D.L. 73/2022*) deferral to Sept 30 / Nov 30, client-recharge revenue inclusion & non-deductibility in *Forfettario* (*Risposta AdE 428/2022*), and cash-principle deductibility in *Ordinario* / *IRES* (*Art. 54 & 99 c. 1 TUIR*).
  - Monthly (`6001..6012` + `6013`) and Quarterly-by-Option (`6031..6033` + `6035` + `6099` with `+1%` interest) *LIPE* liquidations (`25.82 €` threshold `2016–2023` -> `100.00 €` + Dec 16 settlement `2024–2027`, `88%` Dec 27 *Acconto IVA*).
  - Builds unified chronological **Modello F24** schedules (`Erario` incl. `2521..2524`/`2501`, `Regioni`, `INPS` incl. *Quadro RR* `AF/CF`, `AP/CP` `50%+50%`, and `PXX/P10` `40%+40%=80%`, automatic vertical & horizontal credit compensation across `1792`/`4001` and `PXX`/`AP`/`CP`, multi-year `LM43` & `Quadro RR` residual credit carryforward, and `2027 -> 2028` advances).
- **Multi-Year Engine & Sliding Windows (`multi_year`)**:
  - Processes multi-year invoice/tax archives (`2016..=2027`) or slices to the last `N` years, chaining ledgers, tax/VAT/INPS advances, and **cash-principle mandatory social-security deductions** automatically while emitting `SimulationWarning`s on missing intermediate years or `2027` provisional forecasts.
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

//! Exact-precision monetary (`Money`) and percentage (`Rate`) newtypes.
//!
//! All calculations use `rust_decimal::Decimal` and explicit commercial rounding
//! (`MidpointAwayFromZero`), avoiding `f64` binary floating-point inaccuracies.

use std::cmp::Ordering;
use std::fmt;
use std::iter::Sum;
use std::ops::{Add, Neg, Sub};
use std::str::FromStr;

use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};

use crate::error::{Result, TaxError};

fn normalize_decimal_separator(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.contains(',') && !trimmed.contains('.') {
        trimmed.replace(',', ".")
    } else {
        trimmed.to_owned()
    }
}

/// Exact monetary amount denominated in Euros (`€`).
///
/// `Money` is immutable, `Copy`, and usable in `const` declarations via
/// [`Money::ZERO`], [`Money::from_euros`], and [`Money::from_cents`].
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Money(Decimal);

impl Money {
    /// Zero Euros (`0.00 €`).
    pub const ZERO: Self = Self(Decimal::ZERO);

    /// Creates a `Money` value from whole Euros (`50_000` -> `50000.00 €`).
    #[must_use]
    pub const fn from_euros(euros: i64) -> Self {
        let negative = euros < 0;
        let abs = euros.unsigned_abs();
        #[allow(clippy::cast_possible_truncation)]
        let lo = abs as u32;
        let mid = (abs >> 32) as u32;
        Self(Decimal::from_parts(lo, mid, 0, negative, 0))
    }

    /// Creates a `Money` value from integer Euro cents (`3_420` -> `34.20 €`).
    #[must_use]
    pub const fn from_cents(cents: i64) -> Self {
        let negative = cents < 0;
        let abs = cents.unsigned_abs();
        #[allow(clippy::cast_possible_truncation)]
        let lo = abs as u32;
        let mid = (abs >> 32) as u32;
        Self(Decimal::from_parts(lo, mid, 0, negative, 2))
    }

    /// Wraps a raw `rust_decimal::Decimal`.
    #[must_use]
    pub const fn from_decimal(value: Decimal) -> Self {
        Self(value)
    }

    /// Parses a decimal string accepting either `.` or `,` as decimal separator.
    ///
    /// # Errors
    ///
    /// Returns [`TaxError::InvalidMoney`] if `input` is not a valid decimal number.
    pub fn parse(input: &str) -> Result<Self> {
        let normalized = normalize_decimal_separator(input);
        let d = Decimal::from_str(&normalized).map_err(|e| TaxError::InvalidMoney {
            input: input.to_owned(),
            reason: e.to_string(),
        })?;
        Ok(Self(d))
    }

    /// Returns the underlying `Decimal`.
    #[must_use]
    pub const fn decimal(self) -> Decimal {
        self.0
    }

    /// Multiplies this amount by `rate` without rounding.
    ///
    /// Call [`Money::round_cents`] or [`Money::round_euros`] to round explicitly.
    #[must_use]
    pub fn mul_rate(self, rate: Rate) -> Self {
        Self(self.0 * rate.decimal())
    }

    /// Divides this amount by a non-zero unsigned integer and rounds to cents.
    #[must_use]
    pub fn div_u32_cents(self, divisor: u32) -> Self {
        if divisor == 0 {
            return Self::ZERO;
        }
        Self(self.0 / Decimal::from(divisor)).round_cents()
    }

    /// Computes `self / denominator` as a [`Rate`], returning [`Rate::ZERO`] when `denominator` is zero.
    #[must_use]
    pub fn ratio_to(self, denominator: Self) -> Rate {
        if denominator.is_zero() {
            Rate::ZERO
        } else {
            Rate::from_fraction(self.0 / denominator.0)
        }
    }

    /// Returns `true` if the amount is exactly zero.
    #[must_use]
    pub fn is_zero(self) -> bool {
        self.0.is_zero()
    }

    /// Returns `true` if the amount is strictly greater than zero.
    #[must_use]
    pub fn is_positive(self) -> bool {
        self.0.is_sign_positive() && !self.0.is_zero()
    }

    /// Returns `true` if the amount is strictly less than zero.
    #[must_use]
    pub fn is_negative(self) -> bool {
        self.0.is_sign_negative() && !self.0.is_zero()
    }

    /// Returns the absolute value.
    #[must_use]
    pub fn abs(self) -> Self {
        Self(self.0.abs())
    }

    /// Returns the smaller of `self` and `other`.
    #[must_use]
    pub fn min_amount(self, other: Self) -> Self {
        if self <= other {
            self
        } else {
            other
        }
    }

    /// Returns the larger of `self` and `other`.
    #[must_use]
    pub fn max_amount(self, other: Self) -> Self {
        if self >= other {
            self
        } else {
            other
        }
    }

    /// Subtracts `rhs`, clamping at [`Money::ZERO`] when the result would be negative.
    #[must_use]
    pub fn saturating_sub_zero(self, rhs: Self) -> Self {
        (self - rhs).max_amount(Self::ZERO)
    }

    /// Commercial half-away-from-zero rounding to 2 decimal places (Euro cents).
    #[must_use]
    pub fn round_cents(self) -> Self {
        Self(
            self.0
                .round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero),
        )
    }

    /// Commercial half-away-from-zero rounding to 0 decimal places (whole Euros).
    #[must_use]
    pub fn round_euros(self) -> Self {
        Self(
            self.0
                .round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero),
        )
    }

    /// Formats the amount with 2 fixed decimal places and no currency symbol (e.g. `"125.01"`).
    #[must_use]
    pub fn format_fixed2(self) -> String {
        format!("{:.2}", self.round_cents().0)
    }

    /// Compares two monetary amounts.
    #[must_use]
    pub fn cmp_amount(self, other: Self) -> Ordering {
        self.0.cmp(&other.0)
    }
}

impl FromStr for Money {
    type Err = TaxError;

    fn from_str(s: &str) -> Result<Self> {
        Self::parse(s)
    }
}

impl Add for Money {
    type Output = Self;

    fn add(self, rhs: Self) -> Self::Output {
        Self(self.0 + rhs.0)
    }
}

impl Sub for Money {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self::Output {
        Self(self.0 - rhs.0)
    }
}

impl Neg for Money {
    type Output = Self;

    fn neg(self) -> Self::Output {
        Self(-self.0)
    }
}

impl Sum for Money {
    fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
        iter.fold(Self::ZERO, |acc, x| acc + x)
    }
}

impl<'a> Sum<&'a Self> for Money {
    fn sum<I: Iterator<Item = &'a Self>>(iter: I) -> Self {
        iter.fold(Self::ZERO, |acc, x| acc + *x)
    }
}

impl fmt::Display for Money {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} €", self.format_fixed2())
    }
}

impl fmt::Debug for Money {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Money({})", self.format_fixed2())
    }
}

/// Exact tax rate, profitability coefficient, or percentage stored as a unit fraction
/// (`26%` is stored internally as `0.26`).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Rate(Decimal);

impl Rate {
    /// Zero rate (`0%`).
    pub const ZERO: Self = Self(Decimal::ZERO);

    /// Hundred percent (`100%` = `1.0`).
    pub const ONE_HUNDRED_PERCENT: Self = Self::from_percent(100);

    /// Creates a `Rate` in `const` context from whole percentage points (`26` -> `26%`).
    #[must_use]
    pub const fn from_percent(percent: u32) -> Self {
        Self(Decimal::from_parts(percent, 0, 0, false, 2))
    }

    /// Creates a `Rate` in `const` context from basis points (`2_607` -> `26.07%`, `4_808` -> `48.08%`).
    #[must_use]
    pub const fn from_bps(basis_points: u32) -> Self {
        Self(Decimal::from_parts(basis_points, 0, 0, false, 4))
    }

    /// Wraps an already-scaled decimal fraction (`0.26` -> `26%`).
    #[must_use]
    pub const fn from_fraction(fraction: Decimal) -> Self {
        Self(fraction)
    }

    /// Parses a percentage string (`"26"`, `"12.5"`, `"48,08"`) into a [`Rate`].
    ///
    /// # Errors
    ///
    /// Returns [`TaxError::InvalidRate`] if `input` is not a valid decimal number.
    pub fn parse_percent(input: &str) -> Result<Self> {
        let normalized = normalize_decimal_separator(input);
        let d = Decimal::from_str(&normalized).map_err(|e| TaxError::InvalidRate {
            input: input.to_owned(),
            reason: e.to_string(),
        })?;
        Ok(Self(d / Decimal::from(100)))
    }

    /// Returns the underlying unit fraction (`0.26` for `26%`).
    #[must_use]
    pub const fn decimal(self) -> Decimal {
        self.0
    }

    /// Returns the rate expressed in percentage points (`0.26` -> `26`), normalized.
    #[must_use]
    pub fn as_percent_decimal(self) -> Decimal {
        (self.0 * Decimal::from(100)).normalize()
    }

    /// Composes two rates (`26% * 48.08% = 12.5008%`).
    #[must_use]
    pub fn mul_rate(self, other: Self) -> Self {
        Self(self.0 * other.0)
    }

    /// Returns `true` if the rate is `0%`.
    #[must_use]
    pub fn is_zero(self) -> bool {
        self.0.is_zero()
    }
}

impl fmt::Display for Rate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}%", self.as_percent_decimal())
    }
}

impl fmt::Debug for Rate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Rate({self})")
    }
}

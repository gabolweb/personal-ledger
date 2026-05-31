use crate::DomainError;
use serde::{Deserialize, Serialize};

/// Monetary value stored as integer cents.
///
/// Invariant: `cents >= 0`. Negative money is not representable
/// — use signed arithmetic outside this type when computing balances.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Money {
    cents: i64,
}

impl Money {
    /// Creates a `Money` value from a cent amount.
    ///
    /// # Errors
    /// Returns `Err(DomainError::NegativeAmount)` if `cents` is negative.
    /// Zero is allowed (e.g., for adjusting entries or neutral flows).
    pub fn from_cents(cents: i64) -> Result<Self, DomainError> {
        if cents < 0 {
            return Err(DomainError::NegativeAmount);
        }
        Ok(Self { cents })
    }

    pub fn zero() -> Self {
        Self { cents: 0 }
    }

    pub fn cents(&self) -> i64 {
        self.cents
    }

    /// Returns `true` if the amount is strictly positive (> 0).
    /// Useful for validating that ledger entries carry real value.
    pub fn is_positive(&self) -> bool {
        self.cents > 0
    }

    /// Returns `true` if the amount is zero.
    pub fn is_zero(&self) -> bool {
        self.cents == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_cents_zero_is_allowed() {
        assert!(Money::from_cents(0).is_ok());
        assert_eq!(Money::from_cents(0).unwrap().cents(), 0);
    }

    #[test]
    fn from_cents_positive_is_allowed() {
        let m = Money::from_cents(100).unwrap();
        assert_eq!(m.cents(), 100);
        assert!(m.is_positive());
    }

    #[test]
    fn from_cents_negative_is_rejected() {
        let err = Money::from_cents(-1).unwrap_err();
        assert!(matches!(err, DomainError::NegativeAmount));
    }

    #[test]
    fn zero_is_not_positive() {
        assert!(!Money::zero().is_positive());
        assert!(Money::zero().is_zero());
    }
}

use crate::{DomainError, Money};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LedgerDirection {
    Debit,
    Credit,
}

impl std::fmt::Display for LedgerDirection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Debit => "debit",
            Self::Credit => "credit",
        })
    }
}

impl std::str::FromStr for LedgerDirection {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "debit" => Ok(Self::Debit),
            "credit" => Ok(Self::Credit),
            other => Err(format!("unknown ledger direction: {other}")),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LedgerEntry {
    pub account_id: Uuid,
    pub direction: LedgerDirection,
    pub amount: Money,
    pub memo: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LedgerTransaction {
    pub transaction_id: Uuid,
    pub entries: Vec<LedgerEntry>,
}

impl LedgerTransaction {
    pub fn validate_balanced(&self) -> Result<(), DomainError> {
        let debits: i64 = self
            .entries
            .iter()
            .filter(|entry| entry.direction == LedgerDirection::Debit)
            .map(|entry| entry.amount.cents())
            .sum();
        let credits: i64 = self
            .entries
            .iter()
            .filter(|entry| entry.direction == LedgerDirection::Credit)
            .map(|entry| entry.amount.cents())
            .sum();
        if debits != credits {
            return Err(DomainError::UnbalancedLedger {
                debits_cents: debits,
                credits_cents: credits,
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Money;

    #[test]
    fn balanced_ledger_should_pass() {
        let transaction = LedgerTransaction {
            transaction_id: Uuid::new_v4(),
            entries: vec![
                LedgerEntry {
                    account_id: Uuid::new_v4(),
                    direction: LedgerDirection::Debit,
                    amount: Money::from_cents(100).unwrap(),
                    memo: None,
                },
                LedgerEntry {
                    account_id: Uuid::new_v4(),
                    direction: LedgerDirection::Credit,
                    amount: Money::from_cents(100).unwrap(),
                    memo: None,
                },
            ],
        };
        assert!(transaction.validate_balanced().is_ok());
    }

    #[test]
    fn unbalanced_ledger_should_fail() {
        let transaction = LedgerTransaction {
            transaction_id: Uuid::new_v4(),
            entries: vec![
                LedgerEntry {
                    account_id: Uuid::new_v4(),
                    direction: LedgerDirection::Debit,
                    amount: Money::from_cents(100).unwrap(),
                    memo: None,
                },
                LedgerEntry {
                    account_id: Uuid::new_v4(),
                    direction: LedgerDirection::Credit,
                    amount: Money::from_cents(90).unwrap(),
                    memo: None,
                },
            ],
        };
        assert!(transaction.validate_balanced().is_err());
    }
}

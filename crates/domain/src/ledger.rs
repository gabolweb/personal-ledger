use crate::{DomainError, Money};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LedgerDirection {
    Debit,
    Credit,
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

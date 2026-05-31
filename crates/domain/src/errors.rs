use thiserror::Error;

#[derive(Debug, Error)]
pub enum DomainError {
    #[error("money amount must be positive")]
    NonPositiveAmount,

    #[error("ledger transaction is unbalanced: debits={debits_cents}, credits={credits_cents}")]
    UnbalancedLedger {
        debits_cents: i64,
        credits_cents: i64,
    },

    #[error("realized transactions cannot be edited directly")]
    PastImmutabilityViolation,
}

use crate::{AccountType, LedgerDirection};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CashStatus {
    Ok,
    Tight,
    Risk,
    Negative,
}

impl CashStatus {
    pub fn from_accumulated(accumulated_cents: i64) -> Self {
        match accumulated_cents {
            i64::MIN..=-1 => Self::Negative,
            0..=4_999 => Self::Risk,
            5_000..=49_999 => Self::Tight,
            _ => Self::Ok,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DailyCashflow {
    pub date: NaiveDate,
    pub inflow_cents: i64,
    pub outflow_cents: i64,
    pub daily_balance_cents: i64,
    pub accumulated_balance_cents: i64,
    pub status: CashStatus,
}

pub fn is_cash_inflow(account_type: &AccountType, direction: &LedgerDirection) -> bool {
    match (account_type, direction) {
        (AccountType::Income, _) => true,
        (AccountType::Asset, LedgerDirection::Debit) => true,
        (AccountType::Expense, _) => false,
        (AccountType::Asset, LedgerDirection::Credit) => false,
        (AccountType::Liability, LedgerDirection::Credit) => true,
        (AccountType::Liability, LedgerDirection::Debit) => false,
        (AccountType::Equity, _) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── CashStatus::from_accumulated ─────────────────────────────────────────
    //
    // Tests the 4 statuses and the exact limits of each range.
    // Edge values are the most prone to bugs.

    #[test]
    fn status_negative_when_accumulated_is_negative() {
        assert!(matches!(
            CashStatus::from_accumulated(-1),
            CashStatus::Negative
        ));
        assert!(matches!(
            CashStatus::from_accumulated(-100_000),
            CashStatus::Negative
        ));
        assert!(matches!(
            CashStatus::from_accumulated(i64::MIN),
            CashStatus::Negative
        ));
    }

    #[test]
    fn status_risk_at_zero_border() {
        // Zero = empty cash, but not negative -> RISK
        assert!(matches!(CashStatus::from_accumulated(0), CashStatus::Risk));
    }

    #[test]
    fn status_risk_up_to_4999() {
        assert!(matches!(CashStatus::from_accumulated(1), CashStatus::Risk));
        assert!(matches!(
            CashStatus::from_accumulated(4_999),
            CashStatus::Risk
        ));
    }

    #[test]
    fn status_tight_from_5000_to_49999() {
        assert!(matches!(
            CashStatus::from_accumulated(5_000),
            CashStatus::Tight
        ));
        assert!(matches!(
            CashStatus::from_accumulated(25_000),
            CashStatus::Tight
        ));
        assert!(matches!(
            CashStatus::from_accumulated(49_999),
            CashStatus::Tight
        ));
    }

    #[test]
    fn status_ok_above_50000() {
        assert!(matches!(
            CashStatus::from_accumulated(50_000),
            CashStatus::Ok
        ));
        assert!(matches!(
            CashStatus::from_accumulated(1_000_000),
            CashStatus::Ok
        ));
        assert!(matches!(
            CashStatus::from_accumulated(i64::MAX),
            CashStatus::Ok
        ));
    }

    // ── is_cash_inflow ───────────────────────────────────────────────────────
    //
    // Each test validates an isolated business rule.

    #[test]
    fn income_credit_is_inflow() {
        assert!(is_cash_inflow(
            &AccountType::Income,
            &LedgerDirection::Credit
        ));
    }

    #[test]
    fn income_debit_is_also_inflow() {
        // Any direction in income -> inflow
        assert!(is_cash_inflow(
            &AccountType::Income,
            &LedgerDirection::Debit
        ));
    }

    #[test]
    fn asset_debit_is_cash_inflow() {
        // Debit in asset = asset increase = cash inflow
        assert!(is_cash_inflow(&AccountType::Asset, &LedgerDirection::Debit));
    }

    #[test]
    fn asset_credit_is_cash_outflow() {
        // Credit in asset = asset decrease = cash outflow
        assert!(!is_cash_inflow(
            &AccountType::Asset,
            &LedgerDirection::Credit
        ));
    }

    #[test]
    fn expense_debit_is_outflow() {
        assert!(!is_cash_inflow(
            &AccountType::Expense,
            &LedgerDirection::Debit
        ));
    }

    #[test]
    fn expense_credit_is_also_outflow() {
        // Any direction in expense -> outflow
        assert!(!is_cash_inflow(
            &AccountType::Expense,
            &LedgerDirection::Credit
        ));
    }

    #[test]
    fn liability_credit_is_inflow_received_loan() {
        // Credit in liability = debt increases = money received (e.g. loan received)
        assert!(is_cash_inflow(
            &AccountType::Liability,
            &LedgerDirection::Credit
        ));
    }

    #[test]
    fn liability_debit_is_outflow_debt_payment() {
        // Debit in liability = debt decreases = money out (e.g. payment)
        assert!(!is_cash_inflow(
            &AccountType::Liability,
            &LedgerDirection::Debit
        ));
    }

    #[test]
    fn equity_is_always_outflow() {
        assert!(!is_cash_inflow(
            &AccountType::Equity,
            &LedgerDirection::Credit
        ));
        assert!(!is_cash_inflow(
            &AccountType::Equity,
            &LedgerDirection::Debit
        ));
    }
}

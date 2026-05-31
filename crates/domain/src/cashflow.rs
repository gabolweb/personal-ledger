use crate::{AccountType, LedgerDirection};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CashStatus {
    Ok,
    Aperto,
    Risco,
    Quebra,
}

impl CashStatus {
    pub fn from_accumulated(accumulated_cents: i64) -> Self {
        match accumulated_cents {
            i64::MIN..=-1 => Self::Quebra,
            0..=4_999 => Self::Risco,
            5_000..=49_999 => Self::Aperto,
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
    // Testa os 4 status e os limites exatos de cada faixa.
    // Os valores de borda são os mais propensos a bug.

    #[test]
    fn status_quebra_quando_acumulado_negativo() {
        assert!(matches!(
            CashStatus::from_accumulated(-1),
            CashStatus::Quebra
        ));
        assert!(matches!(
            CashStatus::from_accumulated(-100_000),
            CashStatus::Quebra
        ));
        assert!(matches!(
            CashStatus::from_accumulated(i64::MIN),
            CashStatus::Quebra
        ));
    }

    #[test]
    fn status_risco_na_borda_zero() {
        // Zero = caixa zerado, mas não negativo → RISCO
        assert!(matches!(CashStatus::from_accumulated(0), CashStatus::Risco));
    }

    #[test]
    fn status_risco_ate_4999() {
        assert!(matches!(CashStatus::from_accumulated(1), CashStatus::Risco));
        assert!(matches!(
            CashStatus::from_accumulated(4_999),
            CashStatus::Risco
        ));
    }

    #[test]
    fn status_aperto_de_5000_ate_49999() {
        assert!(matches!(
            CashStatus::from_accumulated(5_000),
            CashStatus::Aperto
        ));
        assert!(matches!(
            CashStatus::from_accumulated(25_000),
            CashStatus::Aperto
        ));
        assert!(matches!(
            CashStatus::from_accumulated(49_999),
            CashStatus::Aperto
        ));
    }

    #[test]
    fn status_ok_acima_de_50000() {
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
    // Cada teste valida uma regra de negócio isolada.

    #[test]
    fn income_credit_e_entrada() {
        assert!(is_cash_inflow(
            &AccountType::Income,
            &LedgerDirection::Credit
        ));
    }

    #[test]
    fn income_debit_tambem_e_entrada() {
        // Qualquer direção em receita → entrada
        assert!(is_cash_inflow(
            &AccountType::Income,
            &LedgerDirection::Debit
        ));
    }

    #[test]
    fn asset_debit_e_entrada_em_caixa() {
        // Débito em ativo = aumento de ativo = entrada em caixa
        assert!(is_cash_inflow(&AccountType::Asset, &LedgerDirection::Debit));
    }

    #[test]
    fn asset_credit_e_saida_de_caixa() {
        // Crédito em ativo = diminuição de ativo = saída de caixa
        assert!(!is_cash_inflow(
            &AccountType::Asset,
            &LedgerDirection::Credit
        ));
    }

    #[test]
    fn expense_debit_e_saida() {
        assert!(!is_cash_inflow(
            &AccountType::Expense,
            &LedgerDirection::Debit
        ));
    }

    #[test]
    fn expense_credit_tambem_e_saida() {
        // Qualquer direção em despesa → saída
        assert!(!is_cash_inflow(
            &AccountType::Expense,
            &LedgerDirection::Credit
        ));
    }

    #[test]
    fn liability_credit_e_entrada_emprestimo_recebido() {
        // Crédito em passivo = aumenta dívida = dinheiro entrou (ex: empréstimo recebido)
        assert!(is_cash_inflow(
            &AccountType::Liability,
            &LedgerDirection::Credit
        ));
    }

    #[test]
    fn liability_debit_e_saida_pagamento_de_divida() {
        // Débito em passivo = reduz dívida = dinheiro saiu (ex: pagamento JVeiga)
        assert!(!is_cash_inflow(
            &AccountType::Liability,
            &LedgerDirection::Debit
        ));
    }

    #[test]
    fn equity_e_sempre_saida() {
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

use finance_domain::{LedgerEntry, LedgerTransaction, Transaction};

pub struct LedgerService;

impl LedgerService {
    pub fn validate(
        transaction: &Transaction,
        entries: Vec<LedgerEntry>,
    ) -> anyhow::Result<LedgerTransaction> {
        let ledger_tx = LedgerTransaction {
            transaction_id: transaction.id,
            entries,
        };

        ledger_tx.validate_balanced()?;
        Ok(ledger_tx)
    }
}

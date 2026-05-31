use async_trait::async_trait;
use finance_domain::{LedgerEntry, Transaction};
use uuid::Uuid;

#[async_trait]
pub trait TransactionRepository: Send + Sync {
    async fn create_transaction_with_entries(
        &self,
        tx: Transaction,
        entries: Vec<LedgerEntry>,
    ) -> anyhow::Result<Uuid>;
}

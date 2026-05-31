use async_trait::async_trait;
use finance_domain::{DomainEvent, LedgerEntry, Transaction};
use uuid::Uuid;

/// Porta para persistência de transações e lançamentos contábeis.
#[async_trait]
pub trait TransactionRepository: Send + Sync {
    async fn create_transaction_with_entries(
        &self,
        tx: Transaction,
        entries: Vec<LedgerEntry>,
    ) -> anyhow::Result<Uuid>;
}

/// Porta para persistência do event store.
///
/// Separa a responsabilidade de "gravar o que aconteceu no negócio"
/// da responsabilidade de "gravar os dados financeiros".
///
/// Implementações possíveis:
///   - PgEventStoreRepository  (PostgreSQL — produção)
///   - InMemoryEventStore       (testes unitários)
///   - NullEventStore           (testes que não se importam com eventos)
#[async_trait]
pub trait EventStoreRepository: Send + Sync {
    /// Persiste um único evento de domínio.
    async fn append_event(&self, event: DomainEvent) -> anyhow::Result<()>;
}

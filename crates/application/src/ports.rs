use async_trait::async_trait;
use chrono::NaiveDate;
use finance_domain::AccountType;
use finance_domain::LedgerDirection;
use finance_domain::{DomainEvent, LedgerEntry, Transaction};
use uuid::Uuid;

/// Porta para persistência de transações, lançamentos contábeis e evento de domínio.
///
/// A operação de criação grava os três em uma única transação SQL — garantindo
/// que os dados financeiros e o event store nunca fiquem dessincronizados.
#[async_trait]
pub trait TransactionRepository: Send + Sync {
    async fn create_transaction_with_entries(
        &self,
        tx: Transaction,
        entries: Vec<LedgerEntry>,
        event: DomainEvent,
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

pub struct CashflowRow {
    pub valid_date: NaiveDate,
    pub direction: LedgerDirection,
    pub amount_cents: i64,
    pub account_type: AccountType,
}

#[async_trait]
pub trait CashflowRepository: Send + Sync {
    async fn fetch_cashflow_rows(
        &self,
        workspace_id: Uuid,
        start: NaiveDate,
        end: NaiveDate,
    ) -> anyhow::Result<Vec<CashflowRow>>;
}

/// Porta para obter o saldo projetado em uma data futura.
/// Used by the Cash Golden Rule.
#[async_trait]
pub trait CashflowProjectionRepository: Send + Sync {
    /// Gets the projected cash balance for the specified date (before applying the day's transaction).
    async fn get_projected_balance_before(
        &self,
        workspace_id: Uuid,
        date: NaiveDate,
    ) -> anyhow::Result<i64>;
}

use async_trait::async_trait;
use finance_application::ports::TransactionRepository;
use finance_domain::{ActorType, DomainEvent, LedgerEntry, Transaction};
use sqlx::PgPool;
use uuid::Uuid;

pub struct PgTransactionRepository {
    pool: PgPool,
}

impl PgTransactionRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl TransactionRepository for PgTransactionRepository {
    /// Atomically persists the transaction, its ledger entries, AND the domain event
    /// in a single database transaction — guaranteeing consistency between financial
    /// data and the audit trail. If any insert fails, all are rolled back.
    async fn create_transaction_with_entries(
        &self,
        tx: Transaction,
        entries: Vec<LedgerEntry>,
        event: DomainEvent,
    ) -> anyhow::Result<Uuid> {
        let mut dbtx = self.pool.begin().await?;

        // Use Display impls defined in the domain — single source of truth.
        let status_str = tx.status.to_string();
        let priority_str = tx.priority.to_string();

        sqlx::query(
            "INSERT INTO transactions (id, workspace_id, title, category, status, priority, valid_date)
            VALUES ($1, $2, $3, $4, $5::transaction_status, $6::priority_level, $7)",
        )
        .bind(tx.id)
        .bind(tx.workspace_id)  // comes from the domain object — no extra DB query needed
        .bind(&tx.title)
        .bind(&tx.category)
        .bind(&status_str)
        .bind(&priority_str)
        .bind(tx.valid_date)
        .execute(&mut *dbtx)
        .await?;

        for entry in entries {
            // Use Display impl — no inline match arm.
            let direction_str = entry.direction.to_string();

            sqlx::query(
                "INSERT INTO ledger_entries (transaction_id, account_id, direction, amount_cents)
                VALUES ($1, $2, $3::ledger_direction, $4)",
            )
            .bind(tx.id)
            .bind(entry.account_id)
            .bind(&direction_str)
            .bind(entry.amount.cents())
            .execute(&mut *dbtx)
            .await?;
        }

        // ── Event Store — inside the SAME transaction ─────────────────────────
        // Writing the event here guarantees atomicity: either everything is saved
        // or nothing. No partial states where financial data exists but the event
        // is missing (or vice versa).
        let actor_str = match event.actor_type {
            ActorType::User => "user",
            ActorType::LlmAgent => "llm_agent",
            ActorType::Importer => "importer",
            ActorType::Bot => "bot",
            ActorType::System => "system",
        };

        sqlx::query(
            r#"
            INSERT INTO event_store (
                id, workspace_id, aggregate_id, aggregate_type,
                event_type, event_version, payload, metadata, actor_type, actor_id
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9::actor_type, $10)
            "#,
        )
        .bind(event.id)
        .bind(event.workspace_id)
        .bind(event.aggregate_id)
        .bind(&event.aggregate_type)
        .bind(&event.event_type)
        .bind(event.event_version)
        .bind(event.payload)
        .bind(event.metadata)
        .bind(actor_str)
        .bind(event.actor_id)
        .execute(&mut *dbtx)
        .await?;

        dbtx.commit().await?;
        Ok(tx.id)
    }
}

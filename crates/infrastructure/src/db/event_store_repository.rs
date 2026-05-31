use async_trait::async_trait;
use finance_application::ports::EventStoreRepository;
use finance_domain::{ActorType, DomainEvent};
use sqlx::PgPool;

/// PostgreSQL implementation of the EventStoreRepository port.
///
/// Appends a single domain event to the `event_store` table.
///
/// ## Note on atomicity
/// For `transaction_created` events, the event is written inside the same DB
/// transaction as the financial data by `PgTransactionRepository` — this repository
/// is intended for standalone event appends (e.g., status changes, scenario events)
/// where a separate event is needed outside a transaction boundary.
pub struct PgEventStoreRepository {
    pool: PgPool,
}

impl PgEventStoreRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl EventStoreRepository for PgEventStoreRepository {
    async fn append_event(&self, event: DomainEvent) -> anyhow::Result<()> {
        // Converte o enum ActorType para a string que o banco espera.
        // O banco usa o tipo ENUM `actor_type` definido no migration 0001.
        let actor_str = match event.actor_type {
            ActorType::User => "user",
            ActorType::LlmAgent => "llm_agent",
            ActorType::Importer => "importer",
            ActorType::Bot => "bot",
            ActorType::System => "system",
        };

        // Gravamos o evento em uma única instrução INSERT.
        //
        // Por que não usamos uma transação aqui?
        // O event store é append-only (só insere, nunca atualiza).
        // A atomicidade entre transactions+ledger_entries e o evento
        // fica garantida no nível do TransactionService — se o INSERT
        // of the event fails, the service returns an error and the caller can
        // tratar (ex: tentar novamente, alertar, etc).
        //
        // Em sistemas de produção de alta criticidade, você colocaria
        // o INSERT do evento dentro da mesma transação SQL. Aqui,
        // para fins didáticos, mantemos separado.
        sqlx::query(
            r#"
            INSERT INTO event_store (
                id,
                workspace_id,
                aggregate_id,
                aggregate_type,
                event_type,
                event_version,
                payload,
                metadata,
                actor_type,
                actor_id
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9::actor_type, $10)
            "#,
        )
        .bind(event.id)
        .bind(event.workspace_id)
        .bind(event.aggregate_id)
        .bind(event.aggregate_type)
        .bind(event.event_type)
        .bind(event.event_version)
        .bind(event.payload) // sqlx serializa serde_json::Value → JSONB
        .bind(event.metadata) // idem
        .bind(actor_str)
        .bind(event.actor_id)
        .execute(&self.pool)
        .await?;

        Ok(())
    }
}

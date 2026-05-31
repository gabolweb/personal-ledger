use async_trait::async_trait;
use finance_application::ports::TransactionRepository;
use finance_domain::{LedgerDirection, LedgerEntry, PriorityLevel, Transaction, TransactionStatus};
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
    async fn create_transaction_with_entries(
        &self,
        tx: Transaction,
        entries: Vec<LedgerEntry>,
    ) -> anyhow::Result<Uuid> {
        let mut dbtx = self.pool.begin().await?;

        let status_str = match tx.status {
            TransactionStatus::Realizado => "realizado",
            TransactionStatus::Previsto => "previsto",
            TransactionStatus::Programado => "programado",
            TransactionStatus::Planejado => "planejado",
            TransactionStatus::Estimado => "estimado",
            TransactionStatus::Recorrente => "recorrente",
            TransactionStatus::Condicionado => "condicionado",
            TransactionStatus::ANegociar => "a_negociar",
            TransactionStatus::EmAbertoEstrategico => "em_aberto_estrategico",
            TransactionStatus::RascunhoIa => "rascunho_ia",
            TransactionStatus::ShadowOnly => "shadow_only",
        };

        let priority_str = match tx.priority {
            PriorityLevel::Critica => "critica",
            PriorityLevel::Alta => "alta",
            PriorityLevel::Media => "media",
            PriorityLevel::Baixa => "baixa",
            PriorityLevel::Estrategica => "estrategica",
        };

        let workspace_id =
            sqlx::query_scalar::<_, Uuid>("SELECT id FROM workspaces ORDER BY created_at LIMIT 1")
                .fetch_one(&mut *dbtx)
                .await?;

        sqlx::query(
            "INSERT INTO transactions (id, workspace_id, title, category, status, priority, valid_date)
            VALUES ($1, $2, $3, $4, $5::transaction_status, $6::priority_level, $7)"
        )
        .bind(tx.id)
        .bind(workspace_id)
        .bind(tx.title)
        .bind(tx.category)
        .bind(status_str)
        .bind(priority_str)
        .bind(tx.valid_date)
        .execute(&mut *dbtx)
        .await?;

        for entry in entries {
            let direction_str = match entry.direction {
                LedgerDirection::Debit => "debit",
                LedgerDirection::Credit => "credit",
            };

            sqlx::query(
                "INSERT INTO ledger_entries (transaction_id, account_id, direction, amount_cents)
                VALUES ($1, $2, $3::ledger_direction, $4)",
            )
            .bind(tx.id)
            .bind(entry.account_id)
            .bind(direction_str)
            .bind(entry.amount.cents())
            .execute(&mut *dbtx)
            .await?;
        }
        dbtx.commit().await?;
        Ok(tx.id)
    }
}

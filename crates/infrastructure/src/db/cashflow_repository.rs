use async_trait::async_trait;
use chrono::NaiveDate;
use finance_application::ports::{CashflowRepository, CashflowRow};
use finance_domain::{AccountType, LedgerDirection};
use sqlx::PgPool;
use uuid::Uuid;

pub struct PgCashflowRepository {
    pool: PgPool,
}

impl PgCashflowRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl CashflowRepository for PgCashflowRepository {
    async fn fetch_cashflow_rows(
        &self,
        workspace_id: Uuid,
        start: NaiveDate,
        end: NaiveDate,
    ) -> anyhow::Result<Vec<CashflowRow>> {
        let rows = sqlx::query!(
            r#"
            SELECT
                t.valid_date,
                le.direction    AS "direction: String",
                le.amount_cents,
                a.type          AS "account_type: String"
            FROM transactions t
            JOIN ledger_entries le ON le.transaction_id = t.id
            JOIN accounts a        ON a.id = le.account_id
            WHERE t.workspace_id = $1
              AND t.valid_date BETWEEN $2 AND $3
              AND t.status IN (
                'realizado',
                'previsto',
                'programado',
                'planejado',
                'estimado',
                'recorrente'
              )
            ORDER BY t.valid_date ASC
            "#,
            workspace_id,
            start,
            end
        )
        .fetch_all(&self.pool)
        .await?;

        let cashflow_rows = rows
            .into_iter()
            .map(|row| {
                let direction = match row.direction.as_str() {
                    "debit" => LedgerDirection::Debit,
                    "credit" => LedgerDirection::Credit,
                    other => anyhow::bail!("unknown direction: {other}"),
                };

                let account_type = match row.account_type.as_str() {
                    "asset" => AccountType::Asset,
                    "liability" => AccountType::Liability,
                    "income" => AccountType::Income,
                    "expense" => AccountType::Expense,
                    "equity" => AccountType::Equity,
                    other => anyhow::bail!("unknown account type: {other}"),
                };

                Ok(CashflowRow {
                    valid_date: row.valid_date,
                    direction,
                    amount_cents: row.amount_cents,
                    account_type,
                })
            })
            .collect::<anyhow::Result<Vec<_>>>()?;
        Ok(cashflow_rows)
    }
}

use async_trait::async_trait;
use chrono::NaiveDate;
use finance_application::ports::{CashflowProjectionRepository, CashflowRepository, CashflowRow};
use finance_domain::{is_cash_inflow, AccountType, LedgerDirection};
use sqlx::PgPool;
use std::str::FromStr;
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
                'realized',
                'planned',
                'scheduled',
                'forecasted',
                'estimated',
                'recurring'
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
                // Use FromStr — single source of truth from domain definitions.
                let direction = LedgerDirection::from_str(&row.direction)
                    .map_err(|e| anyhow::anyhow!(e))?;
                let account_type = AccountType::from_str(&row.account_type)
                    .map_err(|e| anyhow::anyhow!(e))?;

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

#[async_trait]
impl CashflowProjectionRepository for PgCashflowRepository {
    async fn get_projected_balance_before(
        &self,
        workspace_id: Uuid,
        date: NaiveDate,
    ) -> anyhow::Result<i64> {
        // For the MVP, fetch all entries from the beginning up to and including the date
        // and compute the running balance.
        // Future optimization: use snapshots or a single SQL SUM aggregate.
        let rows = self
            .fetch_cashflow_rows(
                workspace_id,
                NaiveDate::from_ymd_opt(2000, 1, 1).unwrap(),
                date,
            )
            .await?;

        let balance = rows.iter().fold(0_i64, |acc, row| {
            if is_cash_inflow(&row.account_type, &row.direction) {
                acc + row.amount_cents
            } else {
                acc - row.amount_cents
            }
        });

        Ok(balance)
    }
}

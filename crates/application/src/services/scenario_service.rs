use crate::ports::{CashflowRepository, CashflowRow};
use chrono::NaiveDate;
use finance_domain::{AccountType, LedgerDirection, ScenarioEvent, SimulationResult, is_cash_inflow};
use std::collections::BTreeMap;
use uuid::Uuid;

pub struct ScenarioService<R: CashflowRepository> {
    repository: R,
}

impl<R: CashflowRepository> ScenarioService<R> {
    pub fn new(repository: R) -> Self {
        Self { repository }
    }

    pub async fn simulate_scenario(
        &self,
        workspace_id: Uuid,
        events: Vec<ScenarioEvent>,
        start: NaiveDate,
        end: NaiveDate,
        initial_balance_cents: i64,
    ) -> anyhow::Result<SimulationResult> {
        let mut rows: Vec<CashflowRow> = self
            .repository
            .fetch_cashflow_rows(workspace_id, start, end)
            .await?;

        // Expand events into impacts and inject them into rows
        for event in events {
            let impacts = event.expand_impacts();
            for impact in impacts {
                let direction = if impact.is_income {
                    LedgerDirection::Credit // income is credit
                } else {
                    LedgerDirection::Debit // expense is debit
                };
                
                let account_type = if impact.is_income {
                    AccountType::Income
                } else {
                    AccountType::Expense
                };

                rows.push(CashflowRow {
                    valid_date: impact.date,
                    direction,
                    amount_cents: impact.amount_cents,
                    account_type,
                });
            }
        }

        let mut daily_map: BTreeMap<NaiveDate, (i64, i64)> = BTreeMap::new();

        for row in rows {
            let entry = daily_map.entry(row.valid_date).or_insert((0, 0));

            if is_cash_inflow(&row.account_type, &row.direction) {
                entry.0 += row.amount_cents;
            } else {
                entry.1 += row.amount_cents;
            }
        }

        let mut accumulated = initial_balance_cents;

        for (date, (inflow_cents, outflow_cents)) in daily_map {
            let daily_balance_cents = inflow_cents - outflow_cents;
            accumulated += daily_balance_cents;

            if accumulated < 0 {
                return Ok(SimulationResult {
                    breaks_balance: true,
                    break_date: Some(date),
                    break_amount_cents: Some(accumulated),
                });
            }
        }

        Ok(SimulationResult {
            breaks_balance: false,
            break_date: None,
            break_amount_cents: None,
        })
    }
}

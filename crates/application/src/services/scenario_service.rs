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

    /// Simulates a set of scenario events against the existing cashflow.
    ///
    /// The simulation:
    ///   1. Fetches existing cashflow rows from the repository for the period
    ///   2. Expands each `ScenarioEvent` into its concrete impacts
    ///   3. Merges scenario impacts into the existing daily cashflow
    ///   4. Runs a forward simulation to detect the first negative balance
    ///
    /// Returns `SimulationResult::breaks_balance = true` with the date and amount
    /// if any day ends with a negative accumulated balance.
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

        // Expand events into their concrete impacts and inject into the row set
        for event in events {
            for impact in event.expand_impacts() {
                let (direction, account_type) = if impact.is_income {
                    (LedgerDirection::Credit, AccountType::Income)
                } else {
                    (LedgerDirection::Debit, AccountType::Expense)
                };

                rows.push(CashflowRow {
                    valid_date: impact.date,
                    direction,
                    amount_cents: impact.amount_cents,
                    account_type,
                });
            }
        }

        // Aggregate into daily buckets (inflow, outflow)
        let mut daily_map: BTreeMap<NaiveDate, (i64, i64)> = BTreeMap::new();
        for row in rows {
            let entry = daily_map.entry(row.valid_date).or_insert((0, 0));
            if is_cash_inflow(&row.account_type, &row.direction) {
                entry.0 += row.amount_cents;
            } else {
                entry.1 += row.amount_cents;
            }
        }

        // Forward-simulate and stop at first negative day
        let mut accumulated = initial_balance_cents;
        for (date, (inflow_cents, outflow_cents)) in daily_map {
            accumulated += inflow_cents - outflow_cents;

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

// ─── Tests ─────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ports::{CashflowRepository, CashflowRow};
    use async_trait::async_trait;
    use finance_domain::{
        AccountType, LedgerDirection, RecurrenceFrequency, ScenarioEvent, SettlementStrategy,
    };

    // ── In-memory test double ────────────────────────────────────────────────

    struct InMemoryCashflowRepository {
        rows: Vec<CashflowRow>,
    }

    #[async_trait]
    impl CashflowRepository for InMemoryCashflowRepository {
        async fn fetch_cashflow_rows(
            &self,
            _workspace_id: Uuid,
            _start: NaiveDate,
            _end: NaiveDate,
        ) -> anyhow::Result<Vec<CashflowRow>> {
            Ok(self
                .rows
                .iter()
                .map(|r| CashflowRow {
                    valid_date: r.valid_date,
                    direction: r.direction.clone(),
                    amount_cents: r.amount_cents,
                    account_type: r.account_type.clone(),
                })
                .collect())
        }
    }

    fn service(rows: Vec<CashflowRow>) -> ScenarioService<InMemoryCashflowRepository> {
        ScenarioService::new(InMemoryCashflowRepository { rows })
    }

    fn date(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn income_row(valid_date: NaiveDate, amount_cents: i64) -> CashflowRow {
        CashflowRow {
            valid_date,
            direction: LedgerDirection::Credit,
            amount_cents,
            account_type: AccountType::Income,
        }
    }

    // ── Tests ────────────────────────────────────────────────────────────────

    /// Empty existing cashflow + large expense event → breaks balance immediately.
    #[tokio::test]
    async fn scenario_expense_with_no_existing_cashflow_breaks_balance() {
        let event = ScenarioEvent {
            title: "New Laptop".to_string(),
            amount_cents: 400_000,
            event_date: date("2026-08-10"),
            strategy: SettlementStrategy::Immediate,
            is_income: false,
        };

        let result = service(vec![])
            .simulate_scenario(
                Uuid::nil(),
                vec![event],
                date("2026-08-01"),
                date("2026-08-31"),
                0, // initial balance = 0
            )
            .await
            .unwrap();

        assert!(result.breaks_balance);
        assert_eq!(result.break_date, Some(date("2026-08-10")));
        assert_eq!(result.break_amount_cents, Some(-400_000));
    }

    /// Existing income covers the expense → no break.
    #[tokio::test]
    async fn scenario_expense_covered_by_existing_income_does_not_break() {
        let event = ScenarioEvent {
            title: "New Laptop".to_string(),
            amount_cents: 400_000,
            event_date: date("2026-08-10"),
            strategy: SettlementStrategy::Immediate,
            is_income: false,
        };

        // Existing income is R$5000 — more than enough
        let result = service(vec![income_row(date("2026-08-05"), 500_000)])
            .simulate_scenario(
                Uuid::nil(),
                vec![event],
                date("2026-08-01"),
                date("2026-08-31"),
                0,
            )
            .await
            .unwrap();

        assert!(!result.breaks_balance);
        assert!(result.break_date.is_none());
    }

    /// Initial balance alone covers the event.
    #[tokio::test]
    async fn scenario_covered_by_initial_balance_does_not_break() {
        let event = ScenarioEvent {
            title: "Expense".to_string(),
            amount_cents: 100_000,
            event_date: date("2026-09-01"),
            strategy: SettlementStrategy::Immediate,
            is_income: false,
        };

        let result = service(vec![])
            .simulate_scenario(
                Uuid::nil(),
                vec![event],
                date("2026-09-01"),
                date("2026-09-30"),
                200_000, // initial balance = R$2000
            )
            .await
            .unwrap();

        assert!(!result.breaks_balance);
    }

    /// Installments: R$3000 in 3 monthly installments starting 2026-08-01.
    /// Initial balance = R$600 → first installment = R$1000, breaks immediately.
    #[tokio::test]
    async fn installment_scenario_breaks_on_first_installment() {
        let event = ScenarioEvent {
            title: "Laptop 3x".to_string(),
            amount_cents: 300_000,
            event_date: date("2026-08-01"),
            strategy: SettlementStrategy::Installments {
                count: 3,
                interval_months: 1,
            },
            is_income: false,
        };

        // Initial balance = R$600, first installment = R$1000 → breaks
        let result = service(vec![])
            .simulate_scenario(
                Uuid::nil(),
                vec![event],
                date("2026-08-01"),
                date("2026-11-01"),
                60_000,
            )
            .await
            .unwrap();

        assert!(result.breaks_balance);
        assert_eq!(result.break_date, Some(date("2026-08-01")));
    }

    /// Recurring income scenario: weekly income of R$100 over 4 weeks
    /// starting with zero balance → should stay positive.
    #[tokio::test]
    async fn recurring_income_scenario_stays_positive() {
        let event = ScenarioEvent {
            title: "Weekly Freelance".to_string(),
            amount_cents: 10_000, // R$100/week
            event_date: date("2026-08-04"),
            strategy: SettlementStrategy::Recurring {
                frequency: RecurrenceFrequency::Weekly,
                until: Some(date("2026-08-25")),
            },
            is_income: true,
        };

        let result = service(vec![])
            .simulate_scenario(
                Uuid::nil(),
                vec![event],
                date("2026-08-01"),
                date("2026-08-31"),
                0,
            )
            .await
            .unwrap();

        assert!(!result.breaks_balance, "Recurring income should not break balance");
    }

    /// Empty events + empty existing cashflow → no break.
    #[tokio::test]
    async fn empty_scenario_does_not_break() {
        let result = service(vec![])
            .simulate_scenario(Uuid::nil(), vec![], date("2026-08-01"), date("2026-08-31"), 0)
            .await
            .unwrap();

        assert!(!result.breaks_balance);
    }

    /// Multiple events: income + expense on same day
    #[tokio::test]
    async fn multiple_events_same_day_are_netted() {
        let income_event = ScenarioEvent {
            title: "Client Payment".to_string(),
            amount_cents: 200_000,
            event_date: date("2026-08-10"),
            strategy: SettlementStrategy::Immediate,
            is_income: true,
        };
        let expense_event = ScenarioEvent {
            title: "Office Rent".to_string(),
            amount_cents: 150_000,
            event_date: date("2026-08-10"),
            strategy: SettlementStrategy::Immediate,
            is_income: false,
        };

        // Net on 2026-08-10: +200k -150k = +50k → no break
        let result = service(vec![])
            .simulate_scenario(
                Uuid::nil(),
                vec![income_event, expense_event],
                date("2026-08-01"),
                date("2026-08-31"),
                0,
            )
            .await
            .unwrap();

        assert!(!result.breaks_balance);
    }
}

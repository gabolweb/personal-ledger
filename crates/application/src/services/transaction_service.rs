use crate::ports::{CashflowProjectionRepository, TransactionRepository};
use chrono::NaiveDate;
use finance_domain::{
    CashGoldenRuleValidator, CashRuleInput, DebtTag, DomainEvent, LedgerDirection, LedgerEntry,
    LedgerTransaction, Money, PriorityLevel, Transaction, TransactionStatus,
};
use uuid::Uuid;

// ─── Application-layer DTOs ────────────────────────────────────────────────
// DTOs carry data between layers without domain logic.

pub struct CreateTransactionCommand {
    pub title: String,
    pub category: String,
    pub status: TransactionStatus,
    pub priority: PriorityLevel,
    pub valid_date: NaiveDate,
    pub debt_tag: Option<DebtTag>,
    pub entries: Vec<CreateEntryCommand>,
    /// Workspace this transaction belongs to (multi-tenant).
    pub workspace_id: Uuid,
}

pub struct CreateEntryCommand {
    pub account_id: Uuid,
    pub account_type: finance_domain::AccountType,
    pub direction: LedgerDirection,
    pub amount_cents: i64,
}

#[derive(Debug)]
pub struct TransactionResult {
    pub transaction_id: Uuid,
    pub projected_in_cashflow: bool,
}

// ─── TransactionService ─────────────────────────────────────────────────────
// The service receives two ports:
//   R = TransactionRepository        — saves transactions + ledger_entries + event atomically
//   P = CashflowProjectionRepository — projects balance for Golden Rule validation
//
// The EventStoreRepository was removed because the event is now written inside
// the same DB transaction as the financial data by the TransactionRepository.

pub struct TransactionService<R: TransactionRepository, P: CashflowProjectionRepository> {
    repository: R,
    projection: P,
}

impl<R: TransactionRepository, P: CashflowProjectionRepository> TransactionService<R, P> {
    pub fn new(repository: R, projection: P) -> Self {
        Self {
            repository,
            projection,
        }
    }

    /// Executes the transaction creation command.
    ///
    /// Flow:
    ///   1. Build LedgerEntries (validates amount >= 0)
    ///   2. Validate double-entry balance (debits == credits)
    ///   3. Apply the Cash Golden Rule
    ///   4. Build the domain Transaction (with workspace_id)
    ///   5. Build the DomainEvent
    ///   6. Persist transaction + entries + event atomically (single DB transaction)
    pub async fn execute(
        &self,
        command: CreateTransactionCommand,
    ) -> anyhow::Result<TransactionResult> {
        // ── Step 1: Build LedgerEntries, validating amount >= 0 ───────────────
        // Money::from_cents rejects negative values.
        let mut ledger_entries = Vec::with_capacity(command.entries.len());
        for entry in &command.entries {
            let amount = Money::from_cents(entry.amount_cents)?;
            ledger_entries.push(LedgerEntry {
                account_id: entry.account_id,
                direction: entry.direction.clone(),
                amount,
                memo: None,
            });
        }

        // ── Step 2: Validate double-entry balance (debits == credits) ─────────
        // LedgerTransaction::validate_balanced() returns Err if totals don't match.
        let transaction_id = Uuid::new_v4();
        let ledger_tx = LedgerTransaction {
            transaction_id,
            entries: ledger_entries.clone(),
        };
        ledger_tx.validate_balanced()?;

        // ── Step 3: Calculate net outflow for the Cash Golden Rule ────────────
        // Only Asset account entries affect the real cash balance.
        // Credit in Asset = outflow. Debit in Asset = inflow.
        let mut cash_inflow = 0_i64;
        let mut cash_outflow = 0_i64;

        for entry in &command.entries {
            if entry.account_type == finance_domain::AccountType::Asset {
                if entry.direction == LedgerDirection::Credit {
                    cash_outflow += entry.amount_cents;
                } else if entry.direction == LedgerDirection::Debit {
                    cash_inflow += entry.amount_cents;
                }
            }
        }

        let net_outflow = cash_outflow - cash_inflow;
        let outflow_cents = net_outflow.max(0);

        // ── Step 4: Apply the Cash Golden Rule ────────────────────────────────
        let projected_balance_before = self
            .projection
            .get_projected_balance_before(command.workspace_id, command.valid_date)
            .await?;

        let rule_input = CashRuleInput {
            title: command.title.clone(),
            valid_date: command.valid_date,
            status: command.status.clone(),
            priority: command.priority.clone(),
            debt_tag: command.debt_tag.clone(),
            outflow_cents,
            projected_balance_before_cents: projected_balance_before,
        };

        let validation_result = CashGoldenRuleValidator::validate(&rule_input);

        if let Some(err) = CashGoldenRuleValidator::to_domain_error(&rule_input, &validation_result)
        {
            return Err(err.into());
        }

        // ── Step 5: Build the domain Transaction ──────────────────────────────
        let projected_in_cashflow = command.status.enters_base_cashflow();

        let domain_tx = Transaction {
            id: transaction_id,
            workspace_id: command.workspace_id,
            title: command.title.clone(),
            category: command.category.clone(),
            status: command.status.clone(),
            priority: command.priority.clone(),
            valid_date: command.valid_date,
            debt_tag: command.debt_tag.clone(),
        };

        // ── Step 6: Build the DomainEvent ─────────────────────────────────────
        // The payload is free-form JSON describing what happened.
        // Designed to be human-readable and consumable by the AI layer.
        let total_cents: i64 = ledger_entries
            .iter()
            .filter(|e| e.direction == LedgerDirection::Debit)
            .map(|e| e.amount.cents())
            .sum();

        let payload = serde_json::json!({
            "title": command.title,
            "amount_cents": total_cents,
            "status": command.status.to_string(),  // Display impl — no separate fn needed
            "category": command.category,
            "valid_date": command.valid_date.to_string(),
        });

        let event = DomainEvent::new(
            command.workspace_id,
            transaction_id,
            "transaction",
            "transaction_created",
            1, // event_version 1 = first event for this aggregate_id
            payload,
        );

        // ── Step 7: Persist atomically ────────────────────────────────────────
        // The repository writes transaction + ledger_entries + event in one DB
        // transaction. If any insert fails, all are rolled back.
        self.repository
            .create_transaction_with_entries(domain_tx, ledger_entries, event)
            .await?;

        Ok(TransactionResult {
            transaction_id,
            projected_in_cashflow,
        })
    }
}

// ─── Tests ─────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ports::{CashflowProjectionRepository, TransactionRepository};
    use async_trait::async_trait;
    use finance_domain::{AccountType, LedgerDirection};

    // ── In-memory test doubles (not mocks — they implement real port behaviour) ─

    struct InMemoryTransactionRepository;

    #[async_trait]
    impl TransactionRepository for InMemoryTransactionRepository {
        async fn create_transaction_with_entries(
            &self,
            _tx: Transaction,
            _entries: Vec<LedgerEntry>,
            _event: DomainEvent,
        ) -> anyhow::Result<Uuid> {
            Ok(Uuid::new_v4())
        }
    }

    struct FixedBalanceProjection(i64);

    #[async_trait]
    impl CashflowProjectionRepository for FixedBalanceProjection {
        async fn get_projected_balance_before(
            &self,
            _workspace_id: Uuid,
            _date: chrono::NaiveDate,
        ) -> anyhow::Result<i64> {
            Ok(self.0)
        }
    }

    fn service(
        balance: i64,
    ) -> TransactionService<InMemoryTransactionRepository, FixedBalanceProjection> {
        TransactionService::new(
            InMemoryTransactionRepository,
            FixedBalanceProjection(balance),
        )
    }

    fn balanced_income_command(workspace_id: Uuid) -> CreateTransactionCommand {
        CreateTransactionCommand {
            title: "Test Income".to_string(),
            category: "income".to_string(),
            status: TransactionStatus::Planned,
            priority: PriorityLevel::Medium,
            valid_date: chrono::NaiveDate::from_ymd_opt(2026, 7, 15).unwrap(),
            debt_tag: None,
            workspace_id,
            entries: vec![
                CreateEntryCommand {
                    account_id: Uuid::new_v4(),
                    account_type: AccountType::Asset,
                    direction: LedgerDirection::Debit,
                    amount_cents: 100_000,
                },
                CreateEntryCommand {
                    account_id: Uuid::new_v4(),
                    account_type: AccountType::Income,
                    direction: LedgerDirection::Credit,
                    amount_cents: 100_000,
                },
            ],
        }
    }

    #[tokio::test]
    async fn happy_path_balanced_income_is_accepted() {
        let cmd = balanced_income_command(Uuid::new_v4());
        let result = service(500_000).execute(cmd).await;
        assert!(result.is_ok());
        assert!(result.unwrap().projected_in_cashflow);
    }

    #[tokio::test]
    async fn unbalanced_entries_are_rejected() {
        let mut cmd = balanced_income_command(Uuid::new_v4());
        // Make it unbalanced: debit 100k, credit 80k
        cmd.entries[1].amount_cents = 80_000;

        let result = service(500_000).execute(cmd).await;
        assert!(result.is_err());
        let msg = result.unwrap_err().to_string();
        assert!(
            msg.contains("unbalanced"),
            "Expected unbalanced error, got: {msg}"
        );
    }

    #[tokio::test]
    async fn negative_amount_is_rejected() {
        let mut cmd = balanced_income_command(Uuid::new_v4());
        cmd.entries[0].amount_cents = -500;
        cmd.entries[1].amount_cents = -500;

        let result = service(500_000).execute(cmd).await;
        assert!(result.is_err());
        let msg = result.unwrap_err().to_string();
        assert!(
            msg.contains("negative"),
            "Expected negative amount error, got: {msg}"
        );
    }

    #[tokio::test]
    async fn golden_rule_blocks_outflow_without_balance() {
        // Outflow of R$1000 with only R$100 projected balance
        let cmd = CreateTransactionCommand {
            title: "Large Expense".to_string(),
            category: "expense".to_string(),
            status: TransactionStatus::Planned,
            priority: PriorityLevel::Medium,
            valid_date: chrono::NaiveDate::from_ymd_opt(2026, 7, 15).unwrap(),
            debt_tag: None,
            workspace_id: Uuid::new_v4(),
            entries: vec![
                CreateEntryCommand {
                    account_id: Uuid::new_v4(),
                    account_type: AccountType::Expense,
                    direction: LedgerDirection::Debit,
                    amount_cents: 100_000,
                },
                CreateEntryCommand {
                    account_id: Uuid::new_v4(),
                    account_type: AccountType::Asset,
                    direction: LedgerDirection::Credit,
                    amount_cents: 100_000,
                },
            ],
        };

        // Projected balance = R$100 (10_000 cents), outflow = R$1000
        let result = service(10_000).execute(cmd).await;
        assert!(result.is_err());
        let msg = result.unwrap_err().to_string();
        assert!(
            msg.contains("Golden Rule"),
            "Expected Golden Rule error, got: {msg}"
        );
    }

    #[tokio::test]
    async fn conditional_transaction_not_in_base_cashflow() {
        let mut cmd = balanced_income_command(Uuid::new_v4());
        cmd.status = TransactionStatus::Conditional;

        let result = service(500_000).execute(cmd).await.unwrap();
        assert!(!result.projected_in_cashflow);
    }
}

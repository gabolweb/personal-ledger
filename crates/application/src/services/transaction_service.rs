use crate::ports::TransactionRepository;
use chrono::NaiveDate;
use finance_domain::{
    LedgerDirection, LedgerEntry, LedgerTransaction, Money, PriorityLevel, Transaction,
    TransactionStatus,
};
use uuid::Uuid;

// DTOs da camada de Aplicação
pub struct CreateTransactionCommand {
    pub title: String,
    pub category: String,
    pub status: TransactionStatus,
    pub priority: PriorityLevel,
    pub valid_date: NaiveDate,
    pub entries: Vec<CreateEntryCommand>,
}

pub struct CreateEntryCommand {
    pub account_id: Uuid,
    pub direction: LedgerDirection,
    pub amount_cents: i64,
}

pub struct TransactionResult {
    pub transaction_id: Uuid,
    pub projected_in_cashflow: bool,
}

pub struct TransactionService<R: TransactionRepository> {
    repository: R,
}

impl<R: TransactionRepository> TransactionService<R> {
    pub fn new(repository: R) -> Self {
        Self { repository }
    }

    pub async fn execute(
        &self,
        command: CreateTransactionCommand,
    ) -> anyhow::Result<TransactionResult> {
        // --- VALIDAÇÃO 2: amount <= 0 ---
        // (Isso já é validado pelo Money::from_cents, mas garantimos a construção aqui)
        let mut ledger_entries = Vec::with_capacity(command.entries.len());
        for entry in command.entries {
            let amount = Money::from_cents(entry.amount_cents)?; // Retorna erro se <= 0

            ledger_entries.push(LedgerEntry {
                account_id: entry.account_id,
                direction: entry.direction,
                amount,
                memo: None,
            });
        }

        let transaction_id = Uuid::new_v4();
        let domain_tx = Transaction {
            id: transaction_id,
            title: command.title,
            category: command.category,
            status: command.status.clone(),
            priority: command.priority,
            valid_date: command.valid_date,
        };

        // --- VALIDAÇÃO 1: debit != credit ---
        let ledger_tx = LedgerTransaction {
            transaction_id,
            entries: ledger_entries.clone(),
        };

        ledger_tx.validate_balanced()?; // Falha se não bater

        // --- VALIDAÇÃO 4: status não entra no fluxo base ---
        let projected_in_cashflow = domain_tx.status.enter_base_cashflow();

        // Salva usando a Porta
        self.repository
            .create_transaction_with_entries(domain_tx, ledger_entries)
            .await?;

        Ok(TransactionResult {
            transaction_id,
            projected_in_cashflow,
        })
    }
}

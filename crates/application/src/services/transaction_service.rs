use crate::ports::{EventStoreRepository, TransactionRepository};
use chrono::NaiveDate;
use finance_domain::{
    ActorType, DomainEvent, LedgerDirection, LedgerEntry, LedgerTransaction, Money, PriorityLevel,
    Transaction, TransactionStatus,
};
use uuid::Uuid;

// ─── DTOs da camada de Aplicação ───────────────────────────────────────────
// DTOs (Data Transfer Objects) são estruturas simples que carregam dados entre
// camadas. Eles não têm lógica — são apenas "sacos de dados".

pub struct CreateTransactionCommand {
    pub title: String,
    pub category: String,
    pub status: TransactionStatus,
    pub priority: PriorityLevel,
    pub valid_date: NaiveDate,
    pub entries: Vec<CreateEntryCommand>,
    /// ID do workspace onde a transação será criada.
    /// Nessa fase, o workspace_id vem da camada de API/CLI.
    pub workspace_id: Uuid,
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

// ─── TransactionService ─────────────────────────────────────────────────────
// O service recebe duas portas (contratos):
//   R = TransactionRepository  → sabe salvar transactions + ledger_entries
//   E = EventStoreRepository   → sabe gravar eventos históricos
//
// O service NÃO sabe se está falando com Postgres, SQLite ou memória.
// Isso é decidido pela camada de infraestrutura na hora de montar o app.

pub struct TransactionService<R: TransactionRepository, E: EventStoreRepository> {
    repository: R,
    event_store: E,
}

impl<R: TransactionRepository, E: EventStoreRepository> TransactionService<R, E> {
    pub fn new(repository: R, event_store: E) -> Self {
        Self {
            repository,
            event_store,
        }
    }

    /// Executa o comando de criação de transação.
    ///
    /// Fluxo:
    ///   1. Valida os lançamentos contábeis (amount > 0, débitos == créditos)
    ///   2. Verifica se o status entra no fluxo base de caixa
    ///   3. Persiste transactions + ledger_entries
    ///   4. Emite o evento `transaction_created` no event_store
    pub async fn execute(
        &self,
        command: CreateTransactionCommand,
    ) -> anyhow::Result<TransactionResult> {
        // ── Passo 1: Construir as LedgerEntries validando amount > 0 ──────
        // Money::from_cents retorna Err se o valor for <= 0.
        // Isso garante que nenhum lançamento inválido chega ao banco.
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

        // ── Passo 2: Montar a Transaction de domínio ──────────────────────
        let transaction_id = Uuid::new_v4();
        let domain_tx = Transaction {
            id: transaction_id,
            title: command.title.clone(),
            category: command.category.clone(),
            status: command.status.clone(),
            priority: command.priority.clone(),
            valid_date: command.valid_date,
        };

        // ── Passo 3: Validar equilíbrio contábil (débitos == créditos) ────
        // LedgerTransaction::validate_balanced() retorna Err se a soma
        // dos débitos não bater com a soma dos créditos.
        let ledger_tx = LedgerTransaction {
            transaction_id,
            entries: ledger_entries.clone(),
        };
        ledger_tx.validate_balanced()?;

        // ── Passo 4: Verificar se entra no fluxo base ─────────────────────
        // Status como "condicionado" e "rascunho_ia" não entram no fluxo.
        let projected_in_cashflow = domain_tx.status.enter_base_cashflow();

        // ── Passo 5: Persistir no banco (transactions + ledger_entries) ───
        self.repository
            .create_transaction_with_entries(domain_tx, ledger_entries.clone())
            .await?;

        // ── Passo 6: Calcular o total da transação para o payload ─────────
        // Usamos a soma dos débitos como representação do "valor" da transação.
        // Em double-entry, débitos == créditos, então qualquer lado serve.
        let total_cents: i64 = ledger_entries
            .iter()
            .filter(|e| e.direction == LedgerDirection::Debit)
            .map(|e| e.amount.cents())
            .sum();

        // ── Passo 7: Montar e gravar o evento de domínio ──────────────────
        //
        // O payload é um JSON livre que descreve o que aconteceu.
        // Ele é projetado para ser legível por humanos e pela IA no futuro.
        //
        // Exemplo de payload gerado:
        // {
        //   "event_type": "transaction_created",
        //   "aggregate_type": "transaction",
        //   "payload": {
        //     "title": "ContaDev julho",
        //     "amount_cents": 24990,
        //     "status": "previsto"
        //   }
        // }
        let status_str = status_to_str(&command.status);
        let payload = serde_json::json!({
            "title": command.title,
            "amount_cents": total_cents,
            "status": status_str,
            "category": command.category,
            "valid_date": command.valid_date.to_string(),
        });

        let event = DomainEvent {
            id: Uuid::new_v4(),
            workspace_id: command.workspace_id,
            aggregate_id: transaction_id,
            aggregate_type: "transaction".to_string(),
            event_type: "transaction_created".to_string(),
            // event_version 1 = primeiro evento para este aggregate_id
            event_version: 1,
            payload,
            metadata: serde_json::json!({}),
            actor_type: ActorType::User,
            actor_id: None,
        };

        self.event_store.append_event(event).await?;

        Ok(TransactionResult {
            transaction_id,
            projected_in_cashflow,
        })
    }
}

// ─── Helper privado ─────────────────────────────────────────────────────────
// Converte o enum TransactionStatus para a string que o banco espera.
// Fica aqui para não poluir o service com lógica de serialização.
fn status_to_str(status: &TransactionStatus) -> &'static str {
    match status {
        TransactionStatus::Realizado => "realizado",
        TransactionStatus::Previsto => "previsto",
        TransactionStatus::Programado => "programado",
        TransactionStatus::Planejado => "planejado",
        TransactionStatus::Estimado => "estimado",
        TransactionStatus::Recorrente => "recorrente",
        TransactionStatus::Condicionado => "condicionado",
        TransactionStatus::EmAbertoEstrategico => "em_aberto_estrategico",
        TransactionStatus::RascunhoIa => "rascunho_ia",
        TransactionStatus::ShadowOnly => "shadow_only",
    }
}

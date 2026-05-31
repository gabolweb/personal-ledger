use crate::ports::{CashflowProjectionRepository, EventStoreRepository, TransactionRepository};
use chrono::NaiveDate;
use finance_domain::{
    CashGoldenRuleValidator, CashRuleInput, DebtTag, DomainEvent, LedgerDirection, LedgerEntry,
    LedgerTransaction, Money, PriorityLevel, Transaction, TransactionStatus,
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
    pub debt_tag: Option<DebtTag>,
    pub entries: Vec<CreateEntryCommand>,
    /// ID do workspace onde a transação será criada.
    /// Nessa fase, o workspace_id vem da camada de API/CLI.
    pub workspace_id: Uuid,
}

pub struct CreateEntryCommand {
    pub account_id: Uuid,
    pub account_type: finance_domain::AccountType,
    pub direction: LedgerDirection,
    pub amount_cents: i64,
}

pub struct TransactionResult {
    pub transaction_id: Uuid,
    pub projected_in_cashflow: bool,
}

// ─── TransactionService ─────────────────────────────────────────────────────
// O service recebe três portas (contratos):
//   R = TransactionRepository  → sabe salvar transactions + ledger_entries
//   E = EventStoreRepository   → sabe gravar eventos históricos
//   P = CashflowProjectionRepository → sabe projetar o saldo
//
// O service NÃO sabe se está falando com Postgres, SQLite ou memória.
// Isso é decidido pela camada de infraestrutura na hora de montar o app.

pub struct TransactionService<
    R: TransactionRepository,
    E: EventStoreRepository,
    P: CashflowProjectionRepository,
> {
    repository: R,
    event_store: E,
    projection: P,
}

impl<R: TransactionRepository, E: EventStoreRepository, P: CashflowProjectionRepository>
    TransactionService<R, E, P>
{
    pub fn new(repository: R, event_store: E, projection: P) -> Self {
        Self {
            repository,
            event_store,
            projection,
        }
    }

    /// Executa o comando de criação de transação.
    ///
    /// Fluxo:
    ///   1. Valida os lançamentos contábeis (amount > 0, débitos == créditos)
    ///   2. Aplica a Regra de Ouro do Caixa
    ///   3. Verifica se o status entra no fluxo base de caixa
    ///   4. Persiste transactions + ledger_entries
    ///   5. Emite o evento `transaction_created` no event_store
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

        // Calcular o total de saída para a regra de caixa.
        // Apenas transações que afetam contas de Ativo (caixa/banco) impactam o saldo.
        // Crédito em Ativo = saída de caixa. Débito em Ativo = entrada de caixa.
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

        // ── Passo 2: Aplicar a Regra de Ouro do Caixa ─────────────────────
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
            // Se a regra bloqueia ou redireciona, nós abortamos a criação com erro de domínio.
            // Para "RouteToScenario", poderíamos no futuro converter para "shadow scenario"
            // automaticamente, mas por enquanto falhamos para que a API saiba e tome a ação.
            return Err(err.into());
        }

        // ── Passo 3: Montar a Transaction de domínio ──────────────────────
        let transaction_id = Uuid::new_v4();
        let domain_tx = Transaction {
            id: transaction_id,
            title: command.title.clone(),
            category: command.category.clone(),
            status: command.status.clone(),
            priority: command.priority.clone(),
            valid_date: command.valid_date,
            debt_tag: command.debt_tag.clone(),
        };

        // ── Passo 4: Validar equilíbrio contábil (débitos == créditos) ────
        // LedgerTransaction::validate_balanced() retorna Err se a soma
        // dos débitos não bater com a soma dos créditos.
        let ledger_tx = LedgerTransaction {
            transaction_id,
            entries: ledger_entries.clone(),
        };
        ledger_tx.validate_balanced()?;

        // ── Passo 5: Verificar se entra no fluxo base ─────────────────────
        // Status como "condicionado" e "rascunho_ia" não entram no fluxo.
        let projected_in_cashflow = domain_tx.status.enters_base_cashflow();

        // ── Passo 6: Persistir no banco (transactions + ledger_entries) ───
        self.repository
            .create_transaction_with_entries(domain_tx, ledger_entries.clone())
            .await?;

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
        let total_cents: i64 = ledger_entries
            .iter()
            .filter(|e| e.direction == LedgerDirection::Debit)
            .map(|e| e.amount.cents())
            .sum();

        let status_str = status_to_str(&command.status);
        let payload = serde_json::json!({
            "title": command.title,
            "amount_cents": total_cents,
            "status": status_str,
            "category": command.category,
            "valid_date": command.valid_date.to_string(),
        });

        let event = DomainEvent::new(
            command.workspace_id,
            transaction_id,
            "transaction",
            "transaction_created",
            1, // event_version 1 = primeiro evento para este aggregate_id
            payload,
        );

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
        TransactionStatus::ANegociar => "a_negociar",
        TransactionStatus::EmAbertoEstrategico => "em_aberto_estrategico",
        TransactionStatus::RascunhoIa => "rascunho_ia",
        TransactionStatus::ShadowOnly => "shadow_only",
    }
}

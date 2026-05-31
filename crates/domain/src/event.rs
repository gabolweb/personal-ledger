use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Representa o tipo de ator que causou o evento.
/// Espelha o enum `actor_type` do banco de dados.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActorType {
    User,
    LlmAgent,
    Importer,
    Bot,
    System,
}

/// Um evento de domínio — um fato imutável que aconteceu no sistema.
///
/// Cada vez que algo relevante ocorre (transação criada, status alterado,
/// cenário aprovado), um `DomainEvent` é produzido e gravado no event_store.
///
/// Isso permite responder perguntas como:
///   - "O que mudou entre o planejamento de junho e o atual?"
///   - "Quem alterou essa transação — usuário, IA ou importador?"
#[derive(Debug, Clone)]
pub struct DomainEvent {
    /// ID único do evento (gerado pelo sistema)
    pub id: Uuid,

    /// ID do workspace ao qual o evento pertence
    pub workspace_id: Uuid,

    /// ID do agregado afetado (ex: o `id` da Transaction)
    pub aggregate_id: Uuid,

    /// Tipo do agregado (ex: "transaction", "scenario")
    pub aggregate_type: String,

    /// Tipo do evento (ex: "transaction_created", "transaction_status_changed")
    pub event_type: String,

    /// Versão sequencial do evento para este agregado.
    /// Começa em 1, incrementa a cada novo evento do mesmo agregado.
    pub event_version: i32,

    /// Dados do evento em formato JSON livre.
    /// Exemplo: { "title": "ContaDev julho", "amount_cents": 24990 }
    pub payload: serde_json::Value,

    /// Metadados técnicos opcionais (ex: IP, user-agent, request_id)
    pub metadata: serde_json::Value,

    /// Quem causou o evento
    pub actor_type: ActorType,

    /// ID textual do ator (ex: user UUID, nome do bot)
    pub actor_id: Option<String>,
}

impl DomainEvent {
    /// Cria um novo evento com ID gerado automaticamente e metadados vazios.
    pub fn new(
        workspace_id: Uuid,
        aggregate_id: Uuid,
        aggregate_type: impl Into<String>,
        event_type: impl Into<String>,
        event_version: i32,
        payload: serde_json::Value,
    ) -> Self {
        Self {
            id: Uuid::new_v4(),
            workspace_id,
            aggregate_id,
            aggregate_type: aggregate_type.into(),
            event_type: event_type.into(),
            event_version,
            payload,
            metadata: serde_json::json!({}),
            actor_type: ActorType::User,
            actor_id: None,
        }
    }
}

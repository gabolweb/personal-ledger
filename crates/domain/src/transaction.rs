use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TransactionStatus {
    Realizado,
    Previsto,
    Programado,
    Planejado,
    Estimado,
    Recorrente,
    Condicionado,
    #[serde(rename = "em_aberto_estrategico")]
    EmAbertoEstrategico,
    #[serde(rename = "rascunho_ia")]
    RascunhoIa,
    #[serde(rename = "shadow_only")]
    ShadowOnly,
}

impl TransactionStatus {
    pub fn enter_base_cashflow(&self) -> bool {
        matches!(
            self,
            Self::Realizado
                | Self::Previsto
                | Self::Programado
                | Self::Planejado
                | Self::Estimado
                | Self::Recorrente
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Transaction {
    pub id: Uuid,
    pub title: String,
    pub category: String,
    pub status: TransactionStatus,
    pub priority: PriorityLevel,
    pub valid_date: NaiveDate,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PriorityLevel {
    Critica,
    Alta,
    Media,
    Baixa,
    Estrategica,
}
